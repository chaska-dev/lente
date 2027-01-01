//! One web view per loaded account. Everything specific to WebView2 lives here.

use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};

use serde_json::json;
use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use url::Url;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    CallDevToolsProtocolMethodCompletedHandler, ClearBrowsingDataCompletedHandler,
    DocumentTitleChangedEventHandler, FaviconChangedEventHandler, FocusChangedEventHandler,
    GetFaviconCompletedHandler, IsDocumentPlayingAudioChangedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        ICoreWebView2, ICoreWebView2_8, ICoreWebView2_13, ICoreWebView2_15, ICoreWebView2_24,
        ICoreWebView2Deferral, ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Notification,
        ICoreWebView2Profile2, ICoreWebView2Profile4, ICoreWebView2Profile8,
    },
    NewWindowRequestedEventHandler, NotificationReceivedEventHandler,
    PermissionRequestedEventHandler, SetPermissionStateCompletedHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn},
        System::Com::IStream,
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_L, VK_MENU},
            WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SW_HIDE,
                SW_SHOWNA, ShowWindow, WM_CLOSE,
            },
        },
    },
    core::{BOOL, HSTRING, Interface, PWSTR},
};
use wry::{
    MemoryUsageLevel, Rect, Theme, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
    dpi::{PhysicalPosition, PhysicalSize},
};

use crate::{
    config::{Sound, ViewMode},
    language::tr,
};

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
    pub sound: Sound,
    /// The site that can send messages without the user being asked.
    pub messages_from: Option<&'a Url>,
}

/// What a page tells while it is loaded. Any of these can run while another page is opened.
pub struct PageEvents {
    /// Gets the address of the page and the PNG logo of its site.
    pub on_logo: Box<dyn Fn(Url, Vec<u8>)>,
    /// The user clicked on the page.
    pub on_focus: Box<dyn Fn()>,
    /// The page started or stopped playing sound.
    pub on_sound: Box<dyn Fn()>,
    /// The page asked for another window, usually because of a click on a link.
    pub on_new_window: Box<dyn Fn(NewWindow)>,
    /// The page has something to tell, such as a message.
    pub on_message: Box<dyn Fn(Message)>,
    /// The title of the page changed. Many sites put there how many messages wait.
    pub on_title: Box<dyn Fn(String)>,
    /// The user pressed Ctrl + L in the page. Tells whether that locks Lente.
    pub on_lock: Box<dyn Fn() -> bool>,
}

/// A notification of a page.
pub struct Message {
    pub title: String,
    pub body: String,
    /// The address of its picture, often the one of who wrote. Empty if it has none.
    pub picture: String,
    notification: ICoreWebView2Notification,
}

// What the page learns about its notification. It can be closed by then, which is fine.
impl Message {
    pub fn shown(&self) {
        let _ = unsafe { self.notification.ReportShown() };
    }

    pub fn clicked(&self) {
        let _ = unsafe { self.notification.ReportClicked() };
    }

    pub fn closed(&self) {
        let _ = unsafe { self.notification.ReportClosed() };
    }
}

