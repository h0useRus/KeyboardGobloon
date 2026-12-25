//! For the settings panel, a flyout next to the tray icon (as Monitor Gobloon's): where it fits
//! on the screen, the system's animation setting, hiding it while it gets ready, closing it,
//! and what the running app uses.

use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetCursorPos, GetWindowThreadProcessId, PostMessageW, SPI_GETCLIENTAREAANIMATION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WM_CLOSE,
};
use windows::core::{BOOL, HSTRING};

use crate::{ScreenRect, Usage};

/// Windows' own fonts with the symbols the panel's fonts lack (Segoe UI, Segoe UI Symbol); one
/// that cannot be read is left out.
pub fn symbol_fonts() -> Vec<Vec<u8>> {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let fonts = std::path::Path::new(&windows).join("Fonts");
    ["segoeui.ttf", "seguisym.ttf"]
        .iter()
        .filter_map(|name| std::fs::read(fonts.join(name)).ok())
        .collect()
}

/// The system's "Animation effects" setting (Settings > Accessibility > Visual effects): off
/// means windows appear without sliding or fading.
pub fn animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL into the local it points to.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_err() || on.as_bool()
}

/// Hides a window of ours from view (`on`) or shows it again, without hiding it: it stays
/// "visible" to itself, so it keeps laying out and painting, and nothing of that is seen.
/// Also turns off the system's open/close animation for it (the panel draws its own).
pub fn cloak(window: isize, on: bool) {
    let hwnd = HWND(window as *mut _);
    let flag = BOOL::from(on);
    let off = BOOL(1);
    let size = size_of::<BOOL>() as u32;
    // SAFETY: the caller's own top-level window; each attribute reads one BOOL from a local.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const off).cast(),
            size,
        );
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, (&raw const flag).cast(), size);
    }
}

/// The mouse pointer in physical pixels.
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: writes one POINT.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// The work area (without the taskbar, physical pixels) and the scale (1.0 = 96 DPI) of the
/// screen at a point. Makes this process DPI aware first, so the numbers are real pixels.
pub fn work_area_at(x: i32, y: i32) -> (ScreenRect, f32) {
    // SAFETY: a process-wide setting (a second call just fails), then plain value queries.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = info.rcWork;
        (
            ScreenRect {
                x: r.left,
                y: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
            },
            dx as f32 / 96.0,
        )
    }
}

/// Closes the panel window titled `title`; false when there is none.
pub fn close_window(title: &str) -> bool {
    // SAFETY: finding a window by title and posting it a close request.
    unsafe {
        let Ok(window) = FindWindowW(super::system::PANEL_CLASS, &HSTRING::from(title)) else {
            return false;
        };
        PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
    }
}

fn ticks(f: FILETIME) -> u64 {
    (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
}

/// Private bytes and CPU time of a process handle.
///
/// # Safety
/// `process` must be a valid handle with query rights.
unsafe fn usage_of(process: windows::Win32::Foundation::HANDLE) -> Usage {
    let mut mem = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    let (mut c, mut e, mut k, mut u) = Default::default();
    // SAFETY: the caller's handle, and structs sized for the calls.
    unsafe {
        let _ = GetProcessMemoryInfo(process, (&raw mut mem).cast(), mem.cb);
        let _ = GetProcessTimes(process, &mut c, &mut e, &mut k, &mut u);
    }
    Usage {
        memory: mem.PrivateUsage as u64,
        cpu_time: ticks(k) + ticks(u),
    }
}

/// What this process uses.
pub fn own_usage() -> Usage {
    // SAFETY: the pseudo handle of this process needs no closing.
    unsafe { usage_of(GetCurrentProcess()) }
}

/// What the running app (KeyboardGobloon.exe) uses; `None` when it does not run.
pub fn app_usage() -> Option<Usage> {
    let window = super::tray::app_window()?;
    let mut pid = 0u32;
    // SAFETY: a window's process id, then a query-only handle closed below.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let usage = usage_of(process);
        let _ = CloseHandle(process);
        Some(usage)
    }
}
