//! The tray icon and its menu, on a hidden window that runs the main thread's message loop.
//!
//! The icon shows the language of the window in front ([`super::icon`]). There is no timer
//! while nothing happens: the hooks post [`WM_CHECK`] after every key release and click, the
//! system tells us when another window comes to the front, and a short one-shot timer then
//! reads the layout (the window applies a switch a moment after the keys).
//!
//! A left click opens the settings panel (or closes it), a right click the menu. The panel
//! talks to this window with registered messages: settings saved, a hotkey being recorded,
//! on/off, and that it closed.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kbg_core::{LayoutId, Layouts};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, EVENT_SYSTEM_FOREGROUND,
    FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, KillTimer, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    SetForegroundWindow, SetTimer, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER,
    WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::{flags, hook, icon, layouts, mark, programs};
use kbg_settings::TrayIcon;

use crate::{TrayEvent, TrayMenu};

const WM_TRAY: u32 = WM_APP + 1;
/// Something happened that may have changed the layout: look again shortly.
const WM_CHECK: u32 = WM_APP + 2;
/// Caps Lock or Num Lock was released: look at the lock states shortly (the overlay).
const WM_LOCK: u32 = WM_APP + 3;
/// The text cursor was looked for (the language mark); wparam = the search's number.
const WM_CARET: u32 = WM_APP + 4;
const ID_ENABLED: usize = 1;
const ID_SETTINGS: usize = 2;
const ID_EXIT: usize = 3;
const TIMER_LAYOUT: usize = 1;
const TIMER_LOCK: usize = 2;
/// Time for the system to apply the lock key before its state is read.
const LOCK_DELAY_MS: u32 = 30;
/// Time for the window to apply a layout switch before we read it.
const LAYOUT_DELAY_MS: u32 = 120;

/// The hidden window's class: the settings window finds the running app by it. Debug builds
/// have their own, like the single-instance mutex.
const CLASS: PCWSTR = if cfg!(debug_assertions) {
    w!("KeyboardGobloon.debug.tray")
} else {
    w!("KeyboardGobloon.tray")
};
/// Posted by the settings window after it saved settings.gob.
const RELOAD: PCWSTR = w!("KeyboardGobloon.reload");
/// Posted by the settings window while it records a hotkey (wparam 1) and after (0).
const RECORDING: PCWSTR = w!("KeyboardGobloon.recording");
/// Sent by the panel: wparam 0 asks, 1 turns the app off, 2 on; the answer is 1 + on.
const ENABLED: PCWSTR = w!("KeyboardGobloon.enabled");
/// Posted by the panel when a corner for the lock keys box was picked: show it there.
const LOCK_PREVIEW: PCWSTR = w!("KeyboardGobloon.lock-preview");
/// Posted by the panel as it closes on losing the focus.
const PANEL_CLOSED: PCWSTR = w!("KeyboardGobloon.panel-closed");
/// A click on the icon this soon after the panel closed is the click that closed it: the
/// panel stays closed instead of opening again.
const REOPEN_AFTER_MS: u64 = 400;

/// What the icon shows now: letters or a country's flag, on/off and pixel size.
#[derive(PartialEq)]
struct Shown {
    letters: String,
    /// The country whose flag shows instead of the letters.
    country: Option<String>,
    enabled: bool,
    size: i32,
    /// The taskbar is light: letters without the key are dark.
    light: bool,
}

struct Tray {
    menu: TrayMenu,
    on_event: Rc<dyn Fn(TrayEvent)>,
    icon: Option<HICON>,
    shown: Option<Shown>,
    /// The layout of the last window in front.
    layout: Option<LayoutId>,
    added: bool,
    /// Explorer broadcasts it after a restart: the icon must be added again.
    taskbar_created: u32,
    reload: u32,
    recording: u32,
    enabled: u32,
    panel_closed: u32,
    lock_preview: u32,
    /// When the panel last said it closed (GetTickCount64).
    panel_closed_at: u64,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// The hidden window, for [`notify_input`] from other threads.
static WINDOW: AtomicUsize = AtomicUsize::new(0);

/// A key went up or the mouse clicked: the layout may have changed. Cheap, any thread.
pub fn notify_input() {
    let window = WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        // SAFETY: posting to our own window; a closed one only fails the post.
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), WM_CHECK, WPARAM(0), LPARAM(0)) };
    }
}

/// With administrator rights Windows keeps other programs' messages from the window: lets those of
/// the panel, the installer (WM_CLOSE) and Explorer through.
fn accept_messages(window: HWND) {
    let ours = [
        RELOAD,
        RECORDING,
        ENABLED,
        PANEL_CLOSED,
        LOCK_PREVIEW,
        w!("TaskbarCreated"),
    ];
    // SAFETY: registered names and our own window.
    unsafe {
        let ours = ours.map(|name| RegisterWindowMessageW(name));
        for message in ours.into_iter().chain([WM_CLOSE, WM_TRAY]) {
            let _ = ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, None);
        }
    }
}