/// The window a page asked for. It does not open unless [`NewWindow::open`] is called, and the
/// page waits until then or until this is dropped.
pub struct NewWindow {
    pub url: Url,
    /// A click or a key asked for it, not the page on its own.
    pub by_user: bool,
    /// The page chose its size or place, as the windows to sign in do.
    pub is_popup: bool,
    /// The Ctrl key was pressed.
    pub with_ctrl: bool,
    request: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

impl NewWindow {
    /// Opens it with the session of the page, which can then talk to it.
    pub fn open(self) -> Result<(), Error> {
        unsafe { self.request.SetHandled(false)? };
        Ok(())
    }
}

impl Drop for NewWindow {
    fn drop(&mut self) {
        // It fails only if the page is already gone.
        let _ = unsafe { self.deferral.Complete() };
    }
}

impl PageEvents {
    pub fn ignored() -> Self {
        Self {
            on_logo: Box::new(|_, _| {}),
            on_focus: Box::new(|| {}),
            on_sound: Box::new(|| {}),
            on_new_window: Box::new(|_| {}),
            on_message: Box::new(|_| {}),
            on_title: Box::new(|_| {}),
            on_lock: Box::new(|| false),
        }
    }
}

/// The script that gives a page its volume from the start.
#[derive(Default)]
struct VolumeScript {
    volume: u8,
    /// How WebView2 calls it, once it is in place.
    id: Option<String>,
}

/// A loaded web page. Dropping it frees its memory; the session stays on disk.
pub struct Page {
    view: WebView,
    /// Whether it stopped drawing because nobody can see it.
    resting: Cell<bool>,
    volume: Rc<RefCell<VolumeScript>>,
}

impl Page {
    /// Opens a page with the cookies and storage of its profile.
    pub fn open(
        window: &Window,
        context: &mut WebContext,
        options: PageOptions,
        events: PageEvents,
    ) -> Result<Self, Error> {
        let PageOptions { profile, url, mode, placement, dark, sound, messages_from } = options;
        let mut builder = WebViewBuilder::new_with_web_context(context)
            .with_profile_name(profile)
            .with_theme(theme(dark))
            .with_additional_browser_args(ENGINE_ARGUMENTS)
            .with_bounds(placement.area.into())
            .with_navigation_handler(|url| is_allowed(&url));
        if mode == ViewMode::Mobile && works_on_phones(url) {
            builder = builder.with_user_agent(mobile_user_agent(&wry::webview_version()?));
        }
        let page = Self {
            view: builder.build_as_child(window)?,
            resting: Cell::new(false),
            volume: Rc::default(),
        };
        page.round(placement)?;
        page.watch_logo(events.on_logo)?;
        page.watch_focus(events.on_focus)?;
        page.watch_sound(events.on_sound)?;
        page.watch_new_windows(events.on_new_window)?;
        page.watch_title(events.on_title)?;
        page.watch_keys(events.on_lock)?;
        if let Some(site) = messages_from {
            page.accept_messages(site)?;
        }
        // Old versions of WebView2 cannot tell it, and everything else works.
        let _ = page.watch_messages(events.on_message);
        unsafe { page.view.webview().cast::<ICoreWebView2_8>()?.SetIsMuted(sound.muted)? };
        // The site opens once its volume is in place, or it could start too loud.
        let (webview, url) = (page.view.webview(), HSTRING::from(url));
        page.put_volume_script(sound.volume, move || unsafe { webview.Navigate(&url) })?;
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

    fn watch_keys(&self, on_lock: impl Fn() -> bool + 'static) -> Result<(), Error> {
        let pressed = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, event| {
            let Some(event) = event else { return Ok(()) };
            let (mut kind, mut key) = (Default::default(), 0);
            unsafe {
                event.KeyEventKind(&mut kind)?;
                event.VirtualKey(&mut key)?;
            }
            let is_lock = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                && key == u32::from(VK_L.0)
                && is_ctrl_pressed();
            if is_lock && on_lock() {
                unsafe { event.SetHandled(true)? };
            }
            Ok(())
        }));
        let mut token = 0;
        unsafe { self.view.controller().add_AcceleratorKeyPressed(&pressed, &mut token)? };
        Ok(())
    }

