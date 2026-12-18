//! Everything that talks to the OS, behind one interface: the app, the settings window and the
//! engine never use `windows::` or `cfg(windows)` themselves. `windows/` is the real one;
//! `none.rs` lets the workspace build elsewhere (nothing works there yet).

#[cfg(not(windows))]
mod none;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
pub use none::*;
#[cfg(windows)]
pub use windows::*;

/// The tray's texts, already translated.
#[derive(Clone)]
pub struct TrayMenu {
    pub tooltip: String,
    /// The on/off item (ticked while on).
    pub enabled: String,
    pub settings: String,
    pub exit: String,
}

/// What the tray asks of the app; handled on the tray's thread.
pub enum TrayEvent {
    /// A left click on the icon, at this point (physical pixels): open the panel there, or
    /// close it when it is open.
    OpenPanel { x: i32, y: i32 },
    /// "Settings…" in the menu.
    OpenSettings,
    /// The settings window saved settings.gob.
    Reload,
    /// The settings window records a hotkey (true) or stopped (false): hotkeys rest meanwhile.
    Recording(bool),
}

/// A rectangle on the screen, in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// What a process uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Private bytes.
    pub memory: u64,
    /// CPU time so far, kernel + user, in 100 ns units.
    pub cpu_time: u64,
}

/// The Caps Lock / Num Lock overlay's texts, already translated.
#[derive(Clone, Debug, Default)]
pub struct LockTexts {
    pub caps_on: String,
    pub caps_off: String,
    pub num_on: String,
    pub num_off: String,
}
