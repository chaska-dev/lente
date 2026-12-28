//! One web view per loaded account. Everything specific to WebView2 lives here.

use std::{cell::Cell, path::Path, rc::Rc};

use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use url::Url;
use webview2_com::{
    FaviconChangedEventHandler, FocusChangedEventHandler, GetFaviconCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, ICoreWebView2_8, ICoreWebView2_13, ICoreWebView2_15,
        ICoreWebView2Profile8,
    },
    take_pwstr,
};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn},
        System::Com::IStream,
    },
    core::{BOOL, Interface, PWSTR},
};
use wry::{
    MemoryUsageLevel, NewWindowResponse, Rect, Theme, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
    dpi::{PhysicalPosition, PhysicalSize},
};

use crate::{config::ViewMode, language::tr};

type Error = Box<dyn std::error::Error>;

/// Replaces the arguments of wry, which turn off SmartScreen, the protection against dangerous
/// sites, and let pages play sound on their own. These remove the menu over selected text.
const ENGINE_ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI";

/// Position and size inside the window, in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<Area> for Rect {
    fn from(area: Area) -> Self {
        Self {
            position: PhysicalPosition::new(area.x, area.y).into(),
            size: PhysicalSize::new(area.width, area.height).into(),
        }
    }
}

/// Where a page goes. Its corners are rounded, the upper ones only if nothing is above it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    pub area: Area,
    pub radius: i32,
    pub square_top: bool,
}

pub struct PageOptions<'a> {
    pub profile: &'a str,
    pub url: &'a str,
    pub mode: ViewMode,
    pub placement: Placement,
    pub dark: bool,
}

/// A loaded web page. Dropping it frees its memory; the session stays on disk.
pub struct Page {
    view: WebView,
    /// Whether it stopped drawing because nobody can see it.
    resting: Cell<bool>,
}

impl Page {
    /// Opens a page with the cookies and storage of its profile.
    ///
    /// `on_logo` gets the address of the page and the PNG logo of its site. It can run while
    /// another page is being opened. So can `on_focus`, called when the user clicks on the page.
    pub fn open(
        window: &Window,
        context: &mut WebContext,
        options: PageOptions,
        on_logo: impl Fn(Url, Vec<u8>) + 'static,
        on_focus: impl Fn() + 'static,
    ) -> Result<Self, Error> {
        let PageOptions { profile, url, mode, placement, dark } = options;
        let mut builder = WebViewBuilder::new_with_web_context(context)
            .with_profile_name(profile)
            .with_theme(theme(dark))
            .with_additional_browser_args(ENGINE_ARGUMENTS)
            .with_url(url)
            .with_bounds(placement.area.into())
            .with_navigation_handler(|url| is_allowed(&url))
            // The popup keeps the profile of its opener, so "log in with…" windows work.
            .with_new_window_req_handler(|url, _| {
                if is_allowed(&url) { NewWindowResponse::Allow } else { NewWindowResponse::Deny }
            });
        if mode == ViewMode::Mobile {
            builder = builder.with_user_agent(mobile_user_agent(&wry::webview_version()?));
        }
        let page = Self { view: builder.build_as_child(window)?, resting: Cell::new(false) };
        page.round(placement)?;
        page.watch_logo(on_logo)?;
        page.watch_focus(on_focus)?;
        Ok(page)
    }

    pub fn show(&self, placement: Placement) -> Result<(), Error> {
        self.place(placement)?;
        self.view.set_memory_usage_level(MemoryUsageLevel::Normal)?;
        self.view.set_visible(true)?;
        self.resting.set(false);
        Ok(())
    }

    /// Stops drawing the page while the window is out of sight, or starts again. The page stays
    /// loaded, and sound goes on.
    pub fn rest(&self, resting: bool) -> Result<(), Error> {
        if self.resting.get() == resting {
            return Ok(());
        }
        // The view itself is not hidden, so it does not lose the keyboard.
        unsafe { self.view.controller().SetIsVisible(!resting)? };
        self.resting.set(resting);
        Ok(())
    }

    /// Tells the site which colors the user prefers.
    pub fn set_dark(&self, dark: bool) -> Result<(), Error> {
        Ok(self.view.set_theme(theme(dark))?)
    }

