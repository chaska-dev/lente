//! The menus of the rows of the list and of the links. The web pages cover whatever the main window draws, so it is a
//! small window of its own.

use std::{cell::Cell, ptr};

use slint::{
    BackendSelector, ComponentHandle, PhysicalPosition, PlatformError,
    winit_030::{
        EventResult, WinitWindowAccessor,
        winit::{
            event::WindowEvent,
            platform::windows::{CornerPreference, WindowAttributesExtWindows},
        },
    },
};
use windows::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
    UI::WindowsAndMessaging::GetCursorPos,
};

use crate::{
    browser,
    ui::{MainWindow, MenuAction, MenuWindow},
};

thread_local! {
    /// The main window, as Windows knows it, while a menu is being created.
    static OWNER: Cell<isize> = const { Cell::new(0) };
}

/// Prepares the windows of the menus. Goes before the first window.
pub fn set_up() -> Result<(), PlatformError> {
    BackendSelector::new()
        .with_winit_window_attributes_hook(|attributes| match OWNER.get() {
            0 => attributes,
            // An owned window stays above its owner and out of the taskbar.
            owner => attributes
                .with_owner_window(owner)
                .with_undecorated_shadow(true)
                .with_corner_preference(CornerPreference::Round),
        })
        .select()
}

/// Closes when it is dropped.
pub struct Menu(MenuWindow);

impl Drop for Menu {
    fn drop(&mut self) {
        // It fails only if the window is already gone.
        let _ = self.0.hide();
    }
}

impl Menu {
    /// Opens it at a point of the main window, in logical pixels, or where the pointer is. `fill`
    /// says what it is about. `done` gets what was chosen and the account of that line, or nothing
    /// when the menu has to close.
    pub fn open(
        window: &MainWindow,
        fill: impl FnOnce(&MenuWindow),
        dark: bool,
        at: Option<(f32, f32)>,
        done: impl Fn(Option<(MenuAction, i32)>) + Clone + 'static,
    ) -> Result<Self, PlatformError> {
        let main = window.window();
        let owner = main.with_winit_window(browser::handle).flatten();
        OWNER.set(owner.map_or(0, |handle| handle.0 as isize));
        let menu = MenuWindow::new();
        let menu = Self(menu?);
        let corner = main.with_winit_window(|window| window.inner_position().ok()).flatten();
        let corner = corner.unwrap_or_default();
        let scale = main.scale_factor();
        fill(&menu.0);
        menu.0.invoke_set_dark(dark);
        let pixels = |length: f32| (length * scale).round() as i32;
        let point = at.map(|(x, y)| (corner.x + pixels(x), corner.y + pixels(y)));
        let point = point.or_else(pointer).unwrap_or((corner.x, corner.y));
        let size = (pixels(menu.0.get_full_width()), pixels(menu.0.get_full_height()));
        let (x, y) = place(point, size, work_area(point));
        menu.0.window().set_position(PhysicalPosition::new(x, y));

        let chosen = done.clone();
        menu.0.on_chosen(move |action, id| chosen(Some((action, id))));
        let dismissed = done.clone();
        menu.0.on_dismissed(move || dismissed(None));
        menu.0.window().on_winit_window_event(move |_, event| {
            if let WindowEvent::Focused(false) = event {
                done(None);
            }
            EventResult::Propagate
        });
        let shown = menu.0.show();
        OWNER.set(0);
        shown.map(|()| menu)
    }
}

/// Where the pointer is on the screen.
fn pointer() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok()? };
    Some((point.x, point.y))
}

/// The corner of a menu that opens at a point: towards the bottom right, unless it does not fit.
fn place(point: (i32, i32), size: (i32, i32), area: RECT) -> (i32, i32) {
    let along = |point: i32, size: i32, start: i32, end: i32| {
        let start_at = if point + size > end { point - size } else { point };
        start_at.min(end - size).max(start)
    };
    (along(point.0, size.0, area.left, area.right), along(point.1, size.1, area.top, area.bottom))
}

/// The monitor of a point, without the taskbar.
fn work_area((x, y): (i32, i32)) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let found = unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, ptr::from_mut(&mut info)).as_bool()
    };
    if found {
        info.rcWork
    } else {
        RECT { left: i32::MIN / 2, top: i32::MIN / 2, right: i32::MAX / 2, bottom: i32::MAX / 2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_where_it_fits() {
        let area = RECT { left: 0, top: 0, right: 1000, bottom: 800 };
        assert_eq!(place((100, 100), (200, 150), area), (100, 100));
        assert_eq!(place((100, 790), (200, 150), area), (100, 640), "it opens upwards");
        assert_eq!(place((950, 100), (200, 150), area), (750, 100), "it opens to the left");
        assert_eq!(place((100, 100), (200, 750), area), (100, 0), "it never leaves the top");
        // A monitor to the left of the main one.
        let left = RECT { left: -1000, top: 0, right: 0, bottom: 800 };
        assert_eq!(place((-1005, 10), (200, 150), left), (-1000, 10));
    }
}
