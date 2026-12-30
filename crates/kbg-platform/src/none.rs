//! Stand-ins for systems without a backend yet: the app starts, sees no input and exits.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::SyncSender;

use kbg_core::{Input, LayoutId, Layouts, Stroke};
use kbg_settings::Hotkeys;

use crate::{ScreenRect, TrayEvent, TrayMenu, Usage};

pub struct InputHook;

pub fn start_input(_tx: SyncSender<Input>) -> Option<InputHook> {
    None
}

pub fn set_hotkeys(_hotkeys: &Hotkeys, _long_press_ms: u32) {}

pub fn enabled() -> bool {
    true
}

pub fn set_enabled(_on: bool) {}

pub struct SystemLayouts;

impl Layouts for SystemLayouts {
    fn current(&self) -> Option<LayoutId> {
        None
    }

    fn installed(&self) -> Vec<LayoutId> {
        Vec::new()
    }

    fn render(&self, _layout: LayoutId, _strokes: &[Stroke]) -> Option<String> {
        None
    }

    fn stroke(&self, _layout: LayoutId, _c: char) -> Option<Stroke> {
        None
    }
}

pub fn language_letters(_layout: LayoutId) -> String {
    "??".into()
}

pub fn layout_serves(_layout: LayoutId, _klids: &[String]) -> bool {
    false
}

pub fn map_file(path: &Path) -> std::io::Result<kbg_core::Bytes> {
    std::fs::read(path).map(kbg_core::Bytes::new)
}

pub fn replace(_erase: usize, _text: &str) {}

pub fn mask_modifiers() {}

pub fn type_text(_text: &str) {}

pub fn dictate(_text: &str) {}

pub fn resend(_event: kbg_core::KeyEvent) {}

pub fn types_into_front() -> bool {
    false
}

pub fn takes_text() -> bool {
    false
}

#[derive(Default)]
pub struct Notice;

impl Notice {
    pub fn show(&mut self, _text: &str) {}

    pub fn finish(self, _text: &str) {}

    pub fn wait(&self, time: std::time::Duration) {
        std::thread::sleep(time);
    }
}

pub struct Recording;

impl Recording {
    pub fn start() -> Option<Self> {
        None
    }

    pub fn stopped(&self) -> bool {
        true
    }
}

pub fn caps_lock_off() {}

pub struct PasswordFields;

impl PasswordFields {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self
    }

    pub fn focused(&self) -> bool {
        false
    }
}

pub fn front_app() -> crate::FrontApp {
    crate::FrontApp::default()
}

pub fn open_apps() -> Vec<String> {
    Vec::new()
}

pub fn switch_layout(_layout: LayoutId) {}

pub fn transform_selection(_change: impl FnOnce(&str) -> Option<String>) {}

pub fn paste_plain() {}

pub fn paste(_content: impl FnOnce() -> Option<crate::Pasted> + Send + 'static, _wait: bool) {}

pub fn copy_text(_text: &str) -> bool {
    false
}

pub fn clipboard_text() -> Option<String> {
    None
}

pub fn clipboard_html() -> Option<String> {
    None
}

pub fn clipboard_image() -> Option<crate::ClipboardImage> {
    None
}

pub fn pick_screen_part(_hint: &str) -> Option<crate::ScreenPart> {
    None
}

pub fn show_notice(_text: &str, _near: ScreenRect) {}

pub fn recognize_text(_width: u32, _height: u32, _bgra: &[u8]) -> Result<String, String> {
    Err("text recognition needs Windows".into())
}

pub fn claim_instance() -> bool {
    true
}

pub fn release_instance() {}

pub fn instance_running() -> bool {
    false
}

pub fn admin_possible() -> bool {
    false
}

pub fn admin_copy(_home: &Path) -> crate::AdminCopy {
    crate::AdminCopy::None
}

pub fn admin_folder() -> Option<PathBuf> {
    None
}

pub fn request_admin(_exe: &Path, _step: crate::AdminStep, _wait: bool) -> bool {
    false
}

pub fn run_admin_step(_step: crate::AdminStep, _home: &Path) -> bool {
    false
}

pub fn start_admin_copy() -> bool {
    false
}

pub fn start_as_user(_exe: &Path, _args: &[String]) -> Result<(), String> {
    Err("needs Windows".into())
}

pub fn free_space(_dir: &std::path::Path) -> Option<u64> {
    None
}

pub fn cpp_runtime() -> bool {
    true
}

pub fn default_data_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config/KeyboardGobloon"))
}

