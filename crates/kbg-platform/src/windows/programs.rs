//! The layout last used in each program, given back when it comes to the front again. Lives on the
//! tray's thread, which hears of every window that comes to the front; kept in memory only.

use std::cell::RefCell;
use std::collections::HashMap;

use kbg_core::{LayoutId, Layouts};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::{front, hook, layouts};

#[derive(Default)]
struct Programs {
    /// The window in front that was looked at last.
    window: usize,
    /// Its program in small letters; none for the desktop and what cannot be named.
    front: Option<String>,
    known: HashMap<String, LayoutId>,
    /// Asked of the window in front, not seen in it yet.
    asked: Option<LayoutId>,
    /// The layout of the window in front is still being given back.
    settling: bool,
}

impl Programs {
    /// `program` came to the front in `window`: the layout to give it.
    fn came(&mut self, window: usize, program: Option<String>) -> Option<LayoutId> {
        self.window = window;
        let program = program.map(|p| p.to_lowercase());
        self.asked = None;
        self.settling = false;
        if program == self.front {
            // Another window of the same program.
            return None;
        }
        self.asked = program.as_ref().and_then(|p| self.known.get(p)).copied();
        self.settling = self.asked.is_some();
        self.front = program;
        self.asked
    }

    /// The window in front types in `layout` now. When it did not take the layout it was asked
    /// to, the answer is that layout, to ask once more.
    fn types(&mut self, layout: LayoutId) -> Option<LayoutId> {
        if let Some(asked) = self.asked.take()
            && asked != layout
        {
            return Some(asked);
        }
        self.settling = false;
        if let Some(program) = &self.front {
            self.known.insert(program.clone(), layout);
        }
        None
    }
}

thread_local! {
    /// None = off.
    static PROGRAMS: RefCell<Option<Programs>> = const { RefCell::new(None) };
}

/// Remembers the layout of each program, or stops and forgets them. On the tray's thread.
pub fn configure(on: bool) {
    PROGRAMS.with_borrow_mut(|p| {
        if on != p.is_some() {
            *p = on.then(Programs::default);
        }
    });
}

/// The program in front is being given its layout back: a new layout there is not a switch by the
/// user or a fix.
pub(super) fn settling() -> bool {
    PROGRAMS.with_borrow(|p| p.as_ref().is_some_and(|p| p.settling))
}

/// A layout that was removed from Windows since is not asked for.
fn switch(layout: LayoutId) -> bool {
    let there = layouts::SystemLayouts.installed().contains(&layout);
    if there {
        layouts::switch(layout);
    }
    there
}

/// Another window may be in front: its program gets its layout back.
pub(super) fn window_changed() {
    PROGRAMS.with_borrow_mut(|programs| {
        let Some(programs) = programs.as_mut().filter(|_| hook::enabled()) else {
            return;
        };
        // SAFETY: no arguments, returns a handle value only.
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() || window.0 as usize == programs.window {
            return;
        }
        let Some(program) = front::program_of(window) else {
            // A Store app that is still starting: asked again at the next look.
            return;
        };
        if let Some(layout) = programs.came(window.0 as usize, program) {
            switch(layout);
        }
    });
}

/// The window in front had time to apply a switch: its layout is noted. True when it is to be
/// looked at again shortly.
pub(super) fn note_layout() -> bool {
    window_changed();
    PROGRAMS.with_borrow_mut(|programs| {
        let Some(programs) = programs.as_mut().filter(|_| hook::enabled()) else {
            return false;
        };
        let layout = layouts::SystemLayouts.current();
        // SAFETY: as above.
        let window = unsafe { GetForegroundWindow() }.0 as usize;
        // Read before the window: if another came to the front meanwhile, it may be that one's.
        // Some console windows do not tell their layout.
        let Some(layout) = layout.filter(|l| l.0 != 0 && window == programs.window) else {
            return false;
        };
        programs.types(layout).is_some_and(switch)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: LayoutId = LayoutId(0x0409_0409);
    const RU: LayoutId = LayoutId(0x0419_0419);

    fn app(name: &str) -> Option<String> {
        Some(name.into())
    }

    #[test]
    fn each_program_gets_its_layout_back() {
        let mut p = Programs::default();
        // Not seen before: it keeps the layout it has.
        assert_eq!(p.came(1, app("Code.exe")), None);
        assert_eq!(p.types(EN), None);
        assert_eq!(p.came(2, app("Telegram.exe")), None);
        p.types(EN);
        // The user, or a fix, switched it.
        p.types(RU);
        assert_eq!(p.came(1, app("code.exe")), Some(EN));
        assert_eq!(p.types(EN), None);
        // Another window of the same program changes nothing.
        assert_eq!(p.came(3, app("Code.exe")), None);
        // Over the desktop.
        assert_eq!(p.came(4, None), None);
        p.types(EN);
        assert_eq!(p.came(2, app("Telegram.exe")), Some(RU));
    }

    #[test]
    fn a_layout_not_taken_is_asked_for_once_more() {
        let mut p = Programs::default();
        p.came(1, app("a.exe"));
        p.types(RU);
        p.came(2, app("b.exe"));
        p.types(EN);
        assert!(!p.settling);
        assert_eq!(p.came(1, app("a.exe")), Some(RU));
        assert!(p.settling);
        assert_eq!(p.types(EN), Some(RU));
        assert!(p.settling, "asked again");
        // A window that cannot be switched (run as administrator): what it has counts.
        assert_eq!(p.types(EN), None);
        assert!(!p.settling);
        p.came(2, app("b.exe"));
        assert_eq!(p.came(1, app("a.exe")), Some(EN));
    }
}
