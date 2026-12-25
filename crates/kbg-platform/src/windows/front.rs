//! Which program is in front and whether it fills the screen, asked only when a word is about
//! to be retyped; and the programs with open windows, for the panel's list.

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, IsZoomed,
    WS_CAPTION, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};
use windows::core::{BOOL, PWSTR};

use crate::FrontApp;

/// Windows' own: the desktop, Start and search fill the screen without being a game.
const SHELL: [&str; 5] = [
    "explorer.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
];
/// Owns the windows of Store apps; the app itself is the process of a window inside.
const STORE_FRAME: &str = "applicationframehost.exe";

fn is_any(exe: &str, names: &[&str]) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(exe))
}

/// The program in front.
pub fn front_app() -> FrontApp {
    // SAFETY: no arguments, returns a handle value only.
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return FrontApp::default();
    }
    let exe = exe_of(window).unwrap_or_default();
    let full_screen = !is_any(&exe, &SHELL) && fills_screen(window);
    FrontApp { exe, full_screen }
}

/// The program of `window` by its file name: `Some(None)` for Windows' own, this process and what
/// cannot be named; `None` for a Store app whose own window is not there yet.
pub(super) fn program_of(window: HWND) -> Option<Option<String>> {
    if pid_of(window) == std::process::id() {
        return Some(None);
    }
    match exe_of(window) {
        Some(exe) if exe.eq_ignore_ascii_case(STORE_FRAME) => None,
        exe => Some(exe.filter(|e| !is_any(e, &SHELL))),
    }
}

/// The programs with a window on the taskbar, the last used first, without this process.
pub fn open_apps() -> Vec<String> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: the callback gets the vector only during this call.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&raw mut windows as isize));
    }
    let mut apps: Vec<String> = Vec::new();
    for window in windows {
        if !on_taskbar(window) || pid_of(window) == std::process::id() {
            continue;
        }
        let Some(exe) = exe_of(window) else { continue };
        // A minimized Store app does not tell its own name: the frame's would match nothing.
        let known = !is_any(&exe, &SHELL) && !exe.eq_ignore_ascii_case(STORE_FRAME);
        if known && !apps.contains(&exe) {
            apps.push(exe);
        }
    }
    apps
}

unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the vector of the function that enumerates, alive until it returns.
    unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
    BOOL(1)
}

/// Visible, with a title, not a tool window, not one Windows keeps hidden (suspended Store apps,
/// other desktops).
fn on_taskbar(window: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: plain queries; a window that closed meanwhile only fails them.
    unsafe {
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        IsWindowVisible(window).as_bool()
            && cloaked == 0
            && GetWindowTextLengthW(window) > 0
            && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
    }
}

fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: writes the local.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// The file name of a window's program.
fn exe_of(window: HWND) -> Option<String> {
    let pid = pid_of(window);
    let exe = exe_name(pid)?;
    if !exe.eq_ignore_ascii_case(STORE_FRAME) {
        return Some(exe);
    }
    let mut inside: Vec<HWND> = Vec::new();
    // SAFETY: as in open_apps.
    unsafe {
        let _ = EnumChildWindows(
            Some(window),
            Some(collect),
            LPARAM(&raw mut inside as isize),
        );
    }
    let app = inside.into_iter().map(pid_of).find(|&p| p != 0 && p != pid);
    app.and_then(exe_name).or(Some(exe))
}

fn exe_name(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: a query-only handle, closed here; the buffer is as long as `len` says.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let named = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        named.ok()?;
    }
    let path = String::from_utf16_lossy(buf.get(..len as usize)?);
    path.rsplit('\\').next().map(str::to_string)
}

/// Covers its whole screen, taskbar included, without a title bar. A maximized window does not
/// count, even where no taskbar is in its way: it has a title bar, or (drawing its own) still the
/// frame to resize it, which programs take off for full screen.
fn fills_screen(window: HWND) -> bool {
    let mut rect = RECT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain queries into locals; this thread's DPI awareness is put back after them, so
    // both rectangles are in real pixels.
    unsafe {
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        let framed = IsZoomed(window).as_bool() && style & WS_THICKFRAME.0 != 0;
        if framed || style & WS_CAPTION.0 == WS_CAPTION.0 {
            return false;
        }
        let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let known = GetWindowRect(window, &mut rect).is_ok()
            && GetMonitorInfoW(monitor, &mut info).as_bool();
        if !before.0.is_null() {
            SetThreadDpiAwarenessContext(before);
        }
        known && covers(&rect, &info.rcMonitor)
    }
}

fn covers(window: &RECT, screen: &RECT) -> bool {
    window.left <= screen.left
        && window.top <= screen.top
        && window.right >= screen.right
        && window.bottom >= screen.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn the_whole_screen_counts_the_work_area_does_not() {
        let screen = rect(-1920, 0, 0, 1080);
        assert!(covers(&screen, &screen));
        assert!(covers(&rect(-1921, -1, 1, 1081), &screen));
        assert!(!covers(&rect(-1920, 0, 0, 1040), &screen));
        assert!(!covers(&rect(0, 0, 1920, 1080), &screen));
    }

    #[test]
    fn names_a_process_by_its_file() {
        let own = exe_name(std::process::id()).unwrap();
        assert!(
            own.starts_with("kbg_platform") && own.ends_with(".exe"),
            "{own}"
        );
    }
}