pub fn local_time() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}", now.as_secs(), now.subsec_millis())
}

pub fn user_language() -> Option<String> {
    None
}

pub fn run_tray(_menu: TrayMenu, _on_event: Rc<dyn Fn(TrayEvent)>) {}

pub fn set_tray_menu(_menu: TrayMenu) {}

pub fn system_accent() -> Option<[u8; 3]> {
    None
}

pub fn tray_preview(
    _icon: kbg_settings::TrayIcon,
    _accent: Option<[u8; 3]>,
    _size: i32,
    _light: bool,
) -> Option<Vec<u8>> {
    None
}

pub fn notify_input() {}

pub fn notify_app() -> bool {
    false
}

pub fn notify_recording(_on: bool) -> bool {
    false
}

pub fn autostart() -> bool {
    false
}

pub fn set_autostart(_exe: &Path, _on: bool) -> bool {
    false
}

pub fn system_switch_keys() -> Vec<String> {
    Vec::new()
}

pub fn held_keys() -> Vec<u16> {
    Vec::new()
}

pub fn window_open(_title: &str) -> bool {
    false
}

pub fn focus_window(_title: &str) -> bool {
    false
}

pub fn allow_foreground() {}

pub fn front_window() -> isize {
    0
}

pub fn activate(_window: isize) {}

pub struct Helper(std::process::Child);

impl Helper {
    pub fn start(mut command: std::process::Command) -> std::io::Result<Self> {
        command.spawn().map(Self)
    }

    pub fn running(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn language_name(_layout: LayoutId) -> String {
    String::new()
}

pub fn app_enabled() -> Option<bool> {
    None
}

pub fn set_app_enabled(_on: bool) -> Option<bool> {
    None
}

pub fn notify_panel_closed() -> bool {
    false
}

pub fn animations() -> bool {
    true
}

pub fn cloak(_window: isize, _on: bool) {}

pub fn cursor() -> (i32, i32) {
    (0, 0)
}

pub fn work_area_at(_x: i32, _y: i32) -> (ScreenRect, f32) {
    (
        ScreenRect {
            x: 0,
            y: 0,
            w: 1280,
            h: 720,
        },
        1.0,
    )
}

pub fn close_window(_title: &str) -> bool {
    false
}

pub fn own_usage() -> Usage {
    Usage::default()
}

pub fn app_usage() -> Option<Usage> {
    None
}

pub fn set_lock_overlay(_on: bool, _corner: kbg_settings::Corner) {}

pub fn set_program_layouts(_on: bool) {}

pub fn set_language_mark(_on: bool) {}

#[doc(hidden)]
pub fn text_cursor() -> Option<crate::ScreenRect> {
    None
}

#[doc(hidden)]
pub fn sample_language_mark(
    _letters: &str,
    _country: Option<&str>,
    _key: bool,
    _place: crate::ScreenRect,
) {
}

pub fn preview_lock_overlay() -> bool {
    false
}

#[doc(hidden)]
pub fn sample_lock_overlay(_caps: bool, _on: bool, _corner: kbg_settings::Corner) {}

pub fn symbol_fonts() -> Vec<Vec<u8>> {
    Vec::new()
}

pub fn installed_copy(_exe_dir: &std::path::Path) -> bool {
    false
}

pub fn update_asset(installed: bool) -> &'static str {
    if installed {
        "-setup.exe"
    } else {
        "-portable.zip"
    }
}

pub fn run_installer(_setup: &std::path::Path) -> Result<(), String> {
    Err("updates need Windows".into())
}

pub fn wait_for_process(_pid: u32, _timeout: std::time::Duration) {}

pub fn quit_app() -> Option<u32> {
    None
}

pub fn save_secret(_name: &str, _secret: &str) -> Result<(), String> {
    Err("keys need Windows".into())
}

pub fn load_secret(_name: &str) -> Option<String> {
    None
}

pub fn delete_secret(_name: &str) {}

pub fn mark_panel() {}

pub fn mark_download() {}
