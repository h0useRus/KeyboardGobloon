//! The language mark: when the layout changes while a window stays in front, the new language shows
//! for a moment under the text cursor, as the tray icon shows it. Lives on the tray's thread; the
//! text cursor is looked for on a short thread of its own, as the program may answer slowly.

use std::cell::RefCell;
use std::sync::{Mutex, PoisonError};

use kbg_core::LayoutId;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowRect, PostMessageW,
};

use super::tile::{Picture, Tile};
use super::{caret, flags, front, hook, icon, programs};

const HOLD_MS: u32 = 900;
/// Pixels at 96 DPI: the mark, and its distance from the text cursor.
const SIZE: f32 = 26.0;
const GAP: f32 = 4.0;

/// What to show.
#[derive(Clone)]
pub struct Language {
    pub letters: String,
    pub country: Option<String>,
    pub key: bool,
    pub accent: Option<[u8; 3]>,
}

#[derive(Default)]
struct Mark {
    /// The window in front and its layout, as last seen.
    window: usize,
    layout: Option<LayoutId>,
    /// Waits for the place of the text cursor.
    waiting: Option<Language>,
    /// Counts the questions: an answer to an older one is dropped.
    asked: usize,
    tile: Tile,
}

impl Mark {
    /// `window` in front types in `layout`: whether that is a switch in the same window. Another
    /// window with another layout is none, nor is a program that is `given` its layout back.
    fn switched(&mut self, window: usize, layout: LayoutId, given: bool) -> bool {
        let same = self.window == window;
        self.window = window;
        self.layout.replace(layout).is_some_and(|l| l != layout) && same && !given
    }
}

thread_local! {
    /// None = off.
    static MARK: RefCell<Option<Mark>> = const { RefCell::new(None) };
}

/// The answer of the last search and its number.
static FOUND: Mutex<(usize, Option<RECT>)> = Mutex::new((0, None));

/// Turns the mark on or off. On the tray's thread.
pub fn configure(on: bool) {
    MARK.with_borrow_mut(|m| {
        if on != m.is_some() {
            *m = on.then(Mark::default);
        }
    });
}

/// The window in front types in `layout` now. After a switch the text cursor is looked for, and
/// `message` is posted to `tray` with the number for [`show`].
pub(super) fn layout_seen(
    layout: LayoutId,
    tray: HWND,
    message: u32,
    language: impl FnOnce() -> Language,
) {
    MARK.with_borrow_mut(|mark| {
        let Some(mark) = mark else { return };
        // SAFETY: no arguments, returns a handle value only.
        let window = unsafe { GetForegroundWindow() }.0 as usize;
        // Some console windows do not tell their layout.
        if window == 0 || layout.0 == 0 || !mark.switched(window, layout, programs::settling()) {
            return;
        }
        // Nothing over games and videos.
        if !hook::enabled() || front::front_app().full_screen {
            return;
        }
        mark.waiting = Some(language());
        mark.asked += 1;
        let (number, tray) = (mark.asked, tray.0 as usize);
        let search = move || {
            let place = caret::find().or_else(pointer);
            *FOUND.lock().unwrap_or_else(PoisonError::into_inner) = (number, place);
            // SAFETY: posting to the tray's window; a closed one only fails the post.
            let _ =
                unsafe { PostMessageW(Some(HWND(tray as _)), message, WPARAM(number), LPARAM(0)) };
        };
        let spawned = std::thread::Builder::new()
            .name("kbg-caret".into())
            .spawn(search);
        if let Err(e) = spawned {
            log::warn!("text cursor search not started: {e}");
        }
    });
}

/// The search `number` ended: shows the mark where it found the text cursor.
pub(super) fn show(number: usize) {
    let (found, place) = *FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    MARK.with_borrow_mut(|mark| {
        let Some(mark) = mark
            .as_mut()
            .filter(|m| m.asked == number && found == number)
        else {
            return;
        };
        // SAFETY: as above.
        let window = unsafe { GetForegroundWindow() }.0 as usize;
        if let (Some(language), Some(place)) = (mark.waiting.take(), place)
            && window == mark.window
        {
            draw(&mut mark.tile, &language, place);
        }
    });
}

