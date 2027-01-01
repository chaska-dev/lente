//! Connects the window, the accounts and their web pages.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::{Arc, Mutex},
    task::{Poll, Waker},
    thread,
    time::{Duration, Instant},
};

use slint::{
    ComponentHandle, Model, ModelRc, PlatformError, Timer, TimerMode, VecModel,
    winit_030::{
        EventResult, WinitWindowAccessor,
        winit::{
            event::WindowEvent,
            keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
            platform::windows::{CornerPreference, WindowExtWindows},
            window::{Theme as WindowTheme, Window},
        },
    },
};
use url::Url;
use wry::WebContext;

use crate::{
    browser::{
        self, Area, Message, NewWindow, OwnWindow, Page, PageEvents, PageOptions, Placement,
    },
    config::{
        Account, AccountDraft, Config, Corner, GroupColor, GroupStyle, LogoSource, Place, Row,
        Sound, Theme, ViewMode, parse_url,
    },
    language::{self, Language, tr},
    links::{self, Target},
    lock::{self, Lock},
    menu::{self, Menu},
    notice::{self, MAX_NOTICES, Notice},
    picture::{self, Crop, Kind, Original, Picture},
    sight,
    split::{Division, EMPTY, MAX_PAGES, Rect, Split},
    ui::{
        AccountForm, CornerChoice, DividerView, Drag, DropPlace, GroupForm, GroupItem, GroupMember,
        KeyTask, LanguageChoice, ListRow, Logic, LogoKind, MainWindow, MenuAction, MenuWindow,
        Mini, NoticeWindow, PageDivision, PaneView, Panel, RowKind, Sites, ThemeChoice,
        UpdateState,
    },
    update::{self, Release},
};

/// How often Lente looks for a new version, besides when it opens.
const UPDATE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Leaves the start of the app to the accounts.
const UPDATE_DELAY: Duration = Duration::from_secs(5);
/// Sides of the pictures in the list, as the interface draws them.
const LIST_PHOTO: f32 = 42.0;
const LIST_LOGO: f32 = 13.8;
const FOLDER_PHOTO: f32 = 16.0;
/// How much larger the settings show the account of the example.
const SAMPLE_ZOOM: f32 = 2.3;
/// The side of the picture where an account is asked about or started.
const LARGE_PHOTO: f32 = 88.0;
/// The side of the picture of a notice, and of the one the page gives for it, in pixels.
const NOTICE_PHOTO: f32 = 48.0;
const NOTICE_PICTURE: u32 = 96;
/// How long a page takes to count the messages that were waiting.
const UNREAD_DELAY: Duration = Duration::from_secs(15);
/// Longer sounds are not alerts. WebView2 takes some seconds to tell that a sound ended.
const SHORT_SOUND: Duration = Duration::from_secs(6);
const SUSPEND_CHECK_INTERVAL: Duration = Duration::from_secs(10);
/// Short, so the pages are back at once when the window is uncovered.
const SIGHT_CHECK_INTERVAL: Duration = Duration::from_millis(250);
/// How long the window must be out of sight, so switching windows quickly changes nothing.
const REST_DELAY: Duration = Duration::from_secs(3);
/// Opening a page stops the drawing for a moment, so the mark of the button slides first.
const MODE_DELAY: Duration = Duration::from_millis(200);
/// Width of the page in mobile mode, in logical pixels: a typical phone.
const MOBILE_WIDTH: f32 = 412.0;
/// The same for sites that do not work on phones, which do not fit in less.
const NARROW_WIDTH: f32 = 620.0;
/// The space between pages, and the bar above each when there are several. In logical pixels.
const PAGE_GAP: f32 = 8.0;
const PAGE_BAR: f32 = 32.0;
/// The frame that marks the active page.
const PAGE_FRAME: f32 = 2.0;
/// How many accounts the tile of a closed folder shows.
const FOLDER_PREVIEW: usize = 4;

struct LoadedPage {
    page: Page,
    mode: ViewMode,
    /// `None` while the page is on screen.
    hidden_since: Option<Instant>,
    opened: Instant,
    /// How many messages wait, according to its title.
    unread: u32,
    /// It announces its messages, so its title is not needed to know about them.
    tells_messages: bool,
    /// When it started to sound, if nobody was looking at it.
    sound_since: Option<Instant>,
    /// The last notice that only said there was something new.
    told: Option<Instant>,
}

/// What the open form will do to the photo when it is saved.
enum PhotoChange {
    Keep,
    Set(Picture),
    Remove,
}

/// The logo of a site, and the same picture ready to be shown.
struct Logo {
    picture: Picture,
    image: slint::Image,
}

impl From<Picture> for Logo {
    fn from(picture: Picture) -> Self {
        Self { image: picture.to_slint(), picture }
    }
}

/// An account on its way to a place among the pages.
struct PageDrag {
    id: i32,
    /// How it would be if the account were dropped now.
    preview: Split,
}

struct App {
    /// For what the pages report later.
    this: Weak<RefCell<App>>,
    window: MainWindow,
    data_dir: PathBuf,
    config: Config,
    context: WebContext,
    /// Accounts without an entry here are suspended.
    pages: HashMap<i32, LoadedPage>,
    /// Accounts whose page opens when they are on screen: the user started them and nothing
    /// suspended them since. Some changes close a page only to open it again.
    started: HashSet<i32>,
    /// Accounts just added.
    never_opened: HashSet<i32>,
    /// Where to return when a suspended account is opened again.
    last_urls: HashMap<i32, Url>,
    /// The accounts on screen.
    split: Split,
    /// The accounts in the order they were last used, from the latest.
    recent: Vec<i32>,
    drag: Option<PageDrag>,
    /// Since when nobody can see the window.
    unseen_since: Option<Instant>,
    photos: HashMap<i32, slint::Image>,
    photo_change: PhotoChange,
    /// The menu of a row, while it is open.
    menu: Option<Menu>,
    /// Tells the open menu from the one before it, which can still be closing.
    menus_opened: u32,
    /// From the oldest. At most one of each account.
    notices: Vec<Notice>,
    /// The photo being cropped.
    original: Option<Original>,
    /// The logos the sites have.
    logos: HashMap<i32, Logo>,
    /// Sites whose logo comes with Lente, sharp at any size.
    known_sites: Vec<(Url, slint::Image)>,
    /// The logos the user chose.
    own_logos: HashMap<i32, slint::Image>,
    /// The logo chosen in the open form.
    new_logo: Option<Picture>,
    dark: bool,
    /// The accounts are out of sight until the user writes the key.
    locked: bool,
    /// No key is checked before.
    wait_until: Option<Instant>,
    /// The last time the user did something in Lente.
    last_used: Instant,
    /// The windows of the pages that were hidden when Lente was locked.
    covered: Vec<OwnWindow>,
    /// The process of the last page that opened.
    engine: Option<u32>,
    /// The page that is deleting the session of an account whose key was forgotten.
    wiper: Option<Page>,
    /// The new version, once found.
    release: Option<Release>,
    /// The new program, once downloaded.
    downloaded: Option<PathBuf>,
    /// The program to open after closing this one.
    restart: Option<PathBuf>,
}

/// Shows the window and returns when the user closes it, with the program to open next if there
/// was an update.
pub fn run(data_dir: PathBuf, config: Config) -> Result<Option<PathBuf>, PlatformError> {
    menu::set_up()?;
    let window = MainWindow::new()?;
    language::apply_to_window();
    window.set_version(env!("CARGO_PKG_VERSION").into());
    window.set_data_path(data_dir.display().to_string().into());

    let locked = config.lock.is_some();
    let wait = config.lock.as_ref().map(Lock::wait).unwrap_or_default();
    let ids = || config.accounts.iter().map(|account| account.id);
    let photos = ids()
        .filter_map(|id| Some((id, Picture::load(&data_dir, Kind::Photo, id)?.to_slint())))
        .collect();
    let logos = ids()
        .filter_map(|id| Some((id, Picture::load(&data_dir, Kind::SiteLogo, id)?.into())))
        .collect();
    let own_logos = ids()
        .filter_map(|id| Some((id, Picture::load(&data_dir, Kind::OwnLogo, id)?.to_slint())))
        .collect();
    let known_sites = window
        .global::<Sites>()
        .get_all()
        .iter()
        .map(|site| (Url::parse(&site.url).expect("the list has valid links"), site.logo))
        .collect();
    let app = Rc::new_cyclic(|this| {
        RefCell::new(App {
            this: this.clone(),
            window: window.clone_strong(),
            context: browser::context(&data_dir),
            data_dir,
            config,
            pages: HashMap::new(),
            started: HashSet::new(),
            never_opened: HashSet::new(),
            last_urls: HashMap::new(),
            split: Split::default(),
            recent: Vec::new(),
            drag: None,
            menu: None,
            menus_opened: 0,
            notices: Vec::new(),
            unseen_since: None,
            photos,
            photo_change: PhotoChange::Keep,
            original: None,
            logos,
            known_sites,
            own_logos,
            new_logo: None,
            dark: false,
            locked,
            wait_until: Some(Instant::now() + wait),
            last_used: Instant::now(),
            covered: Vec::new(),
            engine: None,
            wiper: None,
            release: None,
            downloaded: None,
            restart: None,
        })
    });
    connect(&window, &app);
    app.borrow_mut().apply_theme();
    if locked {
        app.borrow().show_lock();
    }
    app.borrow().refresh_list();
    // The system window does not exist until the event loop runs.
    let ready = app.clone();
    let handle = window.clone_strong();
    slint::spawn_local(async move {
        if let Ok(window) = handle.window().winit_window().await {
            window.set_undecorated_shadow(true);
            window.set_corner_preference(CornerPreference::Round);
            ready.borrow_mut().apply_theme();
        }
    })
    .map_err(|error| PlatformError::Other(error.to_string()))?;

    let suspender = Timer::default();
    suspender.start(TimerMode::Repeated, SUSPEND_CHECK_INTERVAL, {
        let app = app.clone();
        move || {
            let (mut app, now) = (app.borrow_mut(), Instant::now());
            app.suspend_idle(now);
            app.lock_unused(now);
        }
    });

    let watcher = Timer::default();
    watcher.start(TimerMode::Repeated, SIGHT_CHECK_INTERVAL, {
        let app = app.clone();
        move || app.borrow_mut().rest_unseen(Instant::now())
    });

    let look_for_updates = {
        let app = app.clone();
        move || {
            let mut app = app.borrow_mut();
            if app.config.notify_updates {
                app.check_update(false);
            }
        }
    };
    let updater = Timer::default();
    updater.start(TimerMode::Repeated, UPDATE_INTERVAL, look_for_updates.clone());
    Timer::single_shot(UPDATE_DELAY, look_for_updates);

    window.run()?;
    let mut app = app.borrow_mut();
    // Pages are children of the window, so they go first.
    app.notices.clear();
    app.pages.clear();
    app.wiper = None;
    Ok(app.restart.take())
}

