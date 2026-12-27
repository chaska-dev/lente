//! Makes sure WebView2, the system component that shows the pages, is installed.

use std::{env, error::Error, fs, path::Path, process::Command};

use windows::{
    Win32::{
        Networking::WinInet::DeleteUrlCacheEntryW,
        System::Com::Urlmon::URLDownloadToFileW,
        UI::WindowsAndMessaging::{IDYES, MB_ICONINFORMATION, MB_YESNO, MessageBoxW},
    },
    core::{HSTRING, w},
};

use crate::language::tr;

/// Microsoft's small installer. It downloads the current version for this computer.
const INSTALLER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// Offers to install WebView2 if it is missing. Returns whether the app can start.
pub fn ensure() -> Result<bool, Box<dyn Error>> {
    if is_installed() {
        return Ok(true);
    }
    let question = HSTRING::from(tr([
        "Lente necesita Microsoft Edge WebView2 para mostrar las páginas, y no está en este equipo.\n\n¿Descargarlo de Microsoft e instalarlo ahora? Es gratis. Lente se abrirá al terminar.",
        "Lente needs Microsoft Edge WebView2 to show the pages, and it is not on this computer.\n\nDownload it from Microsoft and install it now? It is free. Lente will open when it finishes.",
        "O Lente precisa do Microsoft Edge WebView2 para mostrar as páginas, e ele não está neste computador.\n\nBaixar da Microsoft e instalar agora? É grátis. O Lente vai abrir ao terminar.",
    ]));
    let answer =
        unsafe { MessageBoxW(None, &question, w!("Lente"), MB_YESNO | MB_ICONINFORMATION) };
    if answer != IDYES {
        return Ok(false);
    }
    install().map_err(|error| {
        let failed = tr([
            "No se pudo instalar WebView2",
            "Could not install WebView2",
            "Não foi possível instalar o WebView2",
        ]);
        let from = tr(["Instálalo desde", "Install it from", "Instale-o a partir de"]);
        format!("{failed}: {error}\n\n{from} {INSTALLER_URL}")
    })?;
    Ok(true)
}

fn is_installed() -> bool {
    wry::webview_version().is_ok()
}

fn install() -> Result<(), Box<dyn Error>> {
    let installer = env::temp_dir().join(format!("lente-webview2-{}.exe", std::process::id()));
    // The installer shows its own progress window.
    let status = download(INSTALLER_URL, &installer)
        .and_then(|()| Ok(Command::new(&installer).arg("/install").status()?));
    // A leftover file in the temporary folder does no harm.
    let _ = fs::remove_file(&installer);
    let status = status?;
    if !is_installed() {
        return Err(format!(
            "{} ({status})",
            tr([
                "el instalador no terminó bien",
                "the installer did not finish correctly",
                "o instalador não terminou bem"
            ])
        )
        .into());
    }
    Ok(())
}

pub fn download(url: &str, file: &Path) -> Result<(), Box<dyn Error>> {
    let (url, file) = (HSTRING::from(url), HSTRING::from(file));
    unsafe {
        // Windows would answer with its saved copy. It is fine if there is none to delete.
        let _ = DeleteUrlCacheEntryW(&url);
        URLDownloadToFileW(None, &url, &file, 0, None)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    use super::*;

    /// Serves one answer on this computer and returns its address.
    fn serve(answer: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/{}", listener.local_addr().unwrap(), std::process::id());
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]).unwrap();
            stream.write_all(answer.as_bytes()).unwrap();
        });
        url
    }

    #[test]
    fn downloads_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.exe");
        let url = serve("HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nhola");
        download(&url, &file).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"hola");
    }

    #[test]
    fn downloads_again_instead_of_using_a_saved_copy() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.json");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/latest", listener.local_addr().unwrap());
        thread::spawn(move || {
            for body in ["uno", "dos"] {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]).unwrap();
                let head = "HTTP/1.1 200 OK\r\nCache-Control: max-age=600\r\nContent-Length: 3";
                write!(stream, "{head}\r\nConnection: close\r\n\r\n{body}").unwrap();
            }
        });
        for body in ["uno", "dos"] {
            download(&url, &file).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), body);
        }
    }

    #[test]
    fn a_failed_download_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("b.exe");
        let url = serve("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert!(download(&url, &file).is_err());
        assert!(!file.exists());
    }
}
