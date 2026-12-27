//! Finds, downloads and installs new versions, which are published as GitHub releases.

use std::{env, error::Error, fs, io, path::Path, path::PathBuf};

use serde::Deserialize;
use windows::{
    Win32::{
        Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash},
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW,
        },
    },
    core::{HSTRING, PCWSTR, h, w},
};

use crate::{language::tr, runtime::download};

const LATEST: &str = "https://api.github.com/repos/chaska-dev/lente/releases/latest";
/// Programs are only downloaded from here.
const DOWNLOADS: &str = "https://github.com/chaska-dev/lente/releases/download/";
/// The file of a release that replaces the running program.
const PROGRAM: &str = "lente.exe";

/// Where the installer registers the program: see `AppId` in installer/lente.iss.
const UNINSTALL_KEY: &HSTRING = h!(
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{1E8CB1C6-9A0B-4B52-9F2E-5B0B7F6C3D41}_is1"
);

/// A version newer than this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    url: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

/// Asks GitHub for the last version. `None` means this one is up to date.
pub fn check(data_dir: &Path) -> Result<Option<Release>, String> {
    let file = data_dir.join("update.json");
    let answer = download(&latest_url(), &file)
        .map_err(|error| {
            format!(
                "{}: {error}",
                tr(["No se pudo buscar", "Could not check", "Não foi possível buscar"])
            )
        })
        .and_then(|()| fs::read(&file).map_err(|error| error.to_string()));
    // It is written again next time.
    let _ = fs::remove_file(&file);
    newer(&answer?, env!("CARGO_PKG_VERSION"), &downloads_url()).map_err(|error| error.to_string())
}

fn newer(answer: &[u8], current: &str, downloads: &str) -> Result<Option<Release>, Box<dyn Error>> {
    let answer: Answer = serde_json::from_slice(answer)?;
    let version = answer.tag_name.trim_start_matches('v');
    let number = parse(version).ok_or(tr([
        "La versión publicada no tiene un número válido.",
        "The published version has no valid number.",
        "A versão publicada não tem um número válido.",
    ]))?;
    if Some(number) <= parse(current) {
        return Ok(None);
    }
    let asset = answer.assets.into_iter().find(|asset| asset.name == PROGRAM);
    let asset = asset.ok_or(tr([
        "La versión nueva todavía no tiene su programa.",
        "The new version does not have its program yet.",
        "A versão nova ainda não tem o programa.",
    ]))?;
    let sha256 = asset.digest.as_deref().and_then(|digest| digest.strip_prefix("sha256:"));
    let sha256 = sha256
        .ok_or(tr([
            "La versión nueva no trae cómo comprobar la descarga.",
            "The new version gives no way to check the download.",
            "A versão nova não traz como verificar o download.",
        ]))?
        .into();
    if !asset.browser_download_url.starts_with(downloads) {
        return Err(tr([
            "La descarga no viene del sitio de Lente.",
            "The download does not come from Lente's site.",
            "O download não vem do site do Lente.",
        ])
        .into());
    }
    Ok(Some(Release { version: version.into(), url: asset.browser_download_url, sha256 }))
}

/// "1.2.3" as numbers, so 0.10.0 is newer than 0.9.0.
fn parse(version: &str) -> Option<[u32; 3]> {
    let numbers: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    numbers?.try_into().ok()
}

/// Downloads the new program next to the running one and checks that it arrived intact.
pub fn fetch(release: &Release) -> Result<PathBuf, String> {
    let program = env::current_exe().map_err(|error| error.to_string())?;
    fetch_to(release, &program.with_extension("new")).map_err(|error| {
        format!(
            "{} {}: {error}",
            tr(["No se pudo descargar en", "Could not download to", "Não foi possível baixar em"]),
            program.parent().unwrap_or(&program).display()
        )
    })
}

fn fetch_to(release: &Release, file: &Path) -> Result<PathBuf, Box<dyn Error>> {
    download(&release.url, file)?;
    if !sha256(&fs::read(file)?)?.eq_ignore_ascii_case(&release.sha256) {
        fs::remove_file(file)?;
        return Err(tr([
            "el archivo llegó dañado",
            "the file arrived damaged",
            "o arquivo chegou danificado",
        ])
        .into());
    }
    Ok(file.into())
}

/// Puts the downloaded program in the place of the running one and returns its path.
///
/// Windows does not let a running program be deleted, but it can be renamed.
pub fn install(new: &Path) -> io::Result<PathBuf> {
    let program = env::current_exe()?;
    replace(&program, new)?;
    Ok(program)
}

fn replace(program: &Path, new: &Path) -> io::Result<()> {
    let old = program.with_extension("old");
    fs::rename(program, &old)?;
    fs::rename(new, program).inspect_err(|_| {
        // Without this there would be no program to open.
        let _ = fs::rename(&old, program);
    })
}

/// Does what is left after an update: deletes the previous program and tells Windows the version.
pub fn finish() {
    if let Ok(program) = env::current_exe() {
        // It may still be closing; the next start tries again.
        let _ = fs::remove_file(program.with_extension("old"));
        if let Some(dir) = program.parent() {
            register_version(dir, UNINSTALL_KEY);
        }
    }
}