fn connect(window: &MainWindow, app: &Rc<RefCell<App>>) {
    /// Connects a callback to a method of `App`.
    macro_rules! on {
        ($callback:ident, $method:ident $(, $argument:ident)*) => {{
            let app = Rc::downgrade(app);
            window.$callback(move |$($argument),*| {
                if let Some(app) = app.upgrade() {
                    app.borrow_mut().$method($($argument),*);
                }
            });
        }};
    }
    on!(on_select, select, id);
    on!(on_start_account, start, id);
    on!(on_back, back);
    on!(on_reload, reload);
    on!(on_suspend, suspend_account, id);
    on!(on_set_mobile, set_mobile, mobile);
    on!(on_toggle_sound, toggle_sound, id);
    on!(on_set_volume, set_volume, volume);
    on!(on_save_volume, save);
    on!(on_add_account, add_account);
    on!(on_edit_account, edit_account, id);
    on!(on_open_menu, open_menu, row, x, y);
    on!(on_save_account, save_account, form);
    on!(on_remove_photo, remove_photo);
    on!(on_crop_accepted, crop_photo, x, y, zoom);
    on!(on_crop_cancelled, close_crop);
    on!(on_delete_account, delete_account, id);
    on!(on_open_settings, open_settings);
    on!(on_close_panel, show_page);
    on!(on_set_suspend_minutes, set_suspend_minutes, minutes);
    on!(on_content_changed, place_pages);
    on!(on_toggle_folder, toggle_folder, id);
    on!(on_add_group, add_group);
    on!(on_edit_group, edit_group, id);
    on!(on_save_group, save_group, form);
    on!(on_delete_group, delete_group, id);
    on!(on_set_theme, set_theme, theme);
    on!(on_set_language, set_language, language);
    on!(on_set_logo_place, set_logo_place, place);
    on!(on_set_notice_place, set_notice_place, place);
    on!(on_set_private_notices, set_private_notices, private);
    on!(on_lock, lock);
    on!(on_unlock, unlock, key);
    on!(on_wipe, wipe);
    on!(on_open_key_form, open_key_form, task);
    on!(on_save_key, save_key, task, current, key, repeated, is_password);
    on!(on_set_lock_minutes, set_lock_minutes, minutes);
    on!(on_set_inside, set_inside, index, inside);
    on!(on_update, update);
    on!(on_dismiss_update, dismiss_update);
    on!(on_set_notify_updates, set_notify_updates, notify);
    on!(on_divide, divide, division);
    on!(on_add_page, add_page);
    on!(on_close_page, close_page, id);
    on!(on_move_divider, move_divider, vertical, to);
    on!(on_reset_divider, reset_divider, vertical);
    window.global::<Logic>().on_initials(|name| initials(&name).into());

    let weak = window.as_weak();
    window.on_drag(move || {
        if let Some(window) = weak.upgrade() {
            // Fails only if the button was released already, and then there is nothing to drag.
            window.window().with_winit_window(|window| window.drag_window().ok());
        }
    });
    let weak = Rc::downgrade(app);
    window.on_choose_photo(move || {
        choose_picture(&weak, ["Elegir foto", "Choose photo", "Escolher foto"], App::set_photo)
    });
    let weak = Rc::downgrade(app);
    // While the zoom moves, only the last width counts.
    let last_width = Rc::new(Cell::new(None));
    window.on_crop_resized(move |width| {
        last_width.set(Some(width));
        let (weak, last_width) = (weak.clone(), last_width.clone());
        // `App` can be in use when the photo appears.
        Timer::single_shot(Duration::ZERO, move || {
            if let (Some(app), Some(width)) = (weak.upgrade(), last_width.take()) {
                app.borrow().show_original(width);
            }
        });
    });
    let weak = Rc::downgrade(app);
    window.on_choose_logo(move || {
        choose_picture(&weak, ["Elegir logo", "Choose logo", "Escolher logo"], App::set_own_logo)
    });
    let weak = Rc::downgrade(app);
    window.global::<Drag>().on_dropped(move |id, target, place| {
        if let Some(app) = weak.upgrade() {
            app.borrow_mut().move_row(id, target, place);
        }
    });
    let weak = Rc::downgrade(app);
    window.global::<Drag>().on_moved(move || {
        if let Some(app) = weak.upgrade() {
            app.borrow_mut().drag_moved();
        }
    });
    let weak = Rc::downgrade(app);
    window.global::<Drag>().on_ended(move |accepted| {
        if let Some(app) = weak.upgrade() {
            app.borrow_mut().drag_ended(accepted);
        }
    });

    let app = Rc::downgrade(app);
    let weak_window = window.as_weak();
    window.window().on_winit_window_event(move |_, event| {
        if matches!(
            event,
            WindowEvent::Moved(_)
                | WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::ThemeChanged(_)
        ) {
            let app = app.clone();
            // Slint handles the event after this callback, so wait for the new layout.
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = app.upgrade() {
                    app.borrow_mut().window_changed();
                }
            });
        }
        if let WindowEvent::Focused(true) = event {
            let app = app.clone();
            // Sooner than the next check.
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = app.upgrade() {
                    app.borrow_mut().rest_unseen(Instant::now());
                }
            });
        }
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
            && event.physical_key == PhysicalKey::Code(KeyCode::KeyL)
            && browser::is_ctrl_pressed()
        {
            let app = app.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = app.upgrade() {
                    app.borrow_mut().lock();
                }
            });
        }
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
            && event.logical_key == Key::Named(NamedKey::Escape)
            && let Some(window) = weak_window.upgrade()
            && window.global::<Drag>().get_active()
        {
            let drag = window.global::<Drag>();
            drag.set_active(false);
            drag.invoke_ended(false);
        }
        EventResult::Propagate
    });
}