/// The running app's hidden window.
pub(super) fn app_window() -> Option<HWND> {
    // SAFETY: a lookup by class name.
    unsafe { FindWindowW(CLASS, None).ok() }
}

/// Caps Lock or Num Lock went up. Cheap, from the hook thread.
pub(super) fn notify_lock_key() {
    let window = WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        // SAFETY: posting to our own window; a closed one only fails the post.
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), WM_LOCK, WPARAM(0), LPARAM(0)) };
    }
}

fn post_to_app(message: PCWSTR, wparam: usize) -> bool {
    // SAFETY: posting a registered message to the app's window.
    unsafe {
        let Some(window) = app_window() else {
            return false;
        };
        PostMessageW(
            Some(window),
            RegisterWindowMessageW(message),
            WPARAM(wparam),
            LPARAM(0),
        )
        .is_ok()
    }
}

/// From the settings window: tells the running app to read settings.gob again. False when
/// the app is not running.
pub fn notify_app() -> bool {
    post_to_app(RELOAD, 0)
}

/// From the settings window: the app's hotkeys rest while a new one is recorded, so the keys
/// reach the recorder.
pub fn notify_recording(on: bool) -> bool {
    post_to_app(RECORDING, usize::from(on))
}

fn ask_enabled(wparam: usize) -> Option<bool> {
    let window = app_window()?;
    let mut result = 0usize;
    // SAFETY: a registered message with plain numbers, answered within the timeout.
    let sent = unsafe {
        SendMessageTimeoutW(
            window,
            RegisterWindowMessageW(ENABLED),
            WPARAM(wparam),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            500,
            Some(&mut result),
        )
    };
    (sent.0 != 0 && result > 0).then_some(result == 2)
}

/// From the panel: whether the running app is on; `None` when it does not run.
pub fn app_enabled() -> Option<bool> {
    ask_enabled(0)
}

/// From the panel: turns the running app on or off; its state after, `None` when it does not
/// run.
pub fn set_app_enabled(on: bool) -> Option<bool> {
    ask_enabled(if on { 2 } else { 1 })
}

/// From the panel: shows the lock keys box where the settings now put it.
pub fn preview_lock_overlay() -> bool {
    post_to_app(LOCK_PREVIEW, 0)
}

/// From the panel, as it closes on losing the focus (see [`REOPEN_AFTER_MS`]).
pub fn notify_panel_closed() -> bool {
    post_to_app(PANEL_CLOSED, 0)
}

/// New texts for the menu and tooltip and another kind of icon (after a settings change); call
/// it on the tray thread, from the event callback.
pub fn set_menu(menu: TrayMenu) {
    TRAY.with_borrow_mut(|t| {
        if let Some(t) = t {
            t.menu = menu;
            t.shown = None;
        }
    });
    let window = WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        refresh(HWND(window as _));
    }
}

/// The tray icon as it would look (`size` pixels square, premultiplied RGBA), for the panel:
/// with the first installed layout, for a flag the first one that has a flag. `light`: on a
/// light background; `accent`: the key's colour, none = the green.
pub fn tray_preview(
    kind: TrayIcon,
    accent: Option<[u8; 3]>,
    size: i32,
    light: bool,
) -> Option<Vec<u8>> {
    let installed = layouts::SystemLayouts.installed();
    let layout = installed
        .iter()
        .find(|l| kind.is_flag() && flags::find(&layouts::country(**l)).is_some())
        .or(installed.first());
    let letters = layout.map_or_else(|| "??".into(), |l| layouts::language_letters(*l));
    let country = layout.map(|l| layouts::country(*l));
    let look = icon::Look {
        letters: &letters,
        country: country.as_deref().filter(|_| kind.is_flag()),
        key: kind.has_key(),
        accent,
        enabled: true,
        light,
    };
    let mut pixels = icon::pixels(&look, size)?;
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Some(pixels)
}

fn icon_data(window: HWND, icon: HICON, tooltip: &str) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: icon,
        ..Default::default()
    };
    let tip: Vec<u16> = tooltip.encode_utf16().collect();
    let len = tip.len().min(data.szTip.len() - 1);
    data.szTip[..len].copy_from_slice(&tip[..len]);
    data
}