    fn watch_sound(&self, on_sound: impl Fn() + 'static) -> Result<(), Error> {
        let changed = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |_, _| {
            on_sound();
            Ok(())
        }));
        let mut token = 0;
        unsafe {
            self.view
                .webview()
                .cast::<ICoreWebView2_8>()?
                .add_IsDocumentPlayingAudioChanged(&changed, &mut token)?;
        }
        Ok(())
    }

    fn watch_new_windows(&self, on_new_window: impl Fn(NewWindow) + 'static) -> Result<(), Error> {
        let requested = NewWindowRequestedEventHandler::create(Box::new(move |_, request| {
            let Some(request) = request else { return Ok(()) };
            let (mut url, mut by_user) = (PWSTR::null(), BOOL::default());
            let (mut has_size, mut has_position) = (BOOL::default(), BOOL::default());
            let deferral = unsafe {
                // Nothing opens if something below fails.
                request.SetHandled(true)?;
                request.Uri(&mut url)?;
                request.IsUserInitiated(&mut by_user)?;
                let features = request.WindowFeatures()?;
                features.HasSize(&mut has_size)?;
                features.HasPosition(&mut has_position)?;
                request.GetDeferral()?
            };
            let mut url = take_pwstr(url);
            if url.is_empty() {
                // The page fills it afterwards.
                url.push_str("about:blank");
            }
            let Some(url) = Url::parse(&url).ok().filter(|_| is_allowed(&url)) else {
                return unsafe { deferral.Complete() };
            };
            on_new_window(NewWindow {
                url,
                by_user: by_user.as_bool(),
                is_popup: has_size.as_bool() || has_position.as_bool(),
                with_ctrl: unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0,
                request,
                deferral,
            });
            Ok(())
        }));
        let mut token = 0;
        unsafe { self.view.webview().add_NewWindowRequested(&requested, &mut token)? };
        Ok(())
    }

    fn watch_title(&self, on_title: impl Fn(String) + 'static) -> Result<(), Error> {
        let changed = DocumentTitleChangedEventHandler::create(Box::new(move |webview, _| {
            if let Some(webview) = webview {
                let mut title = PWSTR::null();
                unsafe { webview.DocumentTitle(&mut title)? };
                on_title(take_pwstr(title));
            }
            Ok(())
        }));
        let mut token = 0;
        unsafe { self.view.webview().add_DocumentTitleChanged(&changed, &mut token)? };
        Ok(())
    }

    fn watch_messages(&self, on_message: impl Fn(Message) + 'static) -> Result<(), Error> {
        let received = NotificationReceivedEventHandler::create(Box::new(move |_, event| {
            let Some(event) = event else { return Ok(()) };
            let (mut title, mut body) = (PWSTR::null(), PWSTR::null());
            let mut picture = PWSTR::null();
            let notification = unsafe {
                // Windows does not show it.
                event.SetHandled(true)?;
                let notification = event.Notification()?;
                notification.Title(&mut title)?;
                notification.Body(&mut body)?;
                notification.IconUri(&mut picture)?;
                notification
            };
            let [title, body, picture] = [title, body, picture].map(take_pwstr);
            on_message(Message { title, body, picture, notification });
            Ok(())
        }));
        let webview = self.view.webview();
        let mut token = 0;
        unsafe {
            webview.cast::<ICoreWebView2_24>()?.add_NotificationReceived(&received, &mut token)?;
        }
        Ok(())
    }

    /// Says yes when the site asks for permission to send messages.
    fn accept_messages(&self, site: &Url) -> Result<(), Error> {
        let origin = site.origin();
        let asked = PermissionRequestedEventHandler::create(Box::new(move |_, request| {
            let Some(request) = request else { return Ok(()) };
            let (mut kind, mut from) = (Default::default(), PWSTR::null());
            unsafe {
                request.PermissionKind(&mut kind)?;
                request.Uri(&mut from)?;
            }
            let from = take_pwstr(from);
            let is_site = Url::parse(&from).is_ok_and(|from| from.origin() == origin);
            if kind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS && is_site {
                unsafe { request.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)? };
            }
            Ok(())
        }));
        let mut token = 0;
        unsafe { self.view.webview().add_PermissionRequested(&asked, &mut token)? };
        Ok(())
    }

    /// Gives a site the permission to send messages before it asks. Only for an account that never
    /// opened: some sites, such as WhatsApp, remember that they had none and would stay silent
    /// without saying why.
    pub fn allow_messages(&self, site: &Url) -> Result<(), Error> {
        let done = SetPermissionStateCompletedHandler::create(Box::new(|result| result));
        let origin = HSTRING::from(site.origin().ascii_serialization());
        unsafe {
            let profile = self.view.webview().cast::<ICoreWebView2_13>()?.Profile()?;
            profile.cast::<ICoreWebView2Profile4>()?.SetPermissionState(
                COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
                &origin,
                COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                &done,
            )?;
        }
        Ok(())
    }

    /// Gets a picture of the page as a circle of this side: the color and opacity of each pixel,
    /// or nothing if the page cannot give it.
    pub fn picture(
        &self,
        address: &str,
        side: u32,
        done: impl FnOnce(Option<Vec<u8>>) + 'static,
    ) -> Result<(), Error> {
        let script = format!("({})({}, {side})", include_str!("picture.js"), json!(address));
        let call = json!({ "expression": script, "awaitPromise": true, "returnByValue": true });
        let received =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
                let pixels = result.ok().and_then(|()| {
                    let answer: serde_json::Value = serde_json::from_str(&answer).ok()?;
                    from_hex(answer["result"]["value"].as_str()?)
                });
                done(pixels.filter(|pixels| pixels.len() == (side * side * 4) as usize));
                Ok(())
            }));
        unsafe {
            self.view.webview().CallDevToolsProtocolMethod(
                &HSTRING::from("Runtime.evaluate"),
                &HSTRING::from(call.to_string()),
                &received,
            )?;
        }
        Ok(())
    }

    pub fn set_sound(&self, sound: Sound) -> Result<(), Error> {
        unsafe { self.view.webview().cast::<ICoreWebView2_8>()?.SetIsMuted(sound.muted)? };
        if self.volume.borrow().volume == sound.volume {
            return Ok(());
        }
        let volume = f64::from(sound.volume) / 100.0;
        self.view.evaluate_script(&format!("postMessage([\"lente-volume\", {volume}], \"*\")"))?;
        // For the next pages of the site.
        self.put_volume_script(sound.volume, || Ok(()))
    }

    /// Replaces the script that gives the volume, and calls `done` when it is in place.
    fn put_volume_script(
        &self,
        volume: u8,
        done: impl FnOnce() -> windows::core::Result<()> + 'static,
    ) -> Result<(), Error> {
        let webview = self.view.webview();
        self.volume.borrow_mut().volume = volume;
        let current = self.volume.clone();
        let added = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new({
            let webview = webview.clone();
            move |result, id| {
                result?;
                // While the volume moves, several scripts are on their way. The last one stays.
                let old = if current.borrow().volume == volume {
                    current.borrow_mut().id.replace(id)
                } else {
                    Some(id)
                };
                if let Some(old) = old {
                    remove_script(&webview, &old)?;
                }
                done()
            }
        }));
        let script = HSTRING::from(volume_script(volume));
        unsafe { webview.AddScriptToExecuteOnDocumentCreated(&script, &added)? };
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

    pub fn go_to(&self, url: &Url) -> Result<(), Error> {
        Ok(self.view.load_url(url.as_str())?)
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

    /// Deletes what the sites of the profile saved, such as the sessions. The page must stay open
    /// until `done` is called.
    pub fn clear_profile(
        &self,
        done: impl FnOnce(windows::core::Result<()>) + 'static,
    ) -> Result<(), Error> {
        let cleared = ClearBrowsingDataCompletedHandler::create(Box::new(|result| {
            done(result);
            Ok(())
        }));
        unsafe {
            self.view
                .webview()
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile2>()?
                .ClearBrowsingDataAll(&cleared)?;
        }
        Ok(())
    }

    /// The process behind the pages, which they share.
    pub fn engine(&self) -> Option<u32> {
        let mut process = 0;
        unsafe { self.view.webview().BrowserProcessId(&mut process) }.ok()?;
        Some(process)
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

/// A window that a page opened apart from Lente. It can be gone at any moment, and then nothing
/// happens.
pub struct OwnWindow(HWND);

impl OwnWindow {
    /// The ones that the pages of an engine have open, such as those to sign in.
    pub fn all(engine: u32) -> Vec<Self> {
        unsafe extern "system" fn add(window: HWND, search: LPARAM) -> BOOL {
            let (engine, found) = unsafe { &mut *(search.0 as *mut (u32, Vec<OwnWindow>)) };
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
            if process == *engine && unsafe { IsWindowVisible(window) }.as_bool() {
                found.push(OwnWindow(window));
            }
            true.into()
        }
        let mut search = (engine, Vec::new());
        // On failure there are fewer, or none.
        let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut search as isize)) };
        search.1
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.0, SW_HIDE) };
    }

    pub fn show(&self) {
        let _ = unsafe { ShowWindow(self.0, SW_SHOWNA) };
    }

    pub fn close(&self) {
        let _ = unsafe { PostMessageW(Some(self.0), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// Ctrl without Alt: both together write other characters.
pub fn is_ctrl_pressed() -> bool {
    let is_pressed = |key| unsafe { GetAsyncKeyState(key) } < 0;
    is_pressed(i32::from(VK_CONTROL.0)) && !is_pressed(i32::from(VK_MENU.0))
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

fn volume_script(volume: u8) -> String {
    format!("({})({})", include_str!("volume.js"), f64::from(volume) / 100.0)
}

fn remove_script(webview: &ICoreWebView2, id: &str) -> windows::core::Result<()> {
    unsafe { webview.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id)) }
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    text.as_bytes()
        .chunks(2)
        .map(|pair| match pair {
            [high, low] => Some((digit(*high)? * 16 + digit(*low)?) as u8),
            _ => None,
        })
        .collect()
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

/// WhatsApp Web sends phones to a page that asks for a computer, so there only the width changes.
pub fn works_on_phones(url: &str) -> bool {
    !Url::parse(url).is_ok_and(|url| url.host_str() == Some("web.whatsapp.com"))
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
    fn reads_hexadecimal() {
        assert_eq!(from_hex("00ff1a"), Some(vec![0, 255, 26]));
        assert_eq!(from_hex("0"), None);
        assert_eq!(from_hex("xy"), None);
    }

    #[test]
    fn whatsapp_web_does_not_work_on_phones() {
        assert!(!works_on_phones("https://web.whatsapp.com/"));
        assert!(works_on_phones("https://www.instagram.com/"));
    }

    #[test]
    fn mobile_user_agent_uses_the_engine_version() {
        let agent = mobile_user_agent("159.0.4402.78");
        assert!(agent.contains("Chrome/159.0.0.0 Mobile"), "{agent}");
    }
}