/// Asks for a picture and hands it to the app.
fn choose_picture(app: &Weak<RefCell<App>>, title: [&'static str; 3], done: fn(&mut App, &Path)) {
    let Some(app) = app.upgrade() else { return };
    // `App` must stay free while the dialog is open: the window keeps working behind it.
    let choice = slint::spawn_local(async move {
        let window = app.borrow().window.clone_strong();
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title(tr(title))
            .add_filter(tr(["Imágenes", "Pictures", "Imagens"]), &picture::EXTENSIONS);
        if let Ok(parent) = window.window().winit_window().await {
            dialog = dialog.set_parent(&*parent);
        }
        if let Some(file) = dialog.pick_file().await {
            done(&mut app.borrow_mut(), file.path());
        }
    });
    choice.expect("callbacks run inside the event loop");
}

impl App {
    fn selected(&self) -> Option<i32> {
        self.split.selected()
    }

    fn select(&mut self, id: i32) {
        self.split.select(id);
        self.used(id);
        self.show_page();
        self.focus_page();
    }

    fn used(&mut self, id: i32) {
        self.recent.retain(|other| *other != id);
        self.recent.insert(0, id);
    }

    /// Loads the page of an account and shows it.
    fn start(&mut self, id: i32) {
        self.started.insert(id);
        self.select(id);
    }

    /// With several pages, the keyboard goes to the active one.
    fn focus_page(&self) {
        if self.split.pages.len() > 1 && !self.locked {
            self.with_selected_page(Page::focus);
        }
    }

    /// Shows the accounts of the division. The suspended ones wait for the user to start them.
    fn show_page(&mut self) {
        if self.locked {
            // The pages come back with the key.
            return self.refresh_list();
        }
        self.close_crop();
        self.window.set_panel(Panel::Page);
        self.window.set_error(Default::default());
        self.hide_pages_except(&self.split.pages.clone());
        for (id, rect) in self.split.pages.clone().into_iter().zip(self.split.rects()) {
            if !self.started.contains(&id) {
                continue;
            }
            if let Err(error) = self.open(id, rect) {
                self.window.set_error(
                    format!(
                        "{}: {error}",
                        tr([
                            "No se pudo abrir la cuenta",
                            "Could not open the account",
                            "Não foi possível abrir a conta"
                        ])
                    )
                    .into(),
                );
            }
        }
        // What could not open, or closed while it was out of sight, has to be started again.
        self.started.retain(|id| self.pages.contains_key(id));
        self.refresh_list();
    }

    fn divide(&mut self, division: PageDivision) {
        self.split.divide(match division {
            PageDivision::One => Division::One,
            PageDivision::Columns => Division::Columns,
            PageDivision::Rows => Division::Rows,
            PageDivision::TwoTop => Division::TwoTop,
            PageDivision::TwoBottom => Division::TwoBottom,
            PageDivision::TwoLeft => Division::TwoLeft,
            PageDivision::TwoRight => Division::TwoRight,
            PageDivision::Grid => Division::Grid,
        });
        self.place_pages();
    }

    fn add_page(&mut self) {
        self.split.add_place();
        self.show_page();
    }

    fn close_page(&mut self, id: i32) {
        self.split.close_account(id);
        self.show_page();
    }

    /// Moves a line between pages to a point of the content area, in logical pixels.
    fn move_divider(&mut self, vertical: bool, to: f32) {
        let window = &self.window;
        let side = if vertical { window.get_content_width() } else { window.get_content_height() };
        self.split.move_line(vertical, to / side);
        self.place_pages();
    }

    fn reset_divider(&mut self, vertical: bool) {
        self.split.move_line(vertical, 0.5);
        self.place_pages();
    }

    /// Makes room for the dragged account where the pointer is.
    fn drag_moved(&mut self) {
        let window = self.window.clone_strong();
        let drag = window.global::<Drag>();
        let id = drag.get_item().id;
        if window.get_panel() != Panel::Page || self.config.get(id).is_none() {
            return;
        }
        let x = (drag.get_x() - window.get_content_x()) / window.get_content_width();
        let y = (drag.get_y() - window.get_content_y()) / window.get_content_height();
        let inside = (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y);
        if self.drag.is_none() {
            if !inside {
                return;
            }
            // Nothing can be drawn over a web page, so cards stand for them meanwhile.
            self.hide_pages();
            window.set_arranging(true);
        }
        let preview = if inside { self.split.drag(id, x, y) } else { self.split.clone() };
        if self.drag.as_ref().is_none_or(|drag| drag.preview != preview) {
            self.drag = Some(PageDrag { id, preview });
            self.refresh_panes();
        }
    }

    fn drag_ended(&mut self, accepted: bool) {
        let Some(drag) = self.drag.take() else { return };
        self.window.set_arranging(false);
        if accepted {
            self.split = drag.preview;
        }
        self.show_page();
        self.focus_page();
    }

    /// Someone clicked on a page: the controls act on it from now on.
    fn page_focused(&mut self, id: i32) {
        if self.window.get_panel() == Panel::Page
            && self.drag.is_none()
            && self.split.contains(id)
            && self.selected() != Some(id)
        {
            self.split.select(id);
            self.used(id);
            self.refresh_list();
        }
    }

    fn open(&mut self, id: i32, rect: Rect) -> Result<(), Box<dyn std::error::Error>> {
        let Some(account) = self.config.get(id) else { return Ok(()) };
        let placement = self.placement(rect, account);
        if let Some(loaded) = self.pages.get_mut(&id) {
            loaded.page.show(placement)?;
            loaded.hidden_since = None;
            return Ok(());
        }
        let url = self.last_urls.get(&id).unwrap_or(&account.url).as_str();
        let (profile, mode, dark) = (account.profile(), account.mode, self.dark);
        let sound = account.sound;
        let options = PageOptions {
            profile: &profile,
            url,
            mode,
            placement,
            dark,
            sound,
            messages_from: account.notices.then_some(&account.url),
        };
        let this = self.this.clone();
        let on_logo = move |address, png: Vec<u8>| {
            let this = this.clone();
            // `App` can be in use when the page reports it.
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = this.upgrade() {
                    app.borrow_mut().set_site_logo(id, &address, &png);
                }
            });
        };
        let this = self.this.clone();
        let on_focus = move || {
            let this = this.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = this.upgrade() {
                    app.borrow_mut().page_focused(id);
                }
            });
        };
        let this = self.this.clone();
        let on_sound = move || {
            let this = this.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = this.upgrade() {
                    app.borrow_mut().sound_changed(id);
                }
            });
        };
        let this = self.this.clone();
        let on_new_window = move |window| {
            let this = this.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = this.upgrade() {
                    app.borrow_mut().new_window(id, window);
                }
            });
        };
        let this = self.this.clone();
        let on_message = move |message| {
            let this = this.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = this.upgrade() {
                    app.borrow_mut().message_received(id, message);
                }
            });
        };
        let this = self.this.clone();
        let on_title = move |title: String| {
            let this = this.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(app) = this.upgrade() {
                    app.borrow_mut().title_changed(id, &title);
                }
            });
        };
        let this = self.this.clone();
        let on_lock = move || {
            let Some(app) = this.upgrade() else { return false };
            let has_lock = app.try_borrow().is_ok_and(|app| app.config.lock.is_some());
            if has_lock {
                Timer::single_shot(Duration::ZERO, move || app.borrow_mut().lock());
            }
            has_lock
        };
        let events = PageEvents {
            on_logo: Box::new(on_logo),
            on_focus: Box::new(on_focus),
            on_sound: Box::new(on_sound),
            on_new_window: Box::new(on_new_window),
            on_message: Box::new(on_message),
            on_title: Box::new(on_title),
            on_lock: Box::new(on_lock),
        };
        let page = self
            .window
            .window()
            .with_winit_window(|window| Page::open(window, &mut self.context, options, events))
            .ok_or(tr([
                "la ventana todavía no está lista",
                "the window is not ready yet",
                "a janela ainda não está pronta",
            ]))??;
        self.engine = page.engine();
        if self.never_opened.remove(&id) && account.notices {
            // Without it, the site asks later.
            let _ = page.allow_messages(&account.url);
        }
        self.pages.insert(
            id,
            LoadedPage {
                page,
                mode,
                hidden_since: None,
                opened: Instant::now(),
                unread: 0,
                tells_messages: false,
                sound_since: None,
                told: None,
            },
        );
        Ok(())
    }

    /// A page asked for another window. The links that the user opens go where they belong.
    fn new_window(&mut self, from: i32, window: NewWindow) {
        if self.locked {
            return;
        }
        let url = window.url.clone();
        if !window.by_user || window.is_popup || !matches!(url.scheme(), "http" | "https") {
            return self.open_window(window);
        }
        if window.with_ctrl {
            return self.open_in_browser(&url);
        }
        let to = links::destination(&url);
        let current = self.pages.get(&from).and_then(|loaded| loaded.page.url());
        match links::target(&self.config.accounts, from, current.as_ref(), &to) {
            Target::Same => self.open_link(from, &to),
            Target::Accounts(ids) => match ids[..] {
                [id] => self.open_link(id, &to),
                _ => self.ask_for_account(ids, url, to),
            },
            Target::Window => self.open_window(window),
            // The pages that redirect also warn about dangerous sites, so they are not skipped.
            Target::Browser => self.open_in_browser(&url),
        }
    }

    fn open_window(&self, window: NewWindow) {
        if let Err(error) = window.open() {
            self.window.set_error(error.to_string().into());
        }
    }

    fn open_in_browser(&self, url: &Url) {
        self.window.invoke_open_in_browser(url.as_str().into());
    }

    /// Opens a link in an account, and starts it if it is suspended.
    fn open_link(&mut self, id: i32, url: &Url) {
        let url = links::for_account(url);
        let opened = self.pages.get(&id).map(|loaded| loaded.page.go_to(&url));
        if opened.is_none() {
            self.last_urls.insert(id, url);
        }
        self.start(id);
        if let Some(Err(error)) = opened {
            self.window.set_error(error.to_string().into());
        }
    }

    /// Several accounts can open the link, so the user chooses. `url` is how the page had it.
    fn ask_for_account(&mut self, mut ids: Vec<i32>, url: Url, to: Url) {
        let recent = &self.recent;
        ids.sort_by_key(|id| recent.iter().position(|other| other == id).unwrap_or(usize::MAX));
        let accounts = ids.iter().filter_map(|id| self.config.get(*id));
        let accounts = model(accounts.map(|account| self.account_row(account)));
        let fill = move |menu: &MenuWindow| menu.set_accounts(accounts);
        self.show_menu(fill, None, move |app, action, id| match action {
            MenuAction::OpenLink => app.open_link(id, &to),
            MenuAction::OpenInBrowser => app.open_in_browser(&url),
            _ => {}
        });
    }

    /// Whether the messages of an account are announced now. Those of a page that the user is
    /// looking at are not.
    fn announces(&self, id: i32) -> bool {
        let is_seen = !self.locked
            && self.split.contains(id)
            && self.window.get_panel() == Panel::Page
            && notice::is_in_front(&self.window);
        self.config.notices != Corner::Hidden
            && self.config.get(id).is_some_and(|account| account.notices)
            && !is_seen
    }

    /// Whether the notices only tell which account has something new.
    fn hides_messages(&self) -> bool {
        self.config.private_notices || self.locked
    }

    /// A page announced a message. Its picture comes first, and then it is shown.
    fn message_received(&mut self, id: i32, message: Message) {
        let Some(loaded) = self.pages.get_mut(&id) else { return };
        loaded.tells_messages = true;
        if !self.announces(id) {
            return message.closed();
        }
        let address = message.picture.clone();
        let this = self.this.clone();
        let show = move |pixels: Option<Vec<u8>>| {
            Timer::single_shot(Duration::ZERO, move || {
                let Some(app) = this.upgrade() else { return };
                let picture = pixels.map(|pixels| picture::from_pixels(&pixels, NOTICE_PICTURE));
                let (title, body) = (message.title.clone(), message.body.clone());
                app.borrow_mut().announce(id, Some(message), &title, &body, picture);
            });
        };
        let page = self.pages.get(&id).map(|loaded| &loaded.page);
        match page.filter(|_| !address.is_empty() && !self.hides_messages()) {
            // If the call fails, the message goes with it. WebView2 is then gone too.
            Some(page) => drop(page.picture(&address, NOTICE_PICTURE, show)),
            None => show(None),
        }
    }

    /// Some sites do not announce messages, but their title says how many wait.
    fn title_changed(&mut self, id: i32, title: &str) {
        let Some(loaded) = self.pages.get_mut(&id) else { return };
        let count = unread(title);
        let has_more = count > loaded.unread;
        loaded.unread = count;
        if has_more {
            self.something_new(id);
        }
    }

    /// A page started or stopped playing sound. One that plays something short while nobody looks
    /// at it is usually telling about a message.
    fn sound_changed(&mut self, id: i32) {
        self.refresh_list();
        let is_away = self.announces(id);
        let Some(loaded) = self.pages.get_mut(&id) else { return };
        if loaded.page.is_playing_audio() {
            loaded.sound_since = is_away.then(Instant::now);
        } else if loaded.sound_since.take().is_some_and(|since| since.elapsed() < SHORT_SOUND) {
            self.something_new(id);
        }
    }

    /// An account has something new, and all that is known is that. Lente does not look for it in
    /// the page: it only uses what the page tells the browser.
    fn something_new(&self, id: i32) {
        let this = self.this.clone();
        // The site can be about to announce it, which is better.
        Timer::single_shot(Duration::from_secs(1), move || {
            let Some(app) = this.upgrade() else { return };
            let mut app = app.borrow_mut();
            let is_away = app.announces(id);
            let Some(loaded) = app.pages.get_mut(&id) else { return };
            // At first, the page is only counting the old messages.
            let is_old = loaded.opened.elapsed() < UNREAD_DELAY;
            // The title and the sound can tell about the same message.
            let is_told = loaded.told.is_some_and(|told| told.elapsed() < SHORT_SOUND);
            if !is_away || is_old || is_told || loaded.tells_messages {
                return;
            }
            loaded.told = Some(Instant::now());
            let count = loaded.unread;
            let mut body = match count {
                0 => tr(["Sonó un aviso.", "An alert sounded.", "Um aviso tocou."]).to_owned(),
                _ => format!("{count} {}.", tr(["sin leer", "unread", "não lidas"])),
            };
            if app.config.get(id).is_some_and(|account| links::is_whatsapp(&account.url)) {
                body.push_str(tr([
                    " Para leerlo aquí, activa los avisos en WhatsApp.",
                    " To read it here, turn on WhatsApp notifications.",
                    " Para ler aqui, ative os avisos no WhatsApp.",
                ]));
            }
            app.announce(id, None, something_new(), &body, None);
        });
    }

    /// Shows a notice of an account in the corner that the user chose. If the notices are private,
    /// it only tells that the account has something new.
    fn announce(
        &mut self,
        id: i32,
        message: Option<Message>,
        title: &str,
        body: &str,
        picture: Option<slint::Image>,
    ) {
        let account = self.config.get(id);
        let item = account.map(|account| self.account_row_at(account, NOTICE_PHOTO / LIST_PHOTO));
        let is_private = self.hides_messages();
        let (title, body, picture) = match is_private {
            true => (account.map_or("", |account| &account.name), something_new(), None),
            false => (title, body, picture),
        };
        let picture = picture.map(|picture| self.shown_at(&picture, NOTICE_PHOTO));
        let dark = self.dark;
        let fill = |window: &NoticeWindow| {
            window.set_item(item.unwrap_or_default());
            window.set_is_private(is_private);
            window.set_from(title.into());
            window.set_body(body.into());
            window.set_has_picture(picture.is_some());
            window.set_picture(picture.unwrap_or_default());
            window.invoke_set_dark(dark);
        };
        let mut notice = match self.notices.iter().position(|notice| notice.id == id) {
            Some(index) => self.notices.remove(index),
            None => {
                let this = self.this.clone();
                let done = move |clicked| {
                    if let Some(app) = this.upgrade() {
                        app.borrow_mut().notice_done(id, clicked);
                    }
                };
                match Notice::new(id, done) {
                    Ok(notice) => notice,
                    Err(error) => return self.window.set_error(error.to_string().into()),
                }
            }
        };
        notice.fill(message, fill);
        self.notices.push(notice);
        if self.notices.len() > MAX_NOTICES {
            self.notices.remove(0);
        }
        self.arrange_notices();
    }

    fn arrange_notices(&self) {
        if let Err(error) = notice::arrange(&self.notices, &self.window, self.config.notices) {
            self.window.set_error(error.to_string().into());
        }
    }

    /// The time of a notice ended, or the user closed it or clicked on it.
    fn notice_done(&mut self, id: i32, clicked: bool) {
        let Some(index) = self.notices.iter().position(|notice| notice.id == id) else { return };
        let notice = self.notices.remove(index);
        self.arrange_notices();
        if clicked {
            self.window.window().with_winit_window(|window| {
                window.set_minimized(false);
                window.focus_window();
            });
            if self.config.get(id).is_some() {
                self.start(id);
            }
            notice.click();
        }
    }

    /// Keeps the logo of the account's own site. Other sites, such as a login page, do not count.
    fn set_site_logo(&mut self, id: i32, address: &Url, png: &[u8]) {
        if !self.config.get(id).is_some_and(|account| is_same_site(&account.url, address)) {
            return;
        }
        // A site can have no logo, or a broken one. The account then shows none.
        let Ok(picture) = Picture::site_logo(png) else { return };
        if self.logos.get(&id).is_some_and(|logo| logo.picture == picture) {
            return;
        }
        if let Err(error) = picture.save(&self.data_dir, Kind::SiteLogo, id) {
            self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudo guardar el logo del sitio",
                        "Could not save the site's logo",
                        "Não foi possível salvar o logo do site"
                    ])
                )
                .into(),
            );
        }
        self.logos.insert(id, picture.into());
        self.refresh_list();
    }

    fn remove_site_logo(&mut self, id: i32) {
        self.logos.remove(&id);
        if let Err(error) = Picture::delete(&self.data_dir, Kind::SiteLogo, id) {
            self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudo borrar el logo del sitio",
                        "Could not delete the site's logo",
                        "Não foi possível excluir o logo do site"
                    ])
                )
                .into(),
            );
        }
    }

    /// Hides whatever is on screen and starts counting its idle time.
    fn hide_pages(&mut self) {
        self.hide_pages_except(&[]);
    }

    fn hide_pages_except(&mut self, shown: &[i32]) {
        for (_, loaded) in self
            .pages
            .iter_mut()
            .filter(|(id, loaded)| loaded.hidden_since.is_none() && !shown.contains(id))
        {
            loaded.hidden_since = Some(Instant::now());
            if let Err(error) = loaded.page.hide() {
                self.window.set_error(error.to_string().into());
            }
        }
    }

    fn suspend(&mut self, id: i32) {
        if let Some(loaded) = self.pages.remove(&id)
            && let Some(url) = loaded.page.url()
        {
            self.last_urls.insert(id, url);
        }
    }

    /// Suspends an account at the request of the user, even if it is on screen.
    fn suspend_account(&mut self, id: i32) {
        self.split.close_account(id);
        self.suspend(id);
        self.started.remove(&id);
        if self.window.get_panel() == Panel::Page {
            self.show_page();
        } else {
            self.refresh_list();
        }
    }

    /// Lets the pages rest while the window is minimized or covered.
    fn rest_unseen(&mut self, now: Instant) {
        // With no pages on screen there is nothing to save.
        if self.locked || self.pages.values().all(|loaded| loaded.hidden_since.is_some()) {
            return;
        }
        let window = self.window.window().with_winit_window(browser::handle).flatten();
        if window.is_none_or(sight::is_in_sight) {
            self.unseen_since = None;
        } else {
            self.unseen_since.get_or_insert(now);
        }
        let resting = self.unseen_since.is_some_and(|since| now - since >= REST_DELAY);
        for loaded in self.pages.values().filter(|loaded| loaded.hidden_since.is_none()) {
            // If it fails, it is tried again at the next check.
            let _ = loaded.page.rest(resting);
        }
    }

    fn suspend_idle(&mut self, now: Instant) {
        let minutes = self.config.suspend_after_minutes;
        let idle: Vec<i32> = self
            .pages
            .iter()
            .filter(|(id, loaded)| {
                is_idle(loaded.hidden_since, now, minutes)
                    && self.config.get(**id).is_some_and(|account| !account.keep_active)
                    && !loaded.page.is_playing_audio()
            })
            .map(|(id, _)| *id)
            .collect();
        if idle.is_empty() {
            return;
        }
        for id in idle {
            self.suspend(id);
            self.started.remove(&id);
        }
        self.refresh_list();
    }

    fn back(&mut self) {
        self.with_selected_page(Page::back);
    }

    fn reload(&mut self) {
        let Some(id) = self.selected() else { return };
        if self.pages.get(&id).is_some_and(|loaded| loaded.page.reload().is_err()) {
            // The engine closed, for example because of a failure. Every page shares it, so all of
            // them start over.
            for id in self.pages.keys().copied().collect::<Vec<_>>() {
                self.suspend(id);
            }
            self.show_page();
        }
    }

    fn with_selected_page(
        &self,
        action: impl FnOnce(&Page) -> Result<(), Box<dyn std::error::Error>>,
    ) {
        if let Some(loaded) = self.selected().and_then(|id| self.pages.get(&id))
            && let Err(error) = action(&loaded.page)
        {
            self.window.set_error(error.to_string().into());
        }
    }

    fn toggle_sound(&mut self, id: i32) {
        if let Some(sound) = self.config.sound_mut(id) {
            sound.toggle();
            self.apply_sound(id);
            self.save();
        }
    }

    /// Follows the volume control, which asks to save when it is released.
    fn set_volume(&mut self, volume: i32) {
        let Some(id) = self.selected() else { return };
        if let Some(sound) = self.config.sound_mut(id) {
            sound.set_volume(volume.clamp(0, 100) as u8);
            self.apply_sound(id);
        }
    }

    fn apply_sound(&mut self, id: i32) {
        if let (Some(account), Some(loaded)) = (self.config.get(id), self.pages.get(&id))
            && let Err(error) = loaded.page.set_sound(account.sound)
        {
            self.window.set_error(error.to_string().into());
        }
        self.refresh_list();
    }

    fn set_mobile(&mut self, mobile: bool) {
        let mode = view_mode(mobile);
        let Some(id) = self.selected() else { return };
        let Some(account) = self.config.accounts.iter_mut().find(|a| a.id == id) else { return };
        if account.mode == mode {
            return;
        }
        account.mode = mode;
        self.refresh_list();
        self.save();
        let this = self.this.clone();
        Timer::single_shot(MODE_DELAY, move || {
            if let Some(app) = this.upgrade() {
                app.borrow_mut().apply_mode(id);
            }
        });
    }

    /// Sites can send a format to an address of its own, such as a login or a notice. The other
    /// format must not open there.
    fn suspend_for_mode(&mut self, id: i32) {
        self.suspend(id);
        if let (Some(account), Some(last)) = (self.config.get(id), self.last_urls.get(&id))
            && !is_one_site(last, &account.url)
        {
            self.last_urls.remove(&id);
        }
    }

    /// The user agent is fixed when a page is created, so the page is opened again.
    fn apply_mode(&mut self, id: i32) {
        // The account can be gone by now, or back in the mode it had.
        let Some(mode) = self.config.get(id).map(|account| account.mode) else { return };
        if self.pages.get(&id).is_some_and(|loaded| loaded.mode == mode) {
            return;
        }
        self.suspend_for_mode(id);
        let on_screen = self.window.get_panel() == Panel::Page && self.split.contains(id);
        if on_screen && self.drag.is_none() {
            self.show_page();
        } else if !self.split.contains(id) {
            self.started.remove(&id);
            self.refresh_list();
        }
    }

    fn add_account(&mut self) {
        self.open_form(AccountForm {
            tone: self.config.next_id(),
            notices: true,
            ..Default::default()
        });
    }

    fn edit_account(&mut self, id: i32) {
        let Some(account) = self.config.get(id) else { return };
        let form = AccountForm {
            id,
            name: account.name.as_str().into(),
            url: account.url.as_str().into(),
            mobile: account.mode == ViewMode::Mobile,
            keep_active: account.keep_active,
            notices: account.notices,
            tone: id,
            photo: self.photos.get(&account.id).cloned().unwrap_or_default(),
            has_photo: self.photos.contains_key(&account.id),
            group: account.group.unwrap_or_default(),
            logo: match account.logo {
                LogoSource::Site => LogoKind::Site,
                LogoSource::Own => LogoKind::Own,
                LogoSource::None => LogoKind::None,
            },
            has_site_logo: self.site_logo(account).is_some(),
            site_logo: self.site_logo(account).unwrap_or_default(),
            own_logo: self.own_logos.get(&id).cloned().unwrap_or_default(),
            has_own_logo: self.own_logos.contains_key(&id),
        };
        self.open_form(form);
    }

    fn set_photo(&mut self, path: &Path) {
        match Original::open(path) {
            Ok(original) => {
                self.window.set_error(Default::default());
                let picture = original.shown_at(u32::MAX);
                let size = picture.size();
                self.window.set_crop_ratio(size.width as f32 / size.height as f32);
                self.window.set_crop_picture(picture);
                self.window.set_cropping(true);
                self.original = Some(original);
            }
            Err(error) => self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudo abrir la foto",
                        "Could not open the photo",
                        "Não foi possível abrir a foto"
                    ])
                )
                .into(),
            ),
        }
    }

    /// Prepares the photo being cropped for the width it has on screen, in logical pixels.
    fn show_original(&self, width: f32) {
        if let Some(original) = &self.original {
            let width = (width * self.window.window().scale_factor()).round() as u32;
            self.window.set_crop_picture(original.shown_at(width));
        }
    }

    fn crop_photo(&mut self, x: f32, y: f32, zoom: f32) {
        if let Some(original) = &self.original {
            let photo = original.crop(Crop { x, y, zoom });
            let mut form = self.window.get_form();
            form.photo = photo.to_slint();
            form.has_photo = true;
            self.window.set_form(form);
            self.photo_change = PhotoChange::Set(photo);
        }
        self.close_crop();
    }

    fn close_crop(&mut self) {
        self.window.set_cropping(false);
        self.window.set_crop_picture(Default::default());
        self.original = None;
    }

    fn set_own_logo(&mut self, path: &Path) {
        let mut form = self.window.get_form();
        match Picture::own_logo(path) {
            Ok(logo) => {
                form.own_logo = logo.to_slint();
                form.has_own_logo = true;
                form.logo = LogoKind::Own;
                self.window.set_form(form);
                self.window.set_error(Default::default());
                self.new_logo = Some(logo);
            }
            Err(error) => self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudo abrir el logo",
                        "Could not open the logo",
                        "Não foi possível abrir o logo"
                    ])
                )
                .into(),
            ),
        }
    }

    fn save_own_logo(&mut self, id: i32) {
        let Some(logo) = self.new_logo.take() else { return };
        self.own_logos.insert(id, logo.to_slint());
        self.refresh_list();
        if let Err(error) = logo.save(&self.data_dir, Kind::OwnLogo, id) {
            self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudo guardar el logo",
                        "Could not save the logo",
                        "Não foi possível salvar o logo"
                    ])
                )
                .into(),
            );
        }
    }

    fn remove_photo(&mut self) {
        let mut form = self.window.get_form();
        form.photo = Default::default();
        form.has_photo = false;
        self.window.set_form(form);
        self.photo_change = PhotoChange::Remove;
    }

    /// Applies the change made in the form.
    fn save_photo(&mut self, id: i32) {
        let result = match std::mem::replace(&mut self.photo_change, PhotoChange::Keep) {
            PhotoChange::Keep => return,
            PhotoChange::Set(photo) => {
                self.photos.insert(id, photo.to_slint());
                photo.save(&self.data_dir, Kind::Photo, id).map_err(|error| error.to_string())
            }
            PhotoChange::Remove => {
                self.photos.remove(&id);
                Picture::delete(&self.data_dir, Kind::Photo, id).map_err(|error| error.to_string())
            }
        };
        self.refresh_list();
        if let Err(error) = result {
            self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudo guardar la foto",
                        "Could not save the photo",
                        "Não foi possível salvar a foto"
                    ])
                )
                .into(),
            );
        }
    }

    fn open_form(&mut self, form: AccountForm) {
        self.photo_change = PhotoChange::Keep;
        self.new_logo = None;
        self.close_crop();
        self.hide_pages();
        self.window.set_error(Default::default());
        self.window.set_form(form);
        self.window.set_panel(Panel::Account);
    }

    fn save_account(&mut self, form: AccountForm) {
        let Some(url) = parse_url(&form.url) else {
            return self.window.set_error(
                tr([
                    "El link no es válido. Ejemplo: https://www.instagram.com",
                    "The link is not valid. Example: https://www.instagram.com",
                    "O link não é válido. Exemplo: https://www.instagram.com",
                ])
                .into(),
            );
        };
        let name = match form.name.trim() {
            "" => url.host_str().unwrap_or_default().trim_start_matches("www."),
            name => name,
        };
        let draft = AccountDraft {
            name: name.into(),
            url: url.clone(),
            mode: view_mode(form.mobile),
            keep_active: form.keep_active,
            notices: form.notices,
            group: (form.group != 0).then_some(form.group),
            logo: match form.logo {
                LogoKind::Site => LogoSource::Site,
                LogoKind::Own => LogoSource::Own,
                LogoKind::None => LogoSource::None,
            },
        };
        let id = match self.config.get(form.id) {
            Some(old) => {
                let url_changed = old.url != draft.url;
                if url_changed || old.mode != draft.mode {
                    self.suspend_for_mode(form.id);
                }
                if url_changed {
                    self.last_urls.remove(&form.id);
                    self.remove_site_logo(form.id);
                }
                self.config.update(form.id, draft);
                // It can be edited from the list without having it on screen.
                self.show_page();
                form.id
            }
            None => {
                let id = self.config.add(draft);
                self.never_opened.insert(id);
                self.start(id);
                id
            }
        };
        self.save_photo(id);
        self.save_own_logo(id);
        self.save();
    }

    fn open_menu(&mut self, row: ListRow, x: f32, y: f32) {
        let id = row.id;
        let is_group = matches!(row.kind, RowKind::Folder | RowKind::Separator);
        let fill = move |menu: &MenuWindow| menu.set_item(row);
        self.show_menu(fill, Some((x, y)), move |app, action, _| match action {
            MenuAction::Edit if is_group => app.edit_group(id),
            MenuAction::Edit => app.edit_account(id),
            MenuAction::Start => app.start(id),
            MenuAction::Suspend => app.suspend_account(id),
            MenuAction::ToggleSound => app.toggle_sound(id),
            MenuAction::Delete => app.ask_to_delete(id),
            // The others are for text and links.
            _ => {}
        });
    }

    /// Opens a menu at a point of the window, or where the pointer is. `act` gets what was chosen.
    fn show_menu(
        &mut self,
        fill: impl FnOnce(&MenuWindow),
        at: Option<(f32, f32)>,
        act: impl Fn(&mut Self, MenuAction, i32) + 'static,
    ) {
        self.menu = None;
        self.menus_opened += 1;
        let number = self.menus_opened;
        let this = self.this.clone();
        let act = Rc::new(act);
        let done = move |chosen| {
            let (this, act) = (this.clone(), act.clone());
            // The menu cannot be destroyed while it is telling this.
            Timer::single_shot(Duration::ZERO, move || {
                let Some(app) = this.upgrade() else { return };
                let mut app = app.borrow_mut();
                if app.menus_opened != number || app.menu.take().is_none() {
                    return;
                }
                if let Some((action, id)) = chosen {
                    act(&mut app, action, id);
                }
            });
        };
        match Menu::open(&self.window, fill, self.dark, at, done) {
            Ok(menu) => self.menu = Some(menu),
            Err(error) => self.window.set_error(error.to_string().into()),
        }
    }

    fn ask_to_delete(&mut self, id: i32) {
        let Some(account) = self.config.get(id) else { return };
        self.window.set_to_delete(self.account_row_at(account, LARGE_PHOTO / LIST_PHOTO));
        self.close_crop();
        self.hide_pages();
        self.window.set_error(Default::default());
        self.window.set_panel(Panel::Delete);
    }

    fn delete_account(&mut self, id: i32) {
        let Some(account) = self.config.get(id) else { return };
        let profile = account.profile();
        if let Err(error) = self.delete_profile(id, &profile) {
            return self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudieron borrar los datos de la cuenta",
                        "Could not delete the account's data",
                        "Não foi possível excluir os dados da conta"
                    ])
                )
                .into(),
            );
        }
        self.last_urls.remove(&id);
        self.notices.retain(|notice| notice.id != id);
        self.config.remove(id);
        self.split.close_account(id);
        self.show_page();
        self.remove_site_logo(id);
        self.own_logos.remove(&id);
        if let Err(error) = Picture::delete(&self.data_dir, Kind::OwnLogo, id) {
            self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudo borrar el logo",
                        "Could not delete the logo",
                        "Não foi possível excluir o logo"
                    ])
                )
                .into(),
            );
        }
        self.photo_change = PhotoChange::Remove;
        self.save_photo(id);
        self.save();
    }

    fn delete_profile(&mut self, id: i32, profile: &str) -> Result<(), Box<dyn std::error::Error>> {
        // WebView2 deletes a profile through one of its pages, so a suspended account needs one.
        let page = match self.pages.remove(&id) {
            Some(loaded) => loaded.page,
            None => self.open_blank(profile)?,
        };
        page.delete_profile()
    }

    /// An empty page, out of sight, to act on a profile.
    fn open_blank(&mut self, profile: &str) -> Result<Page, Box<dyn std::error::Error>> {
        self.window
            .window()
            .with_winit_window(|window| {
                let options = PageOptions {
                    profile,
                    url: "about:blank",
                    mode: ViewMode::Desktop,
                    placement: Placement::default(),
                    dark: self.dark,
                    sound: Sound::default(),
                    messages_from: None,
                };
                Page::open(window, &mut self.context, options, PageEvents::ignored())
            })
            .ok_or(tr([
                "la ventana todavía no está lista",
                "the window is not ready yet",
                "a janela ainda não está pronta",
            ]))?
    }

    /// Takes the accounts out of sight until the user writes the key. Their pages stay loaded, so
    /// they still tell about new messages.
    fn lock(&mut self) {
        if self.locked || self.config.lock.is_none() {
            return;
        }
        self.locked = true;
        self.close_crop();
        self.menu = None;
        self.notices.clear();
        self.window.global::<Drag>().set_active(false);
        self.drag = None;
        self.window.set_arranging(false);
        // Their idle time does not start: a suspended account would tell nothing.
        let on_screen = self.pages.iter().filter(|(_, loaded)| loaded.hidden_since.is_none());
        let stuck: Vec<i32> = on_screen
            .filter(|(_, loaded)| loaded.page.hide().is_err())
            .map(|(id, _)| *id)
            .collect();
        for id in stuck {
            self.suspend(id);
        }
        self.covered = self.engine.map(OwnWindow::all).unwrap_or_default();
        self.covered.iter().for_each(OwnWindow::hide);
        self.window.set_error(Default::default());
        self.window.set_panel(Panel::Page);
        self.show_lock();
        self.refresh_list();
    }

    fn show_lock(&self) {
        self.window.set_lock_error(Default::default());
        self.window.set_lock_wait(self.seconds_to_wait());
        self.window.set_locked(true);
    }

    /// Locks Lente when the user has done nothing in it for a while.
    fn lock_unused(&mut self, now: Instant) {
        let idle = lock::idle_time();
        if notice::is_in_front(&self.window) && idle < now - self.last_used {
            self.last_used = now - idle;
        }
        if is_idle(Some(self.last_used), now, self.config.lock_after_minutes) {
            self.lock();
        }
    }

    fn seconds_to_wait(&self) -> i32 {
        let left = self.wait_until.map(|until| until.saturating_duration_since(Instant::now()));
        left.unwrap_or_default().as_secs_f32().ceil() as i32
    }

    /// Whether the key is right. Without a lock, any is.
    fn check_key(&mut self, key: &str) -> bool {
        if self.seconds_to_wait() > 0 {
            return false;
        }
        let Some(lock) = &mut self.config.lock else { return true };
        lock.count_try();
        self.save();
        let Some(lock) = &mut self.config.lock else { return true };
        let opens = lock.opens(key);
        self.wait_until = Some(Instant::now() + lock.wait());
        if opens {
            self.save();
        }
        opens
    }

    fn unlock(&mut self, key: slint::SharedString) {
        if !self.locked || self.wiper.is_some() || key.is_empty() {
            return;
        }
        if self.check_key(&key) {
            return self.reveal();
        }
        self.window.set_lock_error(wrong_key().into());
        self.window.set_lock_wait(self.seconds_to_wait());
    }

    /// Brings back what the lock took out of sight.
    fn reveal(&mut self) {
        self.locked = false;
        self.last_used = Instant::now();
        self.window.set_locked(false);
        self.show_page();
        self.focus_page();
        self.covered.drain(..).for_each(|window| window.show());
    }

    /// The key was forgotten: deletes the sessions of every account, and then the lock.
    fn wipe(&mut self) {
        if !self.locked || self.window.get_wiping() {
            return;
        }
        self.window.set_wiping(true);
        self.window.set_lock_error(Default::default());
        self.covered.drain(..).for_each(|window| window.close());
        // An open page could save its session again.
        self.pages.clear();
        self.started.clear();
        self.last_urls.clear();
        self.refresh_list();
        self.wipe_next(self.config.accounts.iter().map(|account| account.id).collect());
    }

    fn wipe_next(&mut self, mut ids: Vec<i32>) {
        let Some(id) = ids.pop() else {
            self.never_opened.extend(self.config.accounts.iter().map(|account| account.id));
            self.config.lock = None;
            self.wait_until = None;
            self.save();
            self.window.set_wiping(false);
            return self.reveal();
        };
        let Some(profile) = self.config.get(id).map(Account::profile) else { return };
        let this = self.this.clone();
        let done = move |result: windows::core::Result<()>| {
            // The page cannot be closed while it is telling this.
            Timer::single_shot(Duration::ZERO, move || {
                let Some(app) = this.upgrade() else { return };
                let mut app = app.borrow_mut();
                app.wiper = None;
                match result {
                    Ok(()) => app.wipe_next(ids),
                    Err(error) => app.wipe_failed(&error.to_string()),
                }
            });
        };
        let started = self.open_blank(&profile).and_then(|page| {
            page.clear_profile(done)?;
            Ok(page)
        });
        match started {
            Ok(page) => self.wiper = Some(page),
            Err(error) => self.wipe_failed(&error.to_string()),
        }
    }

    /// Lente stays locked: some session can still be there.
    fn wipe_failed(&self, error: &str) {
        let failed = tr([
            "No se pudieron borrar las sesiones",
            "Could not delete the sessions",
            "Não foi possível apagar as sessões",
        ]);
        self.window.set_lock_error(format!("{failed}: {error}").into());
        self.window.set_wiping(false);
    }

    fn open_key_form(&mut self, task: KeyTask) {
        self.window.set_error(Default::default());
        self.window.set_key_task(task);
        self.window.set_panel(Panel::Key);
    }

    /// Creates, changes or removes the lock. The last two need the current key.
    fn save_key(
        &mut self,
        task: KeyTask,
        current: slint::SharedString,
        key: slint::SharedString,
        repeated: slint::SharedString,
        is_password: bool,
    ) {
        if task != KeyTask::Remove
            && let Some(problem) = lock::problem(&key, &repeated, is_password)
        {
            return self.window.set_error(problem.into());
        }
        if !self.check_key(&current) {
            if self.seconds_to_wait() > 0 {
                // Someone is guessing.
                return self.lock();
            }
            return self.window.set_error(wrong_key().into());
        }
        if task == KeyTask::Remove {
            self.config.lock = None;
        } else {
            match Lock::new(&key) {
                Ok(lock) => self.config.lock = Some(lock),
                Err(error) => return self.window.set_error(error.to_string().into()),
            }
        }
        self.refresh_list();
        self.open_settings();
        self.save();
    }

    fn set_lock_minutes(&mut self, minutes: i32) {
        self.config.lock_after_minutes = minutes.max(0) as u32;
        self.save();
    }

    fn move_row(&mut self, id: i32, target: i32, place: DropPlace) {
        let place = match place {
            DropPlace::Nowhere => return,
            DropPlace::Before => Place::Before,
            DropPlace::Into => Place::Into,
            DropPlace::After => Place::After,
        };
        self.config.move_row(id, (target != 0).then_some(target), place);
        self.refresh_list();
        self.save();
    }

    fn toggle_folder(&mut self, id: i32) {
        if let Some(group) = self.config.groups.iter_mut().find(|g| g.id == id) {
            group.closed = !group.closed;
            self.refresh_list();
            self.save();
        }
    }

    fn add_group(&mut self) {
        self.open_group_form(GroupForm { folder: true, ..Default::default() });
    }

    fn edit_group(&mut self, id: i32) {
        let Some(group) = self.config.groups.iter().find(|g| g.id == id) else { return };
        self.open_group_form(GroupForm {
            id,
            name: group.name.as_str().into(),
            folder: group.style == GroupStyle::Folder,
            color: group.color as i32,
        });
    }

    fn open_group_form(&mut self, form: GroupForm) {
        self.hide_pages();
        self.window.set_error(Default::default());
        let members = self.config.accounts.iter().map(|account| GroupMember {
            account: self.account_row(account),
            inside: account.group == Some(form.id),
        });
        self.window.set_group_members(model(members));
        self.preview_group();
        self.window.set_group_form(form);
        self.window.set_panel(Panel::Group);
    }

    fn set_inside(&mut self, index: i32, inside: bool) {
        let members = self.window.get_group_members();
        if let Some(member) = members.row_data(index as usize) {
            members.set_row_data(index as usize, GroupMember { inside, ..member });
        }
        self.preview_group();
    }

    /// Shows the folder of the open form with the accounts marked so far.
    fn preview_group(&self) {
        let members = self.window.get_group_members();
        let inside: Vec<ListRow> =
            members.iter().filter(|member| member.inside).map(|member| member.account).collect();
        self.window.set_group_minis(model(inside.iter().take(FOLDER_PREVIEW).map(|row| Mini {
            id: row.id,
            photo: self.shown_at(&row.photo, FOLDER_PHOTO),
            has_photo: row.has_photo,
        })));
        self.window.set_group_preview(model(inside.into_iter()));
    }

    fn save_group(&mut self, form: GroupForm) {
        let name = form.name.trim();
        if name.is_empty() {
            return self.window.set_error(
                tr([
                    "Escribe un nombre para el grupo.",
                    "Type a name for the group.",
                    "Escreva um nome para o grupo.",
                ])
                .into(),
            );
        }
        let style = if form.folder { GroupStyle::Folder } else { GroupStyle::Separator };
        let color = GroupColor::ALL.get(form.color as usize).copied().unwrap_or_default();
        let members: Vec<i32> = self
            .window
            .get_group_members()
            .iter()
            .filter(|member| member.inside)
            .map(|member| member.account.id)
            .collect();
        self.config.save_group(form.id, name.into(), style, color, &members);
        self.show_page();
        self.save();
    }

    fn delete_group(&mut self, id: i32) {
        self.config.remove_group(id);
        self.show_page();
        self.save();
    }

    /// The one button for updates does what comes next.
    fn update(&mut self) {
        match self.window.get_update_state() {
            UpdateState::Checking | UpdateState::Downloading => {}
            UpdateState::Available => self.download_update(),
            UpdateState::Ready => self.install_update(),
            UpdateState::Idle | UpdateState::Current | UpdateState::Failed => {
                self.check_update(true);
            }
        }
    }

    fn check_update(&mut self, asked: bool) {
        if matches!(
            self.window.get_update_state(),
            UpdateState::Checking | UpdateState::Downloading | UpdateState::Ready
        ) {
            return;
        }
        self.window.set_update_state(UpdateState::Checking);
        let data_dir = self.data_dir.clone();
        self.in_background(
            move || (update::check(&data_dir), asked),
            |app, (result, asked)| match result {
                Ok(Some(release)) => {
                    app.window.set_update_version(release.version.as_str().into());
                    app.window.set_update_announced(
                        app.config.notify_updates
                            && app.config.skipped_version.as_ref() != Some(&release.version),
                    );
                    app.release = Some(release);
                    app.window.set_update_state(UpdateState::Available);
                }
                Ok(None) => app.window.set_update_state(UpdateState::Current),
                Err(error) if asked => app.update_failed(&error),
                // Nobody asked, so a computer without internet gets no message.
                Err(_) => app.window.set_update_state(UpdateState::Idle),
            },
        );
    }

    fn download_update(&mut self) {
        let Some(release) = self.release.clone() else { return };
        self.window.set_update_state(UpdateState::Downloading);
        self.in_background(
            move || update::fetch(&release),
            |app, result| match result {
                Ok(program) => {
                    app.downloaded = Some(program);
                    app.window.set_update_state(UpdateState::Ready);
                }
                Err(error) => app.update_failed(&error),
            },
        );
    }

    fn install_update(&mut self) {
        let Some(new) = &self.downloaded else { return };
        let result = update::install(new).map_err(|error| error.to_string()).and_then(|program| {
            self.restart = Some(program);
            self.window.hide().map_err(|error| error.to_string())
        });
        if let Err(error) = result {
            self.update_failed(&format!(
                "{}: {error}",
                tr(["No se pudo instalar", "Could not install", "Não foi possível instalar"])
            ));
        }
    }

    fn update_failed(&self, error: &str) {
        self.window.set_update_error(error.into());
        self.window.set_update_state(UpdateState::Failed);
    }

    fn dismiss_update(&mut self) {
        self.config.skipped_version = self.release.as_ref().map(|r| r.version.clone());
        self.window.set_update_announced(false);
        self.save();
    }

    fn set_notify_updates(&mut self, notify: bool) {
        self.config.notify_updates = notify;
        if !notify {
            self.window.set_update_announced(false);
        }
        self.save();
    }

    /// Runs slow work on another thread, then hands its result to the app.
    fn in_background<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T) + 'static,
    ) {
        let shared = Arc::new(Mutex::new((None::<T>, None::<Waker>)));
        thread::spawn({
            let shared = shared.clone();
            move || {
                let result = work();
                let mut shared = shared.lock().expect("nothing panics while holding it");
                shared.0 = Some(result);
                if let Some(waker) = shared.1.take() {
                    waker.wake();
                }
            }
        });
        let this = self.this.clone();
        let waiting = slint::spawn_local(async move {
            let result = std::future::poll_fn(|context| {
                let mut shared = shared.lock().expect("nothing panics while holding it");
                match shared.0.take() {
                    Some(result) => Poll::Ready(result),
                    None => {
                        shared.1 = Some(context.waker().clone());
                        Poll::Pending
                    }
                }
            })
            .await;
            if let Some(app) = this.upgrade() {
                done(&mut app.borrow_mut(), result);
            }
        });
        waiting.expect("the app runs inside the event loop");
    }

    fn set_language(&mut self, language: LanguageChoice) {
        self.config.language = match language {
            LanguageChoice::System => Language::System,
            LanguageChoice::English => Language::English,
            LanguageChoice::Spanish => Language::Spanish,
            LanguageChoice::Portuguese => Language::Portuguese,
        };
        language::choose(self.config.language);
        language::apply_to_window();
        self.save();
    }

    fn set_theme(&mut self, theme: ThemeChoice) {
        self.config.theme = match theme {
            ThemeChoice::System => Theme::System,
            ThemeChoice::Light => Theme::Light,
            ThemeChoice::Dark => Theme::Dark,
        };
        self.apply_theme();
        self.save();
    }

    fn apply_theme(&mut self) {
        let dark = match self.config.theme {
            Theme::Light => false,
            Theme::Dark => true,
            Theme::System => {
                let theme = self.window.window().with_winit_window(Window::theme).flatten();
                theme == Some(WindowTheme::Dark)
            }
        };
        self.window.invoke_set_dark(dark);
        if dark == self.dark {
            return;
        }
        self.dark = dark;
        for loaded in self.pages.values() {
            if let Err(error) = loaded.page.set_dark(dark) {
                self.window.set_error(error.to_string().into());
            }
        }
    }

    fn set_logo_place(&mut self, place: CornerChoice) {
        self.config.site_logo = place.into();
        self.save();
    }

    /// Moves the notices to another corner and shows there how they look.
    fn set_notice_place(&mut self, place: CornerChoice) {
        self.config.notices = place.into();
        self.save();
        self.show_sample_notice();
    }

    fn set_private_notices(&mut self, private: bool) {
        self.config.private_notices = private;
        self.save();
        // Those on screen can show a message.
        self.notices.clear();
        self.show_sample_notice();
    }

    fn show_sample_notice(&mut self) {
        if self.config.notices == Corner::Hidden {
            return self.notices.clear();
        }
        let id = self.window.get_sample().id;
        let body = tr(["¿Nos vemos a las 8?", "See you at 8?", "Nos vemos às 8?"]);
        self.announce(id, None, "Ana", body, None);
    }

    fn open_settings(&mut self) {
        self.hide_pages();
        self.window.set_error(Default::default());
        self.window.set_suspend_minutes(self.config.suspend_after_minutes as i32);
        let accounts = &self.config.accounts;
        let sample = accounts
            .iter()
            .find(|account| Some(account.id) == self.selected())
            .or_else(|| accounts.iter().find(|account| self.site_logo(account).is_some()))
            .or(accounts.first());
        // It is shown larger than in the list.
        let sample = sample.map(|account| self.account_row_at(account, SAMPLE_ZOOM));
        self.window.set_sample(sample.unwrap_or_default());
        self.window.set_theme(match self.config.theme {
            Theme::System => ThemeChoice::System,
            Theme::Light => ThemeChoice::Light,
            Theme::Dark => ThemeChoice::Dark,
        });
        self.window.set_language(match self.config.language {
            Language::System => LanguageChoice::System,
            Language::English => LanguageChoice::English,
            Language::Spanish => LanguageChoice::Spanish,
            Language::Portuguese => LanguageChoice::Portuguese,
        });
        self.window.set_notify_updates(self.config.notify_updates);
        self.window.set_notice_place(self.config.notices.into());
        self.window.set_private_notices(self.config.private_notices);
        self.window.set_lock_minutes(self.config.lock_after_minutes as i32);
        self.window.set_panel(Panel::Settings);
    }

    fn set_suspend_minutes(&mut self, minutes: i32) {
        self.config.suspend_after_minutes = minutes.max(0) as u32;
        self.save();
    }

    fn save(&self) {
        if let Err(error) = self.config.save(&self.data_dir) {
            self.window.set_error(
                format!(
                    "{}: {error}",
                    tr([
                        "No se pudieron guardar los cambios",
                        "Could not save the changes",
                        "Não foi possível salvar as alterações"
                    ])
                )
                .into(),
            );
        }
    }

    fn refresh_list(&self) {
        self.window.set_has_lock(self.config.lock.is_some());
        // While it is locked, the window knows nothing about the accounts.
        let rows = if self.locked { Vec::new() } else { self.config.rows() };
        let rows: Vec<ListRow> = rows.into_iter().map(|row| self.list_row(row)).collect();
        update(&self.window.get_rows(), rows, |rows| self.window.set_rows(rows));
        self.window.set_has_accounts(!self.config.accounts.is_empty());
        let groups = self.config.groups.iter().filter(|g| g.style == GroupStyle::Folder);
        self.window.set_groups(model(
            groups.map(|group| GroupItem { id: group.id, name: group.name.as_str().into() }),
        ));
        self.window.set_logo_place(self.config.site_logo.into());

        self.refresh_panes();
        let selected = self.selected().filter(|_| !self.locked);
        let selected = selected.and_then(|id| self.config.get(id));
        self.window.set_selected(selected.map_or(0, |a| a.id));
        self.window.set_selected_name(selected.map_or("", |a| a.name.as_str()).into());
        self.window.set_selected_mobile(selected.is_some_and(|a| a.mode == ViewMode::Mobile));
        let sound = selected.map(|a| a.sound).unwrap_or_default();
        self.window.set_selected_volume(sound.volume.into());
        self.window.set_selected_silent(sound.is_silent());
    }

    fn list_row(&self, row: Row) -> ListRow {
        match row {
            Row::Account(account) => self.account_row(account),
            Row::Member { account, last } => {
                let group = account.group.and_then(|id| self.config.group(id));
                ListRow {
                    kind: RowKind::Member,
                    last,
                    color: group.map_or(0, |group| group.color as i32),
                    ..self.account_row(account)
                }
            }
            Row::Separator(group) => ListRow {
                kind: RowKind::Separator,
                id: group.id,
                name: group.name.as_str().into(),
                ..Default::default()
            },
            Row::Folder { group, members } => ListRow {
                kind: RowKind::Folder,
                id: group.id,
                name: group.name.as_str().into(),
                open: !group.closed,
                color: group.color as i32,
                last: group.closed || members.is_empty(),
                sounding: group.closed && members.iter().any(|account| self.is_sounding(account)),
                holds_selected: members.iter().any(|account| self.selected() == Some(account.id)),
                minis: model(members.iter().take(FOLDER_PREVIEW).map(|account| {
                    Mini {
                        id: account.id,
                        photo: self
                            .photos
                            .get(&account.id)
                            .map(|photo| self.shown_at(photo, FOLDER_PHOTO))
                            .unwrap_or_default(),
                        has_photo: self.photos.contains_key(&account.id),
                    }
                })),
                ..Default::default()
            },
        }
    }

    /// The logo of the account's site: the one Lente brings, or the one the page gave.
    fn site_logo(&self, account: &Account) -> Option<slint::Image> {
        let known = self.known_sites.iter().find(|(url, _)| is_one_site(&account.url, url));
        known
            .map(|(_, logo)| logo)
            .or_else(|| self.logos.get(&account.id).map(|logo| &logo.image))
            .cloned()
    }

    /// A picture ready to be shown with this side, in logical pixels.
    fn shown_at(&self, image: &slint::Image, side: f32) -> slint::Image {
        picture::shrink(image, (side * self.window.window().scale_factor()).round() as u32)
    }

    fn account_row(&self, account: &Account) -> ListRow {
        self.account_row_at(account, 1.0)
    }

    fn is_sounding(&self, account: &Account) -> bool {
        !account.sound.is_silent()
            && self.pages.get(&account.id).is_some_and(|loaded| loaded.page.is_playing_audio())
    }

    /// The account as the list shows it, with pictures for `zoom` times its size there.
    fn account_row_at(&self, account: &Account, zoom: f32) -> ListRow {
        let logo = match account.logo {
            LogoSource::Site => self.site_logo(account),
            LogoSource::Own => self.own_logos.get(&account.id).cloned(),
            LogoSource::None => None,
        };
        let photo = self.photos.get(&account.id);
        ListRow {
            kind: RowKind::Account,
            id: account.id,
            name: account.name.as_str().into(),
            initials: initials(&account.name).into(),
            loaded: self.pages.contains_key(&account.id),
            on_screen: self.split.contains(account.id),
            sounding: self.is_sounding(account),
            silent: account.sound.is_silent(),
            photo: photo.map(|p| self.shown_at(p, LIST_PHOTO * zoom)).unwrap_or_default(),
            has_photo: photo.is_some(),
            has_logo: logo.is_some(),
            logo: logo.map(|l| self.shown_at(&l, LIST_LOGO * zoom)).unwrap_or_default(),
            ..Default::default()
        }
    }

    /// The window moved, changed size or the theme of Windows changed.
    fn window_changed(&mut self) {
        self.apply_theme();
        self.place_pages();
    }

    /// Fits the page on screen to the window.
    /// Puts the pages and what surrounds them where they go now.
    fn place_pages(&self) {
        self.refresh_panes();
        for (id, rect) in self.split.pages.iter().zip(self.split.rects()) {
            let (Some(account), Some(loaded)) = (self.config.get(*id), self.pages.get(id)) else {
                continue;
            };
            if let Err(error) = loaded.page.place(self.placement(rect, account)) {
                self.window.set_error(error.to_string().into());
            }
            loaded.page.window_moved();
        }
    }

    /// Updates the bars and the lines of the pages, or their cards during a drag.
    fn refresh_panes(&self) {
        if self.locked {
            self.window.set_panes(Default::default());
            return self.window.set_dividers(Default::default());
        }
        let split = self.drag.as_ref().map_or(&self.split, |drag| &drag.preview);
        // During a drag the cards keep their order, so each one slides to its new place.
        let mut order = self.split.pages.clone();
        order.extend(split.pages.iter().filter(|id| !self.split.contains(**id)));
        order.retain(|id| split.contains(*id));
        let rects = split.rects();
        let panes = order.into_iter().filter_map(|id| {
            let place = split.pages.iter().position(|page| *page == id)?;
            let [x, y, width, height] = self.pane_area(rects[place]);
            let waits = self.drag.is_none() && !self.pages.contains_key(&id);
            let zoom = if waits { LARGE_PHOTO / LIST_PHOTO } else { 1.0 };
            Some(PaneView {
                item: self.config.get(id).map(|a| self.account_row_at(a, zoom)).unwrap_or_default(),
                x,
                y,
                width,
                height,
                active: place == split.active,
                dragged: self.drag.as_ref().is_some_and(|drag| drag.id == id),
            })
        });
        update(&self.window.get_panes(), panes.collect(), |rows| self.window.set_panes(rows));

        let dividers = split.lines().into_iter().map(|line| {
            let [x, y, width, height] = self.pane_area(line.rect);
            // Both sides of a line are inner sides, so its area comes out inside out.
            if line.vertical {
                DividerView { vertical: true, x: x - PAGE_GAP, y, width: PAGE_GAP, height }
            } else {
                DividerView { vertical: false, x, y: y - PAGE_GAP, width, height: PAGE_GAP }
            }
        });
        update(&self.window.get_dividers(), dividers.collect(), |rows| {
            self.window.set_dividers(rows);
        });
        self.window.set_division(match split.division {
            Division::One => PageDivision::One,
            Division::Columns => PageDivision::Columns,
            Division::Rows => PageDivision::Rows,
            Division::TwoTop => PageDivision::TwoTop,
            Division::TwoBottom => PageDivision::TwoBottom,
            Division::TwoLeft => PageDivision::TwoLeft,
            Division::TwoRight => PageDivision::TwoRight,
            Division::Grid => PageDivision::Grid,
        });
        self.window.set_can_add_page(
            !split.pages.is_empty() && split.pages.len() < MAX_PAGES && !split.contains(EMPTY),
        );
    }

    /// Left, top, width and height of a place inside the content area, in logical pixels.
    fn pane_area(&self, rect: Rect) -> [f32; 4] {
        let (width, height) = (self.window.get_content_width(), self.window.get_content_height());
        // Pages leave a gap between them, but not at the edges of the window.
        let start = |v: f32| if v > 0.0 { PAGE_GAP / 2.0 } else { 0.0 };
        let end = |v: f32| if v < 1.0 { PAGE_GAP / 2.0 } else { 0.0 };
        let (x, y) = (rect.left * width + start(rect.left), rect.top * height + start(rect.top));
        let right = rect.right * width - end(rect.right);
        let bottom = rect.bottom * height - end(rect.bottom);
        [x, y, right - x, bottom - y]
    }

    fn placement(&self, rect: Rect, account: &Account) -> Placement {
        let max_width = match account.mode {
            ViewMode::Desktop => f32::INFINITY,
            ViewMode::Mobile if browser::works_on_phones(account.url.as_str()) => MOBILE_WIDTH,
            ViewMode::Mobile => NARROW_WIDTH,
        };
        let window = &self.window;
        let scale = window.window().scale_factor();
        let [x, y, width, height] = self.pane_area(rect);
        let (x, y) = (window.get_content_x() + x, window.get_content_y() + y);
        let radius = window.get_content_radius();
        let several = self.split.pages.len() > 1;
        let (area, radius) = if several {
            let (width, height) = (width - 2.0 * PAGE_FRAME, height - PAGE_BAR - PAGE_FRAME);
            let area = page_area(x + PAGE_FRAME, y + PAGE_BAR, width, height, scale, max_width);
            (area, radius - PAGE_FRAME)
        } else {
            (page_area(x, y, width, height, scale, max_width), radius)
        };
        Placement { area, radius: (radius * scale).round() as i32, square_top: several }
    }
}

