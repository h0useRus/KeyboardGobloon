//! Updates: the Inno Setup installer (installed copies) and the portable zip. The panel finds,
//! downloads and starts them; these are the parts that need Windows.

use std::path::Path;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, PostMessageW, SW_SHOWNORMAL, WM_CLOSE,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Copies installed by the setup have its uninstaller next to the exe.
pub fn installed_copy(exe_dir: &Path) -> bool {
    exe_dir.join("unins000.exe").exists()
}

/// The end of the release file name this copy updates from.
pub fn update_asset(installed: bool) -> &'static str {
    if installed {
        "-setup.exe"
    } else {
        "-portable.zip"
    }
}

/// Runs the new installer silently; it asks the app to exit, waits for it and the panel, and starts
/// the app again (`/UPDATE=1`). A copy for all users asks for administrator rights before that.
pub fn run_installer(setup: &Path) -> Result<(), String> {
    let params = "/SILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /UPDATE=1";
    let (file, params) = (HSTRING::from(setup.as_os_str()), HSTRING::from(params));
    // SAFETY: the strings outlive the call.
    let h = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &file,
            &params,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values above 32 mean success.
    if h.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "could not start the installer (code {})",
            h.0 as isize
        ))
    }
}

/// Waits (at most `timeout`) for process `pid` to exit.
pub fn wait_for_process(pid: u32, timeout: Duration) {
    // SAFETY: the handle is closed after the wait.
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, timeout.as_millis().min(u128::from(u32::MAX)) as u32);
            let _ = CloseHandle(h);
        }
    }
}

/// Asks the running app to exit (as its Exit menu item does); its process id, `None` when it
/// does not run.
pub fn quit_app() -> Option<u32> {
    let window = super::tray::app_window()?;
    let mut pid = 0u32;
    // SAFETY: a window's process id, then a message posted to it.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).ok()?;
    }
    Some(pid)
}

/// Marks the panel as running for the installer, which waits for it (AppMutex in
/// installer/KeyboardGobloon.iss). Never blocks a second panel.
pub fn mark_panel() {
    let name = if cfg!(debug_assertions) {
        w!("Local\\KeyboardGobloon.debug.panel")
    } else {
        w!("Local\\KeyboardGobloon.panel")
    };
    // SAFETY: the handle stays open for the life of the process, on purpose.
    let _ = unsafe { CreateMutexW(None, false, name) };
}

/// Marks a running download of the language model for the installer, which pauses it
/// (PauseModelDownload in installer/KeyboardGobloon.iss).
pub fn mark_download() {
    let name = if cfg!(debug_assertions) {
        w!("Local\\KeyboardGobloon.debug.download")
    } else {
        w!("Local\\KeyboardGobloon.download")
    };
    // SAFETY: the handle stays open for the life of the process, on purpose.
    let _ = unsafe { CreateMutexW(None, false, name) };
}