/// Draws the icon again when the language, on/off or size changed.
fn refresh(window: HWND) {
    let layout = layouts::SystemLayouts.current();
    // SAFETY: a plain system metric.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    TRAY.with_borrow_mut(|tray| {
        let Some(tray) = tray else { return };
        if let Some(layout) = layout {
            mark::layout_seen(layout, window, WM_CARET, || mark::Language {
                letters: layouts::language_letters(layout),
                country: (tray.menu.icon.is_flag()).then(|| layouts::country(layout)),
                key: tray.menu.icon.has_key(),
                accent: tray.menu.accent,
            });
        }
        // No window in front (the desktop): keep showing the last language.
        let layout = layout.or(tray.layout);
        tray.layout = layout;
        let shown = Shown {
            letters: layout.map_or_else(|| "??".into(), layouts::language_letters),
            country: layout
                .filter(|_| tray.menu.icon.is_flag())
                .map(layouts::country),
            enabled: hook::enabled(),
            size,
            // Read again only after a settings change, which clears `shown`.
            light: match &tray.shown {
                Some(shown) => shown.light,
                None => super::system::light_taskbar(),
            },
        };
        if tray.shown.as_ref() == Some(&shown) && tray.added {
            return;
        }
        let look = icon::Look {
            letters: &shown.letters,
            country: shown.country.as_deref(),
            key: tray.menu.icon.has_key(),
            accent: tray.menu.accent,
            enabled: shown.enabled,
            light: shown.light,
        };
        let Some(new_icon) = icon::language_icon(&look, size) else {
            log::warn!("tray icon could not be drawn");
            return;
        };
        let mut tooltip = format!("{} · {}", tray.menu.tooltip, shown.letters);
        if !shown.enabled {
            tooltip.push_str(" · ⏸");
        }
        let data = icon_data(window, new_icon, &tooltip);
        let message = if tray.added { NIM_MODIFY } else { NIM_ADD };
        // SAFETY: the struct is fully initialized and outlives the calls.
        let send = |message| unsafe { Shell_NotifyIconW(message, &data) }.as_bool();
        // The taskbar also says it was created when the screen's scale changes: the icon is still
        // there then and cannot be added, only changed.
        if send(message) || (!tray.added && send(NIM_MODIFY)) {
            tray.added = true;
        } else if !tray.added {
            log::warn!("tray icon could not be added");
        }
        if let Some(old) = tray.icon.replace(new_icon) {
            // SAFETY: our own icon, no longer shown.
            let _ = unsafe { DestroyIcon(old) };
        }
        tray.shown = Some(shown);
    });
}

fn show_menu(window: HWND) {
    let labels = TRAY.with_borrow(|t| t.as_ref().map(|t| t.menu.clone()));
    let Some(labels) = labels else { return };
    let (enabled, settings, exit) = (
        HSTRING::from(&labels.enabled),
        HSTRING::from(&labels.settings),
        HSTRING::from(&labels.exit),
    );
    // SAFETY: the menu lives until DestroyMenu below; the labels outlive TrackPopupMenu.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let check = if hook::enabled() {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        let _ = AppendMenuW(menu, MF_STRING | check, ID_ENABLED, &enabled);
        let _ = AppendMenuW(menu, MF_STRING, ID_SETTINGS, &settings);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, &exit);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Without this the menu does not close when the user clicks elsewhere.
        let _ = SetForegroundWindow(window);
        let _ = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            at.x,
            at.y,
            None,
            window,
            None,
        );
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

/// Calls the app back outside the borrow of `TRAY` (it may call [`set_menu`]).
fn send_event(event: TrayEvent) {
    let handler = TRAY.with_borrow(|t| t.as_ref().map(|t| t.on_event.clone()));
    if let Some(handler) = handler {
        handler(event);
    }
}

unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    programs::window_changed();
    notify_input();
}