/// Shows a mark at `place`, for checking the drawing (example `language_mark`).
#[doc(hidden)]
pub fn sample(letters: &str, country: Option<&str>, key: bool, place: crate::ScreenRect) {
    let language = Language {
        letters: letters.into(),
        country: country.map(Into::into),
        key,
        accent: None,
    };
    let place = RECT {
        left: place.x,
        top: place.y,
        right: place.x + place.w,
        bottom: place.y + place.h,
    };
    MARK.with_borrow_mut(|mark| {
        if let Some(mark) = mark {
            draw(&mut mark.tile, &language, place);
        }
    });
}

/// Where the text cursor of the window in front is (example `language_mark`).
#[doc(hidden)]
pub fn text_cursor() -> Option<crate::ScreenRect> {
    caret::find().map(|r| crate::ScreenRect {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    })
}

/// The mouse pointer when it is over the window in front, for programs that do not tell where
/// their text cursor is.
fn pointer() -> Option<RECT> {
    let (mut at, mut window) = (POINT::default(), RECT::default());
    // SAFETY: each writes one struct.
    unsafe {
        GetCursorPos(&mut at).ok()?;
        GetWindowRect(GetForegroundWindow(), &mut window).ok()?;
    }
    let inside =
        (window.left..window.right).contains(&at.x) && (window.top..window.bottom).contains(&at.y);
    // The arrow's own height.
    inside.then_some(RECT {
        left: at.x,
        top: at.y,
        right: at.x,
        bottom: at.y + 20,
    })
}

/// Below the text cursor at `caret`, or above it at the bottom of the screen's `work` area.
fn position(caret: RECT, work: RECT, size: i32, gap: i32) -> (i32, i32) {
    let below = caret.bottom + gap;
    let y = if below + size <= work.bottom {
        below
    } else {
        caret.top - gap - size
    };
    (
        caret.left.min(work.right - size).max(work.left),
        y.max(work.top),
    )
}

fn draw(tile: &mut Tile, language: &Language, caret: RECT) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut dpi_y) = (96u32, 96u32);
    // SAFETY: plain queries that write the structs above.
    unsafe {
        let at = POINT {
            x: caret.left,
            y: caret.top,
        };
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
    }
    let scale = dpi as f32 / 96.0;
    let size = (SIZE * scale).round() as i32;
    let flag = language
        .country
        .as_deref()
        .filter(|c| flags::find(c).is_some());
    let look = icon::Look {
        letters: &language.letters,
        country: flag,
        // Letters alone could not be read on every page: always on the key.
        key: language.key || flag.is_none(),
        accent: language.accent,
        enabled: true,
        light: false,
    };
    let Some(bgra) = icon::pixels(&look, size) else {
        return;
    };
    let (x, y) = position(caret, info.rcWork, size, (GAP * scale).round() as i32);
    let picture = Picture {
        width: size,
        height: size,
        bgra,
    };
    tile.show(&picture, x, y, HOLD_MS);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_switch_in_the_same_window_counts() {
        let (en, ru) = (LayoutId(0x0409_0409), LayoutId(0x0419_0419));
        let mut m = Mark::default();
        assert!(!m.switched(1, en, false), "the first look");
        assert!(!m.switched(1, en, false));
        assert!(m.switched(1, ru, false));
        assert!(!m.switched(2, en, true), "another window");
        assert!(!m.switched(2, ru, true), "its layout came late");
        assert!(m.switched(2, en, false));
    }

    #[test]
    fn stays_on_the_screen() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let work = rect(0, 0, 1000, 800);
        assert_eq!(position(rect(100, 100, 101, 120), work, 26, 4), (100, 124));
        assert_eq!(position(rect(995, 780, 996, 798), work, 26, 4), (974, 750));
        let left = rect(-1000, 0, 0, 800);
        assert_eq!(position(rect(-5, 10, -4, 30), left, 26, 4), (-26, 34));
    }
}
