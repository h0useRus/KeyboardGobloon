//! Shows the language mark at a place on the screen, once in each style, to check the drawing (take
//! a screenshot meanwhile). Presses no keys.
//! `cargo run -p kbg-platform --example language_mark -- <x> <y>` (physical pixels); without a place
//! it only prints, for 10 seconds, where the text cursor of the window in front is and how long the
//! search took.

#[cfg(windows)]
fn main() {
    use kbg_platform::{
        ScreenRect, front_app, sample_language_mark, set_language_mark, text_cursor,
    };
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

    // SAFETY: a process-wide setting before any window exists (as the app's tray does).
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let args: Vec<i32> = std::env::args().skip(1).flat_map(|a| a.parse()).collect();
    let [x, y] = args[..] else {
        for _ in 0..10 {
            let start = std::time::Instant::now();
            let found = text_cursor();
            println!("{}: {found:?} in {:?}", front_app().exe, start.elapsed());
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        return;
    };
    set_language_mark(true);
    let place = ScreenRect { x, y, w: 1, h: 18 };
    for (country, key) in [(None, true), (Some("RU"), false), (Some("AU"), true)] {
        sample_language_mark("RU", country, key, place);
        let until = std::time::Instant::now() + std::time::Duration::from_millis(1500);
        while std::time::Instant::now() < until {
            let mut msg = MSG::default();
            // SAFETY: this thread's message queue (the mark's timers).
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