/// Corrects the version in the list of installed apps, which the installer wrote. Copies of the
/// program outside the installed folder are not in that list and change nothing.
fn register_version(dir: &Path, key: &HSTRING) {
    let installed = read_value(key, w!("InstallLocation"));
    // The same folder can be written in several ways, such as with short names.
    let is_this = |installed: String| matches!((fs::canonicalize(installed), fs::canonicalize(dir)), (Ok(a), Ok(b)) if a == b);
    let version = env!("CARGO_PKG_VERSION");
    if !installed.is_some_and(is_this)
        || read_value(key, w!("DisplayVersion")).as_deref() == Some(version)
    {
        return;
    }
    let value: Vec<u16> = version.encode_utf16().chain([0]).collect();
    let size = size_of_val(value.as_slice()) as u32;
    // Cosmetic: at worst the list shows the version that was installed first.
    let _ = unsafe {
        let data = Some(value.as_ptr().cast());
        RegSetKeyValueW(HKEY_CURRENT_USER, key, w!("DisplayVersion"), REG_SZ.0, data, size)
    };
}

/// Reads a text of the registry of this user.
fn read_value(key: &HSTRING, name: PCWSTR) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    unsafe {
        let data = Some(text.as_mut_ptr().cast());
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, data, Some(&mut size))
            .ok()
            .ok()?;
    }
    // The size includes the zero at the end.
    let length = (size as usize / 2).checked_sub(1)?;
    String::from_utf16(&text[..length]).ok()
}

fn sha256(data: &[u8]) -> windows::core::Result<String> {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash).ok()? };
    Ok(hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn latest_url() -> String {
    test_server().map_or(LATEST.into(), |server| format!("{server}latest"))
}

fn downloads_url() -> String {
    test_server().unwrap_or(DOWNLOADS.into())
}

/// Development builds can use a server on this computer.
fn test_server() -> Option<String> {
    if cfg!(debug_assertions) { env::var("LENTE_UPDATE_SERVER").ok() } else { None }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::RegDeleteTreeW;

    use super::*;

    fn answer(tag: &str, url: &str, digest: &str) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"other.zip","browser_download_url":"x",
            "digest":null}},{{"name":"lente.exe","browser_download_url":"{url}",
            "digest":{digest}}}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn finds_only_newer_versions() {
        let url = format!("{DOWNLOADS}v0.10.0/lente.exe");
        let answer = answer("v0.10.0", &url, r#""sha256:ab""#);
        let release = newer(&answer, "0.9.1", DOWNLOADS).unwrap().unwrap();
        assert_eq!(release, Release { version: "0.10.0".into(), url, sha256: "ab".into() });
        assert_eq!(newer(&answer, "0.10.0", DOWNLOADS).unwrap(), None);
        assert_eq!(newer(&answer, "1.0.0", DOWNLOADS).unwrap(), None);
    }

    #[test]
    fn rejects_what_it_cannot_trust() {
        let good = format!("{DOWNLOADS}v2.0.0/lente.exe");
        for bad in [
            answer("v2.0.0", "https://example.com/lente.exe", r#""sha256:ab""#),
            answer("v2.0.0", &good, "null"),
            answer("nueva", &good, r#""sha256:ab""#),
            br#"{"tag_name":"v2.0.0","assets":[]}"#.to_vec(),
            b"<html>".to_vec(),
        ] {
            assert!(newer(&bad, "0.1.0", DOWNLOADS).is_err());
        }
    }

    #[test]
    fn hashes_like_everyone_else() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256(b"abc").unwrap(), hash);
    }

    #[test]
    fn corrects_the_version_only_of_the_installed_copy() {
        let key = &HSTRING::from(format!(r"Software\Lente\test-{}", std::process::id()));
        let set = |name, value: &str| unsafe {
            let value = HSTRING::from(value);
            let (data, size) = (Some(value.as_ptr().cast()), 2 * (value.len() as u32 + 1));
            RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, data, size).ok().unwrap();
        };
        let version = || read_value(key, w!("DisplayVersion")).unwrap();
        let [installed, other] = [(); 2].map(|()| tempfile::tempdir().unwrap());
        set(
            w!("InstallLocation"),
            &format!(r"{}\", installed.path().display().to_string().to_uppercase()),
        );
        set(w!("DisplayVersion"), "0.0.1");
        register_version(other.path(), key);
        let after_other = version();
        register_version(installed.path(), key);
        let after_installed = version();
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key).ok().unwrap() };
        assert_eq!(
            (after_other.as_str(), after_installed.as_str()),
            ("0.0.1", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(read_value(key, w!("DisplayVersion")), None);
    }

    #[test]
    fn replaces_the_program_and_keeps_it_if_that_fails() {
        let dir = tempfile::tempdir().unwrap();
        let [program, new] = ["a.exe", "a.new"].map(|name| dir.path().join(name));
        fs::write(&program, "1").unwrap();
        assert!(replace(&program, &new).is_err());
        assert_eq!(fs::read_to_string(&program).unwrap(), "1");
        fs::write(&new, "2").unwrap();
        replace(&program, &new).unwrap();
        assert_eq!(fs::read_to_string(&program).unwrap(), "2");
    }
}