/// Changes the rows on screen instead of replacing them, so a change does not interrupt a drag.
fn update<T: Clone + 'static>(shown: &ModelRc<T>, rows: Vec<T>, replace: impl FnOnce(ModelRc<T>)) {
    let Some(shown) = shown.as_any().downcast_ref::<VecModel<T>>() else {
        return replace(model(rows.into_iter()));
    };
    while shown.row_count() > rows.len() {
        shown.remove(shown.row_count() - 1);
    }
    for (index, row) in rows.into_iter().enumerate() {
        if index < shown.row_count() {
            shown.set_row_data(index, row);
        } else {
            shown.push(row);
        }
    }
}

fn model<T: Clone + 'static>(items: impl Iterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items.collect::<Vec<T>>()))
}

/// Whether both addresses belong to one site: "instagram.com" and "www.instagram.com" do.
fn is_same_site(a: &Url, b: &Url) -> bool {
    let host = |url: &Url| url.host_str().map(|host| host.trim_start_matches("www.").to_owned());
    let (Some(a), Some(b)) = (host(a), host(b)) else { return false };
    a == b || a.ends_with(&format!(".{b}")) || b.ends_with(&format!(".{a}"))
}

/// Whether both are the same site, for phones or not. Other subdomains, such as "studio.youtube.com",
/// are another one.
fn is_one_site(url: &Url, known: &Url) -> bool {
    let host = |url: &Url| {
        let host = url.host_str().unwrap_or_default().to_owned();
        ["www.", "web.", "m."]
            .iter()
            .find_map(|p| host.strip_prefix(p))
            .map_or(host.clone(), Into::into)
    };
    host(url) == host(known)
}

