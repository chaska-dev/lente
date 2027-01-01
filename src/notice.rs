//! The notices that show the messages of the accounts in a corner of the screen.

use std::time::Duration;

use slint::{
    ComponentHandle, PhysicalPosition, PlatformError, Timer, winit_030::WinitWindowAccessor,
};
use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetForegroundWindow};

use crate::{
    browser::{self, Message},
    config::Corner,
    menu::{self, Kind},
    ui::{MainWindow, NoticeWindow},
};

/// More would cover too much of the screen.
pub const MAX_NOTICES: usize = 3;
/// Between notices, and to the edge of the screen. In logical pixels.
const GAP: f32 = 12.0;

/// Closes when it is dropped.
pub struct Notice {
    /// The account it is about.
    pub id: i32,
    window: NoticeWindow,
    message: Option<Message>,
}

impl Drop for Notice {
    fn drop(&mut self) {
        // It fails only if the window is already gone.
        let _ = self.window.hide();
        if let Some(message) = &self.message {
            message.closed();
        }
    }
}

impl Notice {
    /// Creates it, still out of sight. `done` gets whether it was clicked, when it has to close.
    pub fn new(id: i32, done: impl Fn(bool) + Clone + 'static) -> Result<Self, PlatformError> {
        let window = NoticeWindow::new()?;
        // The window cannot be destroyed while it is telling this.
        let tell = move |clicked| {
            let done = done.clone();
            move || {
                let done = done.clone();
                Timer::single_shot(Duration::ZERO, move || done(clicked));
            }
        };
        window.on_clicked(tell(true));
        window.on_closed(tell(false));
        Ok(Self { id, window, message: None })
    }

    /// Says what it shows, which can replace an earlier message. Its time starts again.
    pub fn fill(&mut self, message: Option<Message>, fill: impl FnOnce(&NoticeWindow)) {
        if let Some(message) = &message {
            message.shown();
        }
        if let Some(old) = std::mem::replace(&mut self.message, message) {
            old.closed();
        }
        fill(&self.window);
        self.window.invoke_renew();
    }

    /// Tells the page, which then usually opens the conversation.
    pub fn click(&self) {
        if let Some(message) = &self.message {
            message.clicked();
        }
    }
}

/// Puts the notices in a corner of the screen where Lente is, the latest next to the corner, and
/// shows the new ones.
pub fn arrange(notices: &[Notice], main: &MainWindow, corner: Corner) -> Result<(), PlatformError> {
    let scale = main.window().scale_factor();
    let pixels = |length: f32| (length * scale).round() as i32;
    let size = main.get_notice_size();
    let size = (pixels(size.width), pixels(size.height));
    let owner = main.window().with_winit_window(browser::handle).flatten();
    let area = menu::work_area_of(owner.unwrap_or_default());
    for (index, notice) in notices.iter().rev().enumerate() {
        let (x, y) = place(corner, index as i32, size, pixels(GAP), area);
        notice.window.window().set_position(PhysicalPosition::new(x, y));
        menu::creating(Kind::Notice, || notice.window.show())?;
    }
    Ok(())
}

/// Whether the user is using the window.
pub fn is_in_front(main: &MainWindow) -> bool {
    let window = main.window().with_winit_window(browser::handle).flatten();
    window.is_some_and(|window| window == unsafe { GetForegroundWindow() })
}

fn place(corner: Corner, index: i32, size: (i32, i32), gap: i32, area: RECT) -> (i32, i32) {
    let is_left = matches!(corner, Corner::TopLeft | Corner::BottomLeft);
    let is_top = matches!(corner, Corner::TopLeft | Corner::TopRight);
    let away = gap + index * (size.1 + gap);
    (
        if is_left { area.left + gap } else { area.right - gap - size.0 },
        if is_top { area.top + away } else { area.bottom - away - size.1 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_pile_up_from_their_corner() {
        let area = RECT { left: 0, top: 0, right: 1000, bottom: 800 };
        let at = |corner, index| place(corner, index, (300, 90), 10, area);
        assert_eq!(at(Corner::BottomRight, 0), (690, 700));
        assert_eq!(at(Corner::BottomRight, 1), (690, 600));
        assert_eq!(at(Corner::TopLeft, 0), (10, 10));
        assert_eq!(at(Corner::TopRight, 2), (690, 210));
        assert_eq!(at(Corner::BottomLeft, 0), (10, 700));
    }
}
