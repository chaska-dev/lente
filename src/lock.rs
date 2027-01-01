//! The PIN or password that Lente can ask for before showing the accounts.
//!
//! It keeps other people from opening the accounts with Lente. It does not encrypt them.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::{
    Security::Cryptography::{
        BCRYPT_HMAC_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptDeriveKeyPBKDF2,
        BCryptGenRandom,
    },
    System::SystemInformation::GetTickCount,
    UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
};

use crate::{browser::from_hex, language::tr};

const PIN_LENGTH: usize = 4;
const PASSWORD_LENGTH: usize = 8;
/// What OWASP advises for this function. It takes a fraction of a second.
const ROUNDS: u64 = 600_000;
/// How many mistakes have no consequence.
const FREE_TRIES: u32 = 5;
const FIRST_WAIT: Duration = Duration::from_secs(30);
const LONGEST_WAIT: Duration = Duration::from_secs(15 * 60);

/// What is needed to recognize the key, but not the key itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lock {
    salt: String,
    hash: String,
    rounds: u64,
    /// Wrong keys since the last right one. Closing Lente does not forgive them.
    #[serde(default)]
    failures: u32,
}

impl Lock {
    pub fn new(key: &str) -> windows::core::Result<Self> {
        let mut salt = [0; 16];
        unsafe { BCryptGenRandom(None, &mut salt, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok()? };
        let hash = derive(key, &salt, ROUNDS)?;
        Ok(Self { salt: to_hex(&salt), hash: to_hex(&hash), rounds: ROUNDS, failures: 0 })
    }

    /// Counts a try as a mistake until [`Lock::opens`] says otherwise. Saved before the key is
    /// checked, closing Lente in between does not give free tries.
    pub fn count_try(&mut self) {
        self.failures = self.failures.saturating_add(1);
    }

    pub fn opens(&mut self, key: &str) -> bool {
        // A file edited by hand may hold anything, and then no key is right.
        let hash = from_hex(&self.salt).and_then(|salt| derive(key, &salt, self.rounds).ok());
        let opens = hash.is_some_and(|hash| to_hex(&hash) == self.hash);
        if opens {
            self.failures = 0;
        }
        opens
    }

    /// How long to wait before the next try. Each mistake doubles it.
    pub fn wait(&self) -> Duration {
        match self.failures.checked_sub(FREE_TRIES) {
            None => Duration::ZERO,
            Some(extra) => FIRST_WAIT.saturating_mul(1 << extra.min(10)).min(LONGEST_WAIT),
        }
    }
}

/// Why a new key is not valid.
pub fn problem(key: &str, repeated: &str, is_password: bool) -> Option<&'static str> {
    let is_pin = key.len() >= PIN_LENGTH && key.bytes().all(|byte| byte.is_ascii_digit());
    if is_password && key.chars().count() < PASSWORD_LENGTH {
        Some(tr([
            "La contraseña lleva al menos 8 caracteres.",
            "The password needs at least 8 characters.",
            "A senha precisa de pelo menos 8 caracteres.",
        ]))
    } else if !is_password && !is_pin {
        Some(tr([
            "El PIN lleva al menos 4 números, sin letras.",
            "The PIN needs at least 4 numbers, without letters.",
            "O PIN precisa de pelo menos 4 números, sem letras.",
        ]))
    } else if key != repeated {
        Some(tr(["No coinciden.", "They do not match.", "Não coincidem."]))
    } else {
        None
    }
}

/// How long the keyboard and the mouse have been still, in any program.
pub fn idle_time() -> Duration {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return Duration::ZERO;
    }
    // Both counters start again every 49 days.
    Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(last.dwTime).into())
}

fn derive(key: &str, salt: &[u8], rounds: u64) -> windows::core::Result<[u8; 32]> {
    let mut hash = [0; 32];
    unsafe {
        BCryptDeriveKeyPBKDF2(
            BCRYPT_HMAC_SHA256_ALG_HANDLE,
            Some(key.as_bytes()),
            Some(salt),
            rounds,
            &mut hash,
            0,
        )
        .ok()?;
    }
    Ok(hash)
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_the_known_hash() {
        // From RFC 7914.
        let hash = derive("passwd", b"salt", 1).unwrap();
        assert_eq!(
            to_hex(&hash),
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc"
        );
    }

    #[test]
    fn only_the_key_opens() {
        let mut lock = Lock::new("2580").unwrap();
        assert!(lock.opens("2580"));
        assert!(!lock.opens("2581"));
        assert!(!lock.opens(""));
        assert_ne!(lock.hash, Lock::new("2580").unwrap().hash, "each one has its own salt");
        assert!(!serde_json::to_string(&lock).unwrap().contains("2580"));
    }

    #[test]
    fn a_damaged_file_does_not_open() {
        let whole = Lock::new("2580").unwrap();
        assert!(!Lock { salt: "zz".into(), ..whole.clone() }.opens("2580"));
        assert!(!Lock { hash: String::new(), ..whole.clone() }.opens("2580"));
        assert!(!Lock { rounds: 0, ..whole }.opens("2580"));
    }

    #[test]
    fn mistakes_make_the_wait_longer() {
        let mut lock = Lock::new("2580").unwrap();
        let waits: Vec<u64> = (0..12)
            .map(|_| {
                lock.count_try();
                lock.wait().as_secs()
            })
            .collect();
        assert_eq!(waits, [0, 0, 0, 0, 30, 60, 120, 240, 480, 900, 900, 900]);
        lock.failures = u32::MAX;
        lock.count_try();
        assert_eq!(lock.wait(), LONGEST_WAIT);
        assert!(lock.opens("2580"));
        assert_eq!(lock.wait(), Duration::ZERO);
    }

    #[test]
    fn checks_new_keys() {
        assert!(problem("2580", "2580", false).is_none());
        assert!(problem("258", "258", false).is_some());
        assert!(problem("25a0", "25a0", false).is_some());
        assert!(problem("2580", "2581", false).is_some());
        assert!(problem("contraseña", "contraseña", true).is_none());
        assert!(problem("ñandú12", "ñandú12", true).is_some(), "seven letters in nine bytes");
    }
}
