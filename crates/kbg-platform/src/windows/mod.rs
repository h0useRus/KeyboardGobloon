mod admin;
mod caret;
mod child;
mod flags;
mod front;
mod hook;
mod icon;
mod inject;
mod instance;
mod layouts;
mod mapped;
mod mark;
mod ocr;
mod overlay;
mod panel;
mod password;
mod programs;
mod region;
mod secret;
mod selection;
mod system;
mod tile;
mod tray;
mod update;
mod voice;

use std::path::PathBuf;

use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::System::SystemInformation::GetLocalTime;

pub use admin::{
    admin_copy, admin_folder, admin_possible, request_admin, run_admin_step, start_admin_copy,
    start_as_user, types_into_front,
};
pub use caret::takes_text;
pub use child::Helper;
pub use front::{front_app, open_apps};
pub use hook::{InputHook, enabled, set_enabled, set_hotkeys, start as start_input};
pub use inject::{caps_lock_off, dictate, mask_modifiers, replace, resend, type_text};
pub use instance::{
    claim as claim_instance, release as release_instance, running as instance_running,
};
pub use layouts::language_name;
pub use layouts::{SystemLayouts, language_letters, layout_serves, switch as switch_layout};
pub use mapped::map_file;
pub use mark::{configure as set_language_mark, sample as sample_language_mark, text_cursor};
pub use ocr::recognize_text;
pub use overlay::{configure as set_lock_overlay, sample as sample_lock_overlay};
pub use panel::{
    animations, app_usage, cloak, close_window, cursor, own_usage, symbol_fonts, work_area_at,
};
pub use password::PasswordFields;
pub use programs::configure as set_program_layouts;
pub use region::{Notice, pick_screen_part, show_notice};
pub use secret::{delete as delete_secret, load as load_secret, save as save_secret};
pub use selection::{
    clipboard_html, clipboard_image, clipboard_text, copy_text, paste, paste_plain,
    transform as transform_selection,
};
pub use system::{
    activate, allow_foreground, autostart, cpp_runtime, focus_window, free_space, front_window,
    held_keys, set_autostart, system_accent, system_switch_keys, window_open,
};
pub use tray::{
    app_enabled, notify_app, notify_input, notify_panel_closed, notify_recording,
    preview_lock_overlay, run as run_tray, set_app_enabled, set_menu as set_tray_menu,
    tray_preview,
};
pub use update::{
    installed_copy, mark_download, mark_panel, quit_app, run_installer, update_asset,
    wait_for_process,
};
pub use voice::Recording;

/// `%APPDATA%\KeyboardGobloon`.
pub fn default_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("KeyboardGobloon"))
}

/// Local time like `2026-10-31 14:03:27.512`.
pub fn local_time() -> String {
    // SAFETY: GetLocalTime only writes the returned struct.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// The user's language code (`ru` from `ru-RU`).
pub fn user_language() -> Option<String> {
    // LOCALE_NAME_MAX_LENGTH
    let mut buf = [0u16; 85];
    // SAFETY: the buffer is as long as the slice says.
    let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
    let name = String::from_utf16_lossy(buf.get(..(len as usize).checked_sub(1)?)?);
    name.split('-').next().map(str::to_lowercase)
}
