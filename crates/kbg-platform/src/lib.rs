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

/// The tray's texts, already translated, and what its icon shows.
#[derive(Clone)]
pub struct TrayMenu {
    pub tooltip: String,
    /// The on/off item (ticked while on).
    pub enabled: String,
    pub settings: String,
    pub exit: String,
    pub icon: kbg_settings::TrayIcon,
    /// The colour of the icon's key; none = the Gobloon green.
    pub accent: Option<[u8; 3]>,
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

/// The program in front.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontApp {
    /// Its file name (`Code.exe`); empty when Windows does not say.
    pub exe: String,
    /// It covers its whole screen, as games and videos do.
    pub full_screen: bool,
}

/// A rectangle on the screen, in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// What a paste puts on the clipboard for its one Ctrl+V.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pasted {
    Text(String),
    /// Files, pasted into a folder as copies.
    Files(Vec<std::path::PathBuf>),
}

/// A picture on the clipboard, as it was there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardImage {
    /// A PNG file's bytes.
    Png(Vec<u8>),
    /// A device-independent bitmap: BITMAPINFOHEADER (or a V5 header), colour masks, pixels.
    Dib(Vec<u8>),
}

/// A part of the screen the user drew a box around.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenPart {
    pub place: ScreenRect,
    /// Its pixels: opaque BGRA rows from the top, `place.w` x `place.h`.
    pub bgra: Vec<u8>,
}

/// What a process uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Private bytes.
    pub memory: u64,
    /// CPU time so far, kernel + user, in 100 ns units.
    pub cpu_time: u64,
}

/// What the app's exe does with administrator rights, by its argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminStep {
    /// Makes or renews the protected copy and starts it.
    On,
    /// Removes it and starts the app as usual.
    Off,
    /// Removes it (uninstalling).
    Remove,
}

impl AdminStep {
    const ALL: [Self; 3] = [Self::On, Self::Off, Self::Remove];

    /// The installer uses `--admin-remove` (installer/KeyboardGobloon.iss).
    pub fn flag(self) -> &'static str {
        match self {
            Self::On => "--admin-on",
            Self::Off => "--admin-off",
            Self::Remove => "--admin-remove",
        }
    }

    /// The step this process was started for.
    pub fn asked() -> Option<Self> {
        let arg = std::env::args().nth(1)?;
        Self::ALL.into_iter().find(|s| s.flag() == arg)
    }
}

/// The copy that runs with administrator rights, as the app it belongs to finds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminCopy {
    /// None, or that of another folder's app.
    None,
    /// Of another version than the app: an update came since.
    Old,
    Current,
}