impl From<CornerChoice> for Corner {
    fn from(choice: CornerChoice) -> Self {
        match choice {
            CornerChoice::TopLeft => Self::TopLeft,
            CornerChoice::TopRight => Self::TopRight,
            CornerChoice::BottomLeft => Self::BottomLeft,
            CornerChoice::BottomRight => Self::BottomRight,
            CornerChoice::Hidden => Self::Hidden,
        }
    }
}

impl From<Corner> for CornerChoice {
    fn from(corner: Corner) -> Self {
        match corner {
            Corner::TopLeft => Self::TopLeft,
            Corner::TopRight => Self::TopRight,
            Corner::BottomLeft => Self::BottomLeft,
            Corner::BottomRight => Self::BottomRight,
            Corner::Hidden => Self::Hidden,
        }
    }
}

fn wrong_key() -> &'static str {
    tr(["Esa no es la clave.", "That is not the key.", "Essa não é a chave."])
}

/// What a notice tells when the message is not known, or is private.
fn something_new() -> &'static str {
    tr(["Tienes novedades", "You have something new", "Você tem novidades"])
}

/// How many messages wait according to a title such as "(3) Instagram".
fn unread(title: &str) -> u32 {
    let count = title.trim_start().strip_prefix('(').and_then(|rest| rest.split_once(')'));
    count.and_then(|(count, _)| count.trim_end_matches('+').parse().ok()).unwrap_or(0)
}

