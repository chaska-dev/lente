//! The language of the interface. The texts of the window are in `ui/app.slint`, in Spanish, and
//! their translations in `ui/lang`. The texts that come from Rust carry theirs with them.

use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// What the user chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// The one Windows uses.
    #[default]
    System,
    English,
    Spanish,
    Portuguese,
}

const SPANISH: usize = 0;
const ENGLISH: usize = 1;
const PORTUGUESE: usize = 2;

/// Position in the texts given to [`tr`]. Work on other threads reports errors too.
static CURRENT: AtomicUsize = AtomicUsize::new(SPANISH);

/// Uses this language from now on in the texts that come from Rust.
pub fn choose(language: Language) {
    let index = match language {
        Language::System => from_windows(unsafe { GetUserDefaultUILanguage() }),
        Language::English => ENGLISH,
        Language::Spanish => SPANISH,
        Language::Portuguese => PORTUGUESE,
    };
    CURRENT.store(index, Ordering::Relaxed);
}

/// Uses the chosen language in the window, which must exist already.
pub fn apply_to_window() {
    // Spanish is the language of the texts in the `.slint` file, so it has no name there.
    let name = ["", "en", "pt"][CURRENT.load(Ordering::Relaxed)];
    slint::select_bundled_translation(name).expect("the translations are part of the program");
}

/// The text in the current language, given in Spanish, English and Portuguese.
pub fn tr(texts: [&'static str; 3]) -> &'static str {
    texts[CURRENT.load(Ordering::Relaxed)]
}

/// The low ten bits say the language and the rest the country.
fn from_windows(id: u16) -> usize {
    match id & 0x3ff {
        0x0a => SPANISH,
        0x16 => PORTUGUESE,
        _ => ENGLISH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_language_of_windows() {
        assert_eq!(from_windows(0x340a), SPANISH, "Chile");
        assert_eq!(from_windows(0x0c0a), SPANISH, "Spain");
        assert_eq!(from_windows(0x0416), PORTUGUESE, "Brazil");
        assert_eq!(from_windows(0x0816), PORTUGUESE, "Portugal");
        assert_eq!(from_windows(0x0409), ENGLISH, "United States");
        assert_eq!(from_windows(0x0407), ENGLISH, "German has no translation");
    }

    #[test]
    fn every_text_of_the_window_is_translated() {
        let window = include_str!("../ui/app.slint");
        for (name, file) in [
            ("English", include_str!("../ui/lang/en/LC_MESSAGES/lente.po")),
            ("Portuguese", include_str!("../ui/lang/pt/LC_MESSAGES/lente.po")),
        ] {
            let file = file.replace("\r\n", "\n");
            for text in window.split("@tr(\"").skip(1) {
                let text = text.split('"').next().unwrap();
                let entry = file.split_once(&format!("msgid \"{text}\"\nmsgstr \""));
                let (_, translation) = entry.unwrap_or_else(|| panic!("{name} lacks {text:?}"));
                let translation = translation.split('"').next().unwrap();
                assert!(!translation.is_empty(), "{name} has {text:?} empty");
                let gaps = |text: &str| text.matches("{}").count();
                assert_eq!(gaps(text), gaps(translation), "{name}: {text:?}");
            }
        }
    }
}
