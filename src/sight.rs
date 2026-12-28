//! Tells whether the user can see any part of a window, so its pages can rest when not.

use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{
                DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWINDOWATTRIBUTE,
                DwmGetWindowAttribute,
            },
            Gdi::{
                CombineRgn, CreateRectRgnIndirect, DeleteObject, EnumDisplayMonitors, GetWindowRgn,
                HDC, HMONITOR, HRGN, NULLREGION, RGN_DIFF, RGN_ERROR, RGN_OR,
            },
        },
        UI::WindowsAndMessaging::{
            GW_HWNDPREV, GWL_EXSTYLE, GetForegroundWindow, GetLayeredWindowAttributes, GetWindow,
            GetWindowLongW, IsIconic, IsWindowVisible, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA,
            WINDOW_EX_STYLE, WS_EX_LAYERED, WS_EX_TRANSPARENT,
        },
    },
    core::BOOL,
};

/// Whether some part of the window is on a screen with nothing opaque in front. When in doubt,
/// it says yes: pages working in vain are better than pages missing.
pub fn is_in_sight(window: HWND) -> bool {
    if !is_shown(window) {
        return false;
    }
    if unsafe { GetForegroundWindow() } == window {
        return true;
    }
    let Some(area) = bounds(window) else { return true };
    let mut covers = Vec::new();
    let mut above = window;
    // Fails when there is no other window above.
    while let Ok(next) = unsafe { GetWindow(above, GW_HWNDPREV) } {
        above = next;
        if is_shown(above) && is_opaque(above) {
            covers.extend(bounds(above));
        }
    }
    is_uncovered(area, &screens(), &covers)
}

/// Whether some of `area` is on one of the `screens` and outside all the `covers`.
fn is_uncovered(area: RECT, screens: &[RECT], covers: &[RECT]) -> bool {
    let left = Region::new(RECT::default());
    for screen in screens {
        let part = RECT {
            left: area.left.max(screen.left),
            top: area.top.max(screen.top),
            right: area.right.min(screen.right),
            bottom: area.bottom.min(screen.bottom),
        };
        if part.left < part.right && part.top < part.bottom {
            let part = Region::new(part);
            unsafe { CombineRgn(Some(left.0), Some(left.0), Some(part.0), RGN_OR) };
        }
    }
    for cover in covers {
        let cover = Region::new(*cover);
        unsafe { CombineRgn(Some(left.0), Some(left.0), Some(cover.0), RGN_DIFF) };
    }
    unsafe { CombineRgn(Some(left.0), Some(left.0), Some(left.0), RGN_OR) != NULLREGION }
}

struct Region(HRGN);

impl Region {
    fn new(area: RECT) -> Self {
        Self(unsafe { CreateRectRgnIndirect(&area) })
    }
}

impl Drop for Region {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

/// Neither minimized nor on another virtual desktop.
fn is_shown(window: HWND) -> bool {
    let visible = unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() };
    visible && attribute::<u32>(window, DWMWA_CLOAKED).unwrap_or(0) == 0
}

/// Whether nothing can be seen through the window.
fn is_opaque(window: HWND) -> bool {
    let style = WINDOW_EX_STYLE(unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32);
    if style.contains(WS_EX_TRANSPARENT) || has_shape(window) {
        return false;
    }
    if !style.contains(WS_EX_LAYERED) {
        return true;
    }
    let (mut color, mut alpha) = (COLORREF::default(), 0);
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS::default();
    // Fails for the windows that draw their own transparency.
    let known = unsafe {
        GetLayeredWindowAttributes(window, Some(&mut color), Some(&mut alpha), Some(&mut flags))
    };
    known.is_ok() && flags == LWA_ALPHA && alpha == u8::MAX
}

/// Whether the window is not a plain rectangle.
fn has_shape(window: HWND) -> bool {
    let shape = Region::new(RECT::default());
    unsafe { GetWindowRgn(window, shape.0) != RGN_ERROR }
}

/// The visible frame, without the invisible border used to resize.
fn bounds(window: HWND) -> Option<RECT> {
    attribute(window, DWMWA_EXTENDED_FRAME_BOUNDS)
}

fn attribute<T: Default>(window: HWND, name: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    let place = (&raw mut value).cast::<c_void>();
    unsafe { DwmGetWindowAttribute(window, name, place, size_of::<T>() as u32) }.ok()?;
    Some(value)
}

fn screens() -> Vec<RECT> {
    unsafe extern "system" fn add(_: HMONITOR, _: HDC, area: *mut RECT, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<RECT>)).push(*area) };
        true.into()
    }
    let mut screens = Vec::new();
    let list = LPARAM(&raw mut screens as isize);
    // On failure there are no screens, and then nothing is in sight.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), list) };
    screens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn finds_what_is_left_uncovered() {
        let screens = [rect(0, 0, 1000, 800), rect(1000, 0, 2000, 800)];
        let window = rect(100, 100, 500, 500);
        let seen = |covers: &[RECT]| is_uncovered(window, &screens, covers);

        assert!(seen(&[]));
        assert!(!seen(&[rect(0, 0, 1000, 800)]), "a maximized window");
        assert!(!seen(&[window]), "one of the same size");
        assert!(seen(&[rect(0, 0, 499, 800)]), "a strip at the right");
        assert!(!seen(&[rect(0, 0, 300, 800), rect(300, 0, 600, 800)]), "two side by side");
        assert!(seen(&[rect(0, 0, 300, 800), rect(310, 0, 600, 800)]), "a gap between two");
        assert!(seen(&[rect(1000, 0, 2000, 800)]), "one on the other screen");
    }

    #[test]
    fn ignores_what_is_outside_the_screens() {
        let screens = [rect(0, 0, 1000, 800), rect(1000, 0, 2000, 800)];
        let beyond = rect(1900, 0, 2300, 400);
        assert!(!is_uncovered(beyond, &screens, &[rect(1000, 0, 2000, 800)]));
        assert!(!is_uncovered(rect(3000, 0, 3400, 400), &screens, &[]));
        let across = rect(800, 100, 1200, 500);
        assert!(is_uncovered(across, &screens, &[rect(0, 0, 1000, 800)]), "half on each screen");
    }
}