unsafe extern "system" fn window_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY if lparam.0 as u32 == WM_RBUTTONUP => show_menu(window),
        WM_TRAY if lparam.0 as u32 == WM_LBUTTONUP => {
            let closed_at = TRAY.with_borrow(|t| t.as_ref().map_or(0, |t| t.panel_closed_at));
            // SAFETY: no arguments.
            let now = unsafe { GetTickCount64() };
            if now.saturating_sub(closed_at) > REOPEN_AFTER_MS {
                let mut at = POINT::default();
                // SAFETY: writes one POINT.
                let _ = unsafe { GetCursorPos(&mut at) };
                send_event(TrayEvent::OpenPanel { x: at.x, y: at.y });
            }
        }
        WM_CHECK => {
            // SAFETY: a one-shot timer on our own window; setting it again restarts it.
            let _ = unsafe { SetTimer(Some(window), TIMER_LAYOUT, LAYOUT_DELAY_MS, None) };
        }
        WM_LOCK => {
            // SAFETY: a one-shot timer on our own window.
            let _ = unsafe { SetTimer(Some(window), TIMER_LOCK, LOCK_DELAY_MS, None) };
        }
        WM_CARET => mark::show(wparam.0),
        WM_TIMER if wparam.0 == TIMER_LOCK => {
            // SAFETY: our own timer.
            let _ = unsafe { KillTimer(Some(window), TIMER_LOCK) };
            super::overlay::lock_key_released();
        }
        WM_TIMER if wparam.0 == TIMER_LAYOUT => {
            // SAFETY: our own timer.
            let _ = unsafe { KillTimer(Some(window), TIMER_LAYOUT) };
            refresh(window);
            if programs::note_layout() {
                notify_input();
            }
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
            // The icon size may have changed.
            TRAY.with_borrow_mut(|t| {
                if let Some(t) = t {
                    t.shown = None;
                }
            });
            refresh(window);
        }
        WM_COMMAND => match wparam.0 & 0xFFFF {
            ID_ENABLED => hook::set_enabled(!hook::enabled()),
            ID_SETTINGS => send_event(TrayEvent::OpenSettings),
            ID_EXIT => {
                // SAFETY: our own window, on its own thread.
                let _ = unsafe { DestroyWindow(window) };
            }
            _ => {}
        },
        WM_DESTROY => {
            WINDOW.store(0, Ordering::Relaxed);
            TRAY.with_borrow(|tray| {
                if let Some(tray) = tray
                    && let Some(icon) = tray.icon
                {
                    // SAFETY: as in refresh.
                    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(window, icon, "")) };
                }
            });
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
        }
        _ => {
            let (taskbar_created, reload, recording, enabled, panel_closed, lock_preview) = TRAY
                .with_borrow(|t| {
                    t.as_ref().map_or((0, 0, 0, 0, 0, 0), |t| {
                        (
                            t.taskbar_created,
                            t.reload,
                            t.recording,
                            t.enabled,
                            t.panel_closed,
                            t.lock_preview,
                        )
                    })
                });
            if msg != 0 && msg == taskbar_created {
                TRAY.with_borrow_mut(|t| {
                    if let Some(t) = t {
                        t.added = false;
                        t.shown = None;
                    }
                });
                refresh(window);
            } else if msg != 0 && msg == reload {
                send_event(TrayEvent::Reload);
                refresh(window);
            } else if msg != 0 && msg == recording {
                send_event(TrayEvent::Recording(wparam.0 != 0));
            } else if msg != 0 && msg == enabled {
                if wparam.0 != 0 {
                    hook::set_enabled(wparam.0 == 2);
                    refresh(window);
                }
                return LRESULT(1 + isize::from(hook::enabled()));
            } else if msg != 0 && msg == lock_preview {
                super::overlay::preview();
            } else if msg != 0 && msg == panel_closed {
                // SAFETY: no arguments.
                let now = unsafe { GetTickCount64() };
                TRAY.with_borrow_mut(|t| {
                    if let Some(t) = t {
                        t.panel_closed_at = now;
                    }
                });
            } else {
                // SAFETY: default handling of every other message.
                return unsafe { DefWindowProcW(window, msg, wparam, lparam) };
            }
        }
    }
    LRESULT(0)
}

/// Shows the tray icon and runs the message loop until the user picks Exit. `on_event` runs on
/// this thread.
pub fn run(menu: TrayMenu, on_event: Rc<dyn Fn(TrayEvent)>) {
    // SAFETY: the window class, window, hook and icons are created and used on this thread.
    unsafe {
        // Sharp icons at every display scale (before any window exists).
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            log::error!("tray window class could not be registered");
            return;
        }
        TRAY.set(Some(Tray {
            menu,
            on_event,
            icon: None,
            shown: None,
            layout: None,
            added: false,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            reload: RegisterWindowMessageW(RELOAD),
            recording: RegisterWindowMessageW(RECORDING),
            enabled: RegisterWindowMessageW(ENABLED),
            panel_closed: RegisterWindowMessageW(PANEL_CLOSED),
            lock_preview: RegisterWindowMessageW(LOCK_PREVIEW),
            panel_closed_at: 0,
        }));
        // Never shown: it only receives the tray icon's messages.
        let Ok(window) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Keyboard Gobloon tray"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        ) else {
            log::error!("tray window could not be created");
            return;
        };
        accept_messages(window);
        WINDOW.store(window.0 as usize, Ordering::Relaxed);
        let foreground = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        refresh(window);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !foreground.is_invalid() {
            let _ = UnhookWinEvent(foreground);
        }
        TRAY.with_borrow_mut(|t| {
            if let Some(icon) = t.as_mut().and_then(|t| t.icon.take()) {
                let _ = DestroyIcon(icon);
            }
        });
        TRAY.set(None);
    }
}