    fn watch_logo(&self, on_logo: impl Fn(Url, Vec<u8>) + 'static) -> Result<(), Error> {
        let on_logo = Rc::new(on_logo);
        let changed = FaviconChangedEventHandler::create(Box::new(move |webview, _| {
            let Some(webview) = webview else { return Ok(()) };
            let on_logo = on_logo.clone();
            let mut address = PWSTR::null();
            unsafe { webview.Source(&mut address)? };
            let Ok(address) = Url::parse(&take_pwstr(address)) else { return Ok(()) };
            let received = GetFaviconCompletedHandler::create(Box::new(move |result, png| {
                result?;
                if let Some(png) = png {
                    on_logo(address, read(&png)?);
                }
                Ok(())
            }));
            unsafe {
                webview
                    .cast::<ICoreWebView2_15>()?
                    .GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &received)
            }
        }));
        let mut token = 0;
        unsafe {
            self.view
                .webview()
                .cast::<ICoreWebView2_15>()?
                .add_FaviconChanged(&changed, &mut token)?;
        }
        Ok(())
    }

    fn watch_focus(&self, on_focus: impl Fn() + 'static) -> Result<(), Error> {
        let focused = FocusChangedEventHandler::create(Box::new(move |_, _| {
            on_focus();
            Ok(())
        }));
        let mut token = 0;
        unsafe { self.view.controller().add_GotFocus(&focused, &mut token)? };
        Ok(())
    }

    /// Gives the keyboard to the page.
    pub fn focus(&self) -> Result<(), Error> {
        Ok(self.view.focus()?)
    }

    pub fn hide(&self) -> Result<(), Error> {
        // Otherwise the hidden page keeps the keyboard and the forms get no input. Windows
        // also reports an error when nothing had the focus, and the page must hide anyway.
        let _ = self.view.focus_parent();
        self.view.set_visible(false)?;
        self.view.set_memory_usage_level(MemoryUsageLevel::Low)?;
        Ok(())
    }

    pub fn place(&self, placement: Placement) -> Result<(), Error> {
        self.view.set_bounds(placement.area.into())?;
        self.round(placement)
    }

    fn round(&self, Placement { area, radius, square_top }: Placement) -> Result<(), Error> {
        // What is above the page is cut, so rounding starts higher when the top is square.
        let top = if square_top { -radius } else { 0 };
        // The right and bottom edges of a region are exclusive.
        let (right, bottom) = (area.width as i32 + 1, area.height as i32 + 1);
        unsafe {
            let mut container = HWND::default();
            self.view.controller().ParentWindow(&mut container)?;
            let shape = CreateRoundRectRgn(0, top, right, bottom, radius * 2, radius * 2);
            // Windows owns the region from here on, unless the call fails.
            if SetWindowRgn(container, Some(shape), true) == 0 {
                let _ = DeleteObject(shape.into());
                return Err(tr([
                    "Windows no pudo dar forma a la página",
                    "Windows could not shape the page",
                    "O Windows não conseguiu dar forma à página",
                ])
                .into());
            }
        }
        Ok(())
    }

    /// Keeps menus and drop-down lists next to the page when the window moves.
    pub fn window_moved(&self) {
        // Cosmetic: at worst an open menu is misplaced.
        let _ = unsafe { self.view.controller().NotifyParentWindowPositionChanged() };
    }

    pub fn url(&self) -> Option<Url> {
        let url = Url::parse(&self.view.url().ok()?).ok()?;
        matches!(url.scheme(), "http" | "https").then_some(url)
    }

    pub fn back(&self) -> Result<(), Error> {
        Ok(self.view.go_back()?)
    }

    pub fn reload(&self) -> Result<(), Error> {
        Ok(self.view.reload()?)
    }

    pub fn is_playing_audio(&self) -> bool {
        let query = || unsafe {
            let mut playing = BOOL::default();
            self.view.webview().cast::<ICoreWebView2_8>()?.IsDocumentPlayingAudio(&mut playing)?;
            windows::core::Result::Ok(playing.as_bool())
        };
        query().unwrap_or(false)
    }

    /// Deletes every cookie and file of the profile. Closes the page.
    pub fn delete_profile(self) -> Result<(), Error> {
        unsafe {
            self.view
                .webview()
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile8>()?
                .Delete()?;
        }
        Ok(())
    }
}

/// How Windows knows the window.
pub fn handle(window: &Window) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

pub fn context(data_dir: &Path) -> WebContext {
    WebContext::new(Some(data_dir.join("browser")))
}

fn theme(dark: bool) -> Theme {
    if dark { Theme::Dark } else { Theme::Light }
}

fn read(stream: &IStream) -> windows::core::Result<Vec<u8>> {
    let (mut bytes, mut chunk) = (Vec::new(), [0u8; 4096]);
    loop {
        let mut count = 0;
        unsafe {
            stream.Read(chunk.as_mut_ptr().cast(), chunk.len() as u32, Some(&mut count)).ok()?
        };
        if count == 0 {
            return Ok(bytes);
        }
        bytes.extend_from_slice(&chunk[..count as usize]);
    }
}

/// Web pages only: a site must not open local files or launch other programs' links.
fn is_allowed(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https" | "about" | "blob"))
}

/// The user agent Chrome sends on Android, with the engine's real version.
fn mobile_user_agent(webview_version: &str) -> String {
    let major = webview_version.split('.').next().unwrap_or_default();
    format!(
        "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) \
         Chrome/{major}.0.0.0 Mobile Safari/537.36"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_are_allowed() {
        for url in ["https://a.com/", "http://a.com/", "about:blank", "blob:https://a.com/1"] {
            assert!(is_allowed(url), "{url}");
        }
        for url in ["file:///C:/a.txt", "ms-settings:privacy", "javascript:alert(1)", ""] {
            assert!(!is_allowed(url), "{url}");
        }
    }

    #[test]
    fn mobile_user_agent_uses_the_engine_version() {
        let agent = mobile_user_agent("159.0.4402.78");
        assert!(agent.contains("Chrome/159.0.0.0 Mobile"), "{agent}");
    }
}