fn view_mode(mobile: bool) -> ViewMode {
    if mobile { ViewMode::Mobile } else { ViewMode::Desktop }
}

/// Up to two letters that identify an account: "Instagram tienda" is "IT".
fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

fn is_idle(hidden_since: Option<Instant>, now: Instant, minutes: u32) -> bool {
    let limit = Duration::from_secs(u64::from(minutes) * 60);
    minutes > 0 && hidden_since.is_some_and(|since| now.duration_since(since) >= limit)
}

/// Converts the free space of the window to physical pixels. Narrower pages are a centered column.
fn page_area(x: f32, y: f32, width: f32, height: f32, scale: f32, max_width: f32) -> Area {
    let page_width = width.min(max_width);
    physical_area(x + (width - page_width) / 2.0, y, page_width, height, scale)
}

fn physical_area(x: f32, y: f32, width: f32, height: f32, scale: f32) -> Area {
    let physical = |length: f32| (length * scale).round().max(0.0);
    Area {
        x: physical(x) as i32,
        y: physical(y) as i32,
        width: physical(width) as u32,
        height: physical(height) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_the_sites_it_has_logos_for() {
        let is_known = |a, b| is_one_site(&Url::parse(a).unwrap(), &Url::parse(b).unwrap());
        assert!(is_known("https://instagram.com/tienda", "https://www.instagram.com/"));
        assert!(is_known("https://m.facebook.com/", "https://www.facebook.com/"));
        assert!(!is_known("https://studio.youtube.com/", "https://www.youtube.com/"));
        assert!(!is_known("https://netflix.com/", "https://x.com/"));
    }

    #[test]
    fn suspends_only_hidden_pages_after_the_limit() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        assert!(!is_idle(Some(start), after(299), 5));
        assert!(is_idle(Some(start), after(300), 5));
        assert!(!is_idle(None, after(9000), 5), "a visible page is never idle");
        assert!(!is_idle(Some(start), after(9000), 0), "zero disables suspension");
    }

    #[test]
    fn titles_say_how_many_messages_wait() {
        assert_eq!(unread("(3) Instagram"), 3);
        assert_eq!(unread("(20+) Facebook"), 20);
        assert_eq!(unread("Una canción (2019)"), 0);
        assert_eq!(unread("(en vivo) Radio"), 0);
        assert_eq!(unread(""), 0);
    }

    #[test]
    fn initials_come_from_the_first_two_words() {
        assert_eq!(initials("Instagram tienda nueva"), "IT");
        assert_eq!(initials("  ñandú "), "Ñ");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn a_site_includes_its_subdomains_only() {
        let same =
            |a: &str, b: &str| is_same_site(&Url::parse(a).unwrap(), &Url::parse(b).unwrap());
        assert!(same("https://instagram.com/", "https://www.instagram.com/direct/"));
        assert!(same("https://telegram.org/", "https://web.telegram.org/k/"));
        assert!(!same("https://x.com/", "https://netflix.com/"));
        assert!(!same("https://mail.google.com/", "https://accounts.google.com/"));
    }

    #[test]
    fn desktop_page_fills_the_space() {
        let area = page_area(200.0, 48.0, 1000.0, 700.0, 1.5, f32::INFINITY);
        assert_eq!(area, Area { x: 300, y: 72, width: 1500, height: 1050 });
    }

    #[test]
    fn mobile_page_is_centered_and_never_wider_than_the_space() {
        let area = page_area(200.0, 0.0, 1012.0, 700.0, 1.0, MOBILE_WIDTH);
        assert_eq!(area, Area { x: 500, y: 0, width: 412, height: 700 });
        let narrow = page_area(200.0, 0.0, 300.0, 700.0, 1.0, MOBILE_WIDTH);
        assert_eq!((narrow.x, narrow.width), (200, 300));
    }
}
