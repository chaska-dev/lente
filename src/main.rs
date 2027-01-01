// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("Lente uses WebView2 profiles to separate accounts, so it only runs on Windows.");

mod app;
mod browser;
mod config;
mod language;
mod links;
mod lock;
mod menu;
mod notice;
mod picture;
mod runtime;
mod sight;
mod split;
mod update;

mod ui {
    slint::include_modules!();
}

use std::{
    env,
    error::Error,
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use language::{Language, tr};
use windows::{
    Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
    core::{HSTRING, w},
};

const LOCK_WAIT: Duration = Duration::from_secs(2);

fn main() {
    if let Err(error) = start() {
        let message = HSTRING::from(error.to_string());
        unsafe { MessageBoxW(None, &message, w!("Lente"), MB_OK | MB_ICONERROR) };
        std::process::exit(1);
    }
}

fn start() -> Result<(), Box<dyn Error>> {
    // For what may fail before the configuration is read.
    language::choose(Language::System);
    let data_dir = data_dir()?;
    fs::create_dir_all(&data_dir)?;

    // Two windows on the same data would overwrite each other's changes.
    let lock = fs::File::create(data_dir.join("lente.lock"))?;
    acquire(&lock)?;

    if !runtime::ensure()? {
        return Ok(());
    }
    let config = config::Config::load(&data_dir).map_err(|error| {
        let failed = tr([
            "No se pudo leer la configuración en",
            "Could not read the settings in",
            "Não foi possível ler a configuração em",
        ]);
        format!("{failed} {}: {error}", data_dir.display())
    })?;
    language::choose(config.language);
    update::finish();
    if let Some(program) = app::run(data_dir, config)? {
        // The new version needs the data for itself.
        drop(lock);
        std::process::Command::new(program).spawn()?;
    }
    Ok(())
}

/// Waits a moment for the lock: a Lente that was just closed can take a while to end.
fn acquire(lock: &fs::File) -> Result<(), Box<dyn Error>> {
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < LOCK_WAIT => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(tr([
                    "Lente ya está abierta.",
                    "Lente is already open.",
                    "O Lente já está aberto.",
                ])
                .into());
            }
            Err(fs::TryLockError::Error(error)) => return Err(error.into()),
        }
    }
}

/// `LENTE_DATA_DIR` if set, otherwise a folder of the current Windows user.
fn data_dir() -> Result<PathBuf, Box<dyn Error>> {
    if let Some(dir) = env::var_os("LENTE_DATA_DIR") {
        return Ok(std::path::absolute(dir)?);
    }
    let base = env::var_os("LOCALAPPDATA").ok_or(tr([
        "Falta la variable LOCALAPPDATA.",
        "The LOCALAPPDATA variable is missing.",
        "Falta a variável LOCALAPPDATA.",
    ]))?;
    Ok(PathBuf::from(base).join("Lente"))
}
