//! System settings and helpers for the settings window: starting with Windows, the Windows
//! switch hotkey, keys held while recording a hotkey, bringing a window to the front.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, WIN32_ERROR};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, FindWindowW, GetForegroundWindow, IsIconic, SW_RESTORE,
    SetForegroundWindow, ShowWindow,
};
use windows::core::{HSTRING, PCWSTR, w};

/// The window class of the panel (winit's default on Windows): a lookup by title alone would
/// also find an Explorer window of the "Keyboard Gobloon" install folder.
pub(super) const PANEL_CLASS: PCWSTR = w!("Window Class");

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// The value the installer and the settings window write (installer/KeyboardGobloon.iss).
const RUN_VALUE: PCWSTR = w!("KeyboardGobloon");

/// Where Task Manager and Windows' settings keep what the user switched off there: the first byte
/// is odd for a program that must not start, whatever [`RUN`] says.
const APPROVED: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");

/// Switched off in Task Manager or Windows' settings.
fn startup_disabled() -> bool {
    let mut state = [0u8; 12];
    let mut size = state.len() as u32;
    // SAFETY: the buffer and its size in bytes match.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            RUN_VALUE,
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    result == ERROR_SUCCESS && state[0] & 1 != 0
}

fn read_string(key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the buffer and its size in bytes match.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..len.min(buf.len())]))
}

/// The accent colour set in Windows (Settings > Personalization > Colors), `[r, g, b]`.
pub fn system_accent() -> Option<[u8; 3]> {
    let mut color = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the value is written into the local, with its size.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut color).cast()),
            Some(&mut size),
        )
    };
    // 0xAABBGGRR
    let [r, g, b, _] = color.to_le_bytes();
    (result == ERROR_SUCCESS).then_some([r, g, b])
}

/// Bytes this user can still write to the drive of `dir`, an existing folder.
pub fn free_space(dir: &Path) -> Option<u64> {
    let mut free = 0u64;
    // SAFETY: the path ends with a zero, the number is written into the local.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// Whether Microsoft's Visual C++ runtime is installed: the language model's engine does not start
/// without it, and Windows would show an error box of its own.
pub fn cpp_runtime() -> bool {
    std::env::var_os("SystemRoot").is_some_and(|root| {
        let system = Path::new(&root).join("System32");
        ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]
            .iter()
            .all(|dll| system.join(dll).is_file())
    })
}

/// Whether Keyboard Gobloon starts with Windows.
pub fn autostart() -> bool {
    read_string(RUN, RUN_VALUE).is_some() && !startup_disabled()
}

/// Starts `exe` with Windows, or stops doing so.
pub fn set_autostart(exe: &Path, on: bool) -> bool {
    // SAFETY: registry writes of a string we own, with its size in bytes.
    let result: WIN32_ERROR = unsafe {
        if on {
            // Else a program switched off in Task Manager would stay off.
            if startup_disabled() {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, RUN_VALUE);
            }
            let command: Vec<u16> = format!("\"{}\"", exe.display())
                .encode_utf16()
                .chain([0])
                .collect();
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                RUN_VALUE,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                (command.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_VALUE)
        }
    };
    result == ERROR_SUCCESS || (!on && !autostart())
}

/// Whether the taskbar is light (Windows' "default Windows mode"); dark when not set.
pub(super) fn light_taskbar() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the value and its size in bytes match.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    result == ERROR_SUCCESS && value != 0
}

/// The keys Windows itself switches layouts with, as text: Win+Space always, plus the
/// hotkey set in Windows' language settings (`Alt+Shift`, `Ctrl+Shift`, `` ` `` or none).
pub fn system_switch_keys() -> Vec<String> {
    let toggle = w!("Keyboard Layout\\Toggle");
    let setting = read_string(toggle, w!("Language Hotkey"))
        .or_else(|| read_string(toggle, w!("Hotkey")))
        .unwrap_or_else(|| "1".into());
    let mut keys = vec!["Win+Space".to_string()];
    match setting.trim() {
        "1" => keys.push("Alt+Shift".into()),
        "2" => keys.push("Ctrl+Shift".into()),
        "4" => keys.push("`".into()),
        _ => {}
    }
    keys
}

/// Virtual-key codes of every key held down now, left and right modifiers apart (for
/// recording a hotkey; egui knows no Pause key).
pub fn held_keys() -> Vec<u16> {
    // Ctrl+Pause arrives as VK_CANCEL (0x03).
    std::iter::once(0x03u16)
        .chain(0x08..0xFF)
        // Mouse buttons, and the generic Shift/Ctrl/Alt (their sides are listed).
        .filter(|vk| !matches!(vk, 0x10..=0x12))
        // SAFETY: reads the key state only.
        .filter(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
        .collect()
}

/// Brings the panel window titled `title` to the front; false when there is none.
pub fn focus_window(title: &str) -> bool {
    // SAFETY: finding and activating a top-level window by title.
    unsafe {
        let Ok(window) = FindWindowW(PANEL_CLASS, &HSTRING::from(title)) else {
            return false;
        };
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
        true
    }
}

/// Whether a window of the panel's exe with this title is open.
pub fn window_open(title: &str) -> bool {
    // SAFETY: a plain query.
    unsafe { FindWindowW(PANEL_CLASS, &HSTRING::from(title)) }.is_ok()
}

/// The window in front, to come back to with [`activate`].
pub fn front_window() -> isize {
    // SAFETY: a plain query.
    unsafe { GetForegroundWindow() }.0 as isize
}

/// Gives the focus back to `window` (from [`front_window`]). Works while our own window is in
/// front.
pub fn activate(window: isize) {
    // SAFETY: a window that closed meanwhile only fails the call.
    let _ = unsafe { SetForegroundWindow(HWND(window as *mut _)) };
}

/// Lets a program we start next take the foreground (the user just clicked our tray).
pub fn allow_foreground() {
    // SAFETY: no arguments that matter.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}
