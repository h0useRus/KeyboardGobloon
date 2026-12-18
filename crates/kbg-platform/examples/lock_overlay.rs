//! Shows the Caps Lock / Num Lock box in each state in turn at the bottom right, to check the
//! drawing (take a screenshot meanwhile). Presses no keys.
//! `cargo run -p kbg-platform --example lock_overlay`

#[cfg(windows)]
fn main() {
    use kbg_platform::{LockTexts, sample_lock_overlay, set_lock_overlay};
    use kbg_settings::Corner;
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

    // SAFETY: a process-wide setting before any window exists (as the app's tray does).
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    set_lock_overlay(
        true,
        Corner::BottomRight,
        LockTexts {
            caps_on: "Caps Lock on".into(),
            caps_off: "Caps Lock off".into(),
            num_on: "Num Lock on".into(),
            num_off: "Num Lock off".into(),
        },
    );
    for (caps, on) in [(true, true), (true, false), (false, true), (false, false)] {
        sample_lock_overlay(caps, on, Corner::BottomRight);
        let until = std::time::Instant::now() + std::time::Duration::from_millis(2200);
        while std::time::Instant::now() < until {
            let mut msg = MSG::default();
            // SAFETY: this thread's message queue (the overlay's timers).
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

#[cfg(not(windows))]
fn main() {}
