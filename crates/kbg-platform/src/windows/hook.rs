//! Keyboard and mouse input through low-level hooks on their own thread.
//!
//! The hook procedures only sort the event into an [`Input`] and hand it to the engine thread
//! through a bounded channel: Windows drops a hook that is slow to return. Keys still reach
//! the other programs, except the hotkeys we act on. Injected events are never typed input: ours
//! are ignored, a key from another program (a remapper, a text expander) ends the word, because
//! what it did to the text is not known.
//!
//! Windows also removes a hook silently when it is slow once too often. A watchdog on the hook
//! thread compares the system's last input time with the last event the hooks saw and installs
//! them again when they fell silent.
//!
//! Keys may have two hotkeys, a short and a long press. The short one then runs when they are let
//! go (or another key or click follows), the long one from a one-shot timer. Keys with a long press
//! only still do what they always do when pressed, once: nothing is typed late.
//!
//! A key that ends such a wait must not overtake the short press: the fix would erase it. It is kept
//! back, goes through the engine's queue ([`Input::Resend`]) and is pressed again from there, and so
//! are the keys after it until it came back.

use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::thread::JoinHandle;
use std::time::Instant;

use kbg_core::{Input, Key, KeyEvent, Stroke, Timings};
use kbg_settings::{Action, Hotkey, Hotkeys};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY, VK_BACK,
    VK_CAPITAL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_NUMLOCK, VK_RCONTROL, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, HC_ACTION, HHOOK,
    KBDLLHOOKSTRUCT, KillTimer, LLKHF_EXTENDED, LLKHF_INJECTED, MSG, MSLLHOOKSTRUCT,
    PostThreadMessageW, SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_TIMER,
    WM_XBUTTONDOWN,
};

/// How often the watchdog looks: one wake-up per 30 s costs nothing measurable.
const WATCHDOG_MS: u32 = 30_000;
/// Input the hooks did not see for this long means they were removed.
const SILENT_MS: u32 = 2_000;
/// After this long without a key event, a modifier may have been released where no hook sees it
/// (Win+L and the lock screen, Ctrl+Alt+Del, a UAC prompt), or Caps Lock switched there or by
/// another program: both are checked again.
const RECHECK_MS: u32 = 1_000;
/// A held key repeats sooner than this, at the slowest keyboard setting too.
const FORGET_MS: u32 = 2_000;

const SHIFT_L: u8 = 1;
const SHIFT_R: u8 = 2;
const CTRL_L: u8 = 4;
const CTRL_R: u8 = 8;
const ALT_L: u8 = 16;
/// Right Alt: AltGr on layouts that have it.
const ALT_R: u8 = 32;
const WIN_L: u8 = 64;
const WIN_R: u8 = 128;
/// Held with a key, these make it a shortcut rather than typing.
const SHORTCUT: u8 = CTRL_L | CTRL_R | ALT_L | WIN_L | WIN_R;

/// Scan code of the left Ctrl press Windows sends ahead of AltGr.
const ALTGR_FAKE_CTRL: u32 = 0x21D;

/// Hotkeys from the settings: set by the app on any thread, read by the hook procedure.
static HOTKEYS: Mutex<Vec<(Hotkey, Action)>> = Mutex::new(Vec::new());
/// How long the keys of a long press are held.
static LONG_PRESS_MS: AtomicU32 = AtomicU32::new(3000);
/// Speech is recorded from the press on; keys held at least this long after that end it when they
/// are let go. Let go sooner, the next press ends it.
const TALK_MS: u32 = 1_000;
/// To the hook thread itself: a key with a long press was let go after `wParam` ms, for the log. The
/// hook procedure writes no file.
const WM_SHORT: u32 = WM_APP + 1;
/// To the hook thread itself: a hotkey with Alt or Win was swallowed ([`mask_modifiers`]).
///
/// [`mask_modifiers`]: super::inject::mask_modifiers
const WM_MASK: u32 = WM_APP + 2;
/// Keys kept back longer than this are not waited for: the keyboard never hangs on the engine.
const BACK_MS: u32 = 500;
/// The recording process has started by then.
const VOICE_START_MS: u32 = 3_000;
/// Off: every key passes by untouched, except the hotkey that turns Keyboard Gobloon on again.
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Takes the hotkeys from the settings (again after every change).
pub fn set_hotkeys(hotkeys: &Hotkeys, long_press_ms: u32) {
    LONG_PRESS_MS.store(long_press_ms, Ordering::Relaxed);
    let list = Action::ALL
        .into_iter()
        .filter_map(|a| hotkeys.get(a).map(|h| (h, a)))
        .collect();
    if let Ok(mut current) = HOTKEYS.lock() {
        *current = list;
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Turns Keyboard Gobloon on or off; the tray icon follows.
pub fn set_enabled(on: bool) {
    if !on {
        // Its hotkey rests now.
        super::voice::stop();
    }
    ENABLED.store(on, Ordering::Relaxed);
    super::tray::notify_input();
}

fn hotkey_action(matches: impl Fn(&Hotkey) -> bool) -> Option<Action> {
    let hotkeys = HOTKEYS.lock().ok()?;
    let bound = hotkeys.iter().find(|(h, _)| matches(h)).map(|&(_, a)| a);
    bound.filter(|&a| enabled() || a == Action::ToggleEnabled)
}

/// A key held down that may become a long press.
struct Hold {
    vk: VIRTUAL_KEY,
    long: Action,
    /// The same keys' short press.
    short: Option<Action>,
    /// The thread timer that ends the wait.
    timer: usize,
    /// When the wait started (tick count).
    since: u32,
}

/// A hotkey's key that is down.
#[derive(Clone, Copy)]
struct Down {
    vk: VIRTUAL_KEY,
    /// Its press reached the programs, so its release must.
    passed: bool,
}

/// Speech is being recorded since the press of `vk`.
#[derive(Clone, Copy)]
struct Talk {
    vk: VIRTUAL_KEY,
    since: u32,
}

struct State {
    tx: SyncSender<Input>,
    mods: u8,
    /// The layout has an AltGr and it went down: Windows sent the fake left Ctrl ahead of it.
    altgr: bool,
    caps: bool,
    /// Caps Lock is held: its auto-repeat does not toggle it again.
    caps_down: bool,
    /// The hotkey's key that is down: its auto-repeat is kept from the other programs, and its
    /// release when they did not get the press.
    down: Option<Down>,
    hold: Option<Hold>,
    talk: Option<Talk>,
    /// Key events kept back that have not come again yet, and the time of the first.
    back: u32,
    back_since: u32,
    /// A modifier pressed alone so far: released alone, it is a tap.
    tap: Option<VIRTUAL_KEY>,
    foreground: usize,
    /// Time stamp of the last event either hook saw, injected ones included (tick count).
    last_seen: u32,
    /// Time stamp of the last real key event (tick count).
    last_key: u32,
    /// How long the keyboard procedure takes for real keys; logged when the hooks stop.
    timings: Timings,
}

thread_local! {
    /// The hook procedures have no context argument; they run on the hook thread only.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn modifier(vk: VIRTUAL_KEY) -> Option<u8> {
    Some(match vk {
        VK_LSHIFT => SHIFT_L,
        VK_RSHIFT => SHIFT_R,
        VK_LCONTROL => CTRL_L,
        VK_RCONTROL => CTRL_R,
        VK_LMENU => ALT_L,
        VK_RMENU => ALT_R,
        VK_LWIN => WIN_L,
        VK_RWIN => WIN_R,
        _ => return None,
    })
}

/// The bits of the modifiers the system says are held now.
fn held_modifiers() -> u8 {
    [
        VK_LSHIFT,
        VK_RSHIFT,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ]
    .into_iter()
    // SAFETY: reads the key state only.
    .filter(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
    .filter_map(modifier)
    .fold(0, |mods, bit| mods | bit)
}

/// Caps Lock as the hook has it, for the engine's thread: `GetKeyState` there may be behind.
static CAPS: AtomicBool = AtomicBool::new(false);

pub(super) fn caps() -> bool {
    CAPS.load(Ordering::Relaxed)
}

/// Caps Lock's state as the system has it.
fn caps_on() -> bool {
    // SAFETY: reads the toggle state only.
    let state = unsafe { GetKeyState(VK_CAPITAL.0.into()) };
    state & 1 != 0
}

/// Keys that neither type nor move the caret: function, lock and media keys.
fn ignored(vk: VIRTUAL_KEY) -> bool {
    matches!(vk, VK_NUMLOCK | VK_SCROLL) || matches!(vk.0, 0x70..=0x87 | 0xA6..=0xB7)
}

fn key_of(info: &KBDLLHOOKSTRUCT) -> Key {
    Key {
        scan: (info.scanCode & 0xFF) as u16,
        extended: info.flags.0 & LLKHF_EXTENDED.0 != 0,
    }
}

impl State {
    /// False when it was dropped.
    fn send(&self, input: Input) -> bool {
        // A full queue means the engine thread is stuck; dropping input is better than
        // blocking every keyboard in the system.
        self.tx.try_send(input).is_ok()
    }

    /// Keeps a key back until the engine has done what came before it. False: it goes on as it is.
    fn keep_back(&mut self, info: &KBDLLHOOKSTRUCT, down: bool) -> bool {
        // Modifiers type nothing, and the system needs their state now.
        if modifier(VIRTUAL_KEY(info.vkCode as u16)).is_some() {
            return false;
        }
        if self.back == 0 {
            self.back_since = info.time;
        }
        let kept = self.send(Input::Resend(KeyEvent {
            vk: info.vkCode as u16,
            key: key_of(info),
            down,
        }));
        self.back += u32::from(kept);
        kept
    }

    /// Keys kept back are still on their way: this one waits behind them.
    fn waits(&mut self, info: &KBDLLHOOKSTRUCT, down: bool) -> bool {
        if self.back > 0 && info.time.wrapping_sub(self.back_since) > BACK_MS {
            self.back = 0;
        }
        self.back > 0 && self.keep_back(info, down)
    }

    /// Another window got the focus since the last key: the word belongs to the old one.
    fn check_focus(&mut self) {
        // SAFETY: no arguments, returns a handle value only.
        let foreground = unsafe { GetForegroundWindow() }.0 as usize;
        if foreground != self.foreground {
            self.foreground = foreground;
            self.send(Input::Break);
        }
    }

    fn set_caps(&mut self, on: bool) {
        self.caps = on;
        CAPS.store(on, Ordering::Relaxed);
    }

    /// The hotkeys' modifiers as held now (either side counts).
    fn hotkey(&self, vk: VIRTUAL_KEY) -> Hotkey {
        // The recorder sees AltGr as the two keys Windows makes of it.
        let altgr = self.altgr && self.mods & ALT_R != 0;
        Hotkey {
            ctrl: altgr || self.mods & (CTRL_L | CTRL_R) != 0,
            alt: self.mods & (ALT_L | ALT_R) != 0,
            shift: self.mods & (SHIFT_L | SHIFT_R) != 0,
            win: self.mods & (WIN_L | WIN_R) != 0,
            hold: false,
            key: vk.0,
        }
    }

    /// Starts waiting for the long press of `vk`.
    fn wait_long(&mut self, vk: VIRTUAL_KEY, long: Action, short: Option<Action>, now: u32) {
        self.forget_hold();
        // SAFETY: a one-shot timer of this thread, whose message loop handles it.
        let timer = unsafe { SetTimer(None, 0, LONG_PRESS_MS.load(Ordering::Relaxed), None) };
        self.hold = Some(Hold {
            vk,
            long,
            short,
            timer,
            since: now,
        });
    }

    /// The key is not held for a long press any more.
    fn forget_hold(&mut self) -> Option<Hold> {
        let hold = self.hold.take()?;
        // SAFETY: the timer made for it, on its thread.
        let _ = unsafe { KillTimer(None, hold.timer) };
        Some(hold)
    }

    /// It was a short press. True when it does something.
    fn settle(&mut self, now: u32) -> bool {
        let Some(hold) = self.forget_hold() else {
            return false;
        };
        let held = now.wrapping_sub(hold.since) as usize;
        // SAFETY: a message to this thread's own loop.
        let _ =
            unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_SHORT, WPARAM(held), LPARAM(0)) };
        if let Some(short) = hold.short {
            self.fire(short, hold.vk, now);
        }
        hold.short.is_some()
    }

    /// The timer `timer` went off: the keys were held long enough.
    fn long_press(&mut self, timer: usize, now: u32) {
        if self.hold.as_ref().is_none_or(|h| h.timer != timer) {
            // Posted before it was stopped.
            return;
        }
        if let Some(hold) = self.forget_hold() {
            log::debug!("long press: {:?}", hold.long);
            // A modifier: letting it go is no tap now.
            self.tap = None;
            if enabled() || hold.long == Action::ToggleEnabled {
                self.fire(hold.long, hold.vk, now);
            }
        }
    }

    /// Runs the action of the hotkey with the key `vk`: turning on and off and ending a recording
    /// happen here, the rest in the engine.
    fn fire(&mut self, action: Action, vk: VIRTUAL_KEY, now: u32) {
        if action == Action::VoiceInput {
            if self.stop_talk(now) {
                return;
            }
            super::voice::prepare();
            self.talk = Some(Talk { vk, since: now });
        }
        if action == Action::ToggleEnabled {
            set_enabled(!enabled());
            // For the engine only the end of the word.
            self.send(Input::Action(action));
            return;
        }
        self.check_focus();
        self.send(Input::Action(action));
    }

    /// Ends the recording, if there is one.
    fn stop_talk(&mut self, now: u32) -> bool {
        let starting = |t: Talk| now.wrapping_sub(t.since) < VOICE_START_MS;
        let on = self.talk.take().is_some_and(starting) || super::voice::recording();
        if on {
            super::voice::stop();
        }
        on
    }

    /// The key that started a recording was let go: the end of it, when it was held on.
    fn let_go(&mut self, vk: VIRTUAL_KEY, now: u32) {
        if self
            .talk
            .is_some_and(|t| t.vk == vk && now.wrapping_sub(t.since) >= TALK_MS)
        {
            // Whether or not the recording runs yet: one that starts late sees it, too.
            self.talk = None;
            super::voice::stop();
        }
    }

    /// Returns true when the key must not reach the other programs.
    fn key(&mut self, info: &KBDLLHOOKSTRUCT, down: bool) -> bool {
        let vk = VIRTUAL_KEY(info.vkCode as u16);
        let pause = info.time.wrapping_sub(self.last_key);
        // Longer than any auto-repeat: this is another press, and the release was not seen. (The
        // system never knew that the key was down.)
        if down && pause > FORGET_MS {
            self.down = None;
            self.forget_hold();
        }
        // Another key ends the wait for a long press, before that key counts. The left Ctrl that
        // Windows sends with every AltGr, its auto-repeat too, is not one.
        let fake = vk == VK_LCONTROL && info.scanCode == ALTGR_FAKE_CTRL;
        if down
            && !fake
            && self.hold.as_ref().is_some_and(|h| h.vk != vk)
            && self.settle(info.time)
            && self.keep_back(info, down)
        {
            return true;
        }
        if pause > RECHECK_MS {
            if self.mods != 0 {
                self.mods &= held_modifiers();
            }
            // SAFETY: reads the key state only.
            if unsafe { GetAsyncKeyState(i32::from(VK_CAPITAL.0)) } >= 0 {
                self.caps_down = false;
            }
            if !self.caps_down {
                self.set_caps(caps_on());
            }
        }
        self.last_key = info.time;
        if fake {
            self.altgr = down;
            return false;
        }
        if !down {
            // Switch keys act on release: the tray looks at the layout again.
            super::tray::notify_input();
            if matches!(vk, VK_CAPITAL | VK_NUMLOCK) {
                super::tray::notify_lock_key();
            }
        }
        if let Some(bit) = modifier(vk) {
            if down {
                // A tap is a modifier pressed and released with nothing else (auto-repeat of
                // the same key keeps it going).
                if self.mods & bit == 0 {
                    self.tap = (self.mods == 0).then_some(vk);
                    let long = |h: &Hotkey| h.hold && h.is_tap() && h.key == vk.0;
                    if self.tap.is_some()
                        && let Some(long) = hotkey_action(long)
                    {
                        if long == Action::VoiceInput && self.stop_talk(info.time) {
                            // The press that ended the recording is no tap.
                            self.tap = None;
                        } else {
                            self.wait_long(vk, long, None, info.time);
                        }
                    }
                }
                self.mods |= bit;
            } else {
                self.mods &= !bit;
                if self.hold.as_ref().is_some_and(|h| h.vk == vk) {
                    self.forget_hold();
                }
                self.let_go(vk, info.time);
                if self.tap.take() == Some(vk)
                    && let Some(action) = hotkey_action(|h| !h.hold && h.is_tap() && h.key == vk.0)
                {
                    self.fire(action, vk, info.time);
                }
            }
            return false;
        }
        self.tap = None;
        if !down {
            if vk == VK_CAPITAL {
                self.caps_down = false;
            }
            if self.hold.as_ref().is_some_and(|h| h.vk == vk) {
                self.settle(info.time);
            }
            self.let_go(vk, info.time);
            if let Some(held) = self.down.filter(|d| d.vk == vk) {
                self.down = None;
                return !held.passed;
            }
            return false;
        }
        if self.down.is_some_and(|d| d.vk == vk) {
            // Auto-repeat of a hotkey: kept from the programs, run once.
            return true;
        }
        let key = key_of(info);
        // AltGr types a character with it (`ć`, `€`, `@`): not the hotkey with Alt.
        let types = self.altgr && self.mods & ALT_R != 0 && key.is_text();
        let pressed = self.hotkey(vk);
        if !types {
            let short = hotkey_action(|h| *h == pressed && !h.is_tap());
            let long = pressed.held(true);
            let long = hotkey_action(|h| *h == long && !h.is_tap());
            let mut passed = false;
            match (long, short) {
                (None, None) => {}
                // The press that ends a recording needs no holding.
                (Some(Action::VoiceInput), _) if self.stop_talk(info.time) => {}
                (Some(long), _) => {
                    self.wait_long(vk, long, short, info.time);
                    passed = short.is_none();
                }
                (None, Some(short)) => self.fire(short, vk, info.time),
            }
            if long.is_some() || short.is_some() {
                self.down = Some(Down { vk, passed });
                if !passed {
                    // The engine does it for an action; this press may have none, or a late one.
                    if pressed.alt || pressed.win {
                        // SAFETY: a message to this thread's own loop.
                        let _ = unsafe {
                            PostThreadMessageW(GetCurrentThreadId(), WM_MASK, WPARAM(0), LPARAM(0))
                        };
                    }
                    return true;
                }
            }
        }
        // Followed while off too, so the state is right when turned on again.
        if vk == VK_CAPITAL {
            if !self.caps_down {
                self.set_caps(!self.caps);
                self.caps_down = true;
            }
            return false;
        }
        if !enabled() {
            return false;
        }
        if ignored(vk) {
            return false;
        }
        self.check_focus();
        let input = if self.mods & SHORTCUT != 0 {
            Input::Break
        } else if vk == VK_BACK {
            Input::Backspace
        } else if vk == VK_SPACE && self.mods & (SHIFT_L | SHIFT_R) == 0 {
            Input::Space
        } else if key.is_text() || vk == VK_SPACE {
            Input::Text(Stroke {
                key,
                shift: self.mods & (SHIFT_L | SHIFT_R) != 0,
                caps: self.caps,
                altgr: self.mods & ALT_R != 0,
            })
        } else {
            Input::Break
        };
        self.send(input);
        false
    }
}

unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let start = Instant::now();
        let swallow = STATE.with_borrow_mut(|s| {
            let Some(s) = s.as_mut() else { return false };
            s.last_seen = info.time;
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            // The user's own key, kept back before.
            let resent = info.dwExtraInfo == super::inject::RESENT;
            if resent {
                s.back = s.back.saturating_sub(1);
            } else if info.flags.0 & LLKHF_INJECTED.0 != 0 {
                let vk = VIRTUAL_KEY(info.vkCode as u16);
                let ours = info.dwExtraInfo == super::inject::MARK;
                if down && !ours && modifier(vk).is_none() && !ignored(vk) {
                    s.send(Input::Break);
                }
                // Our Caps Lock press: followed like the user's, and shown.
                if ours && vk == VK_CAPITAL {
                    if down {
                        s.set_caps(!s.caps);
                    } else {
                        super::tray::notify_lock_key();
                    }
                }
                return false;
            }
            let swallow = !resent && s.waits(info, down) || s.key(info, down);
            s.timings.record(start.elapsed().as_nanos() as u64);
            swallow
        });
        if swallow {
            return LRESULT(1);
        }
    }
    // SAFETY: passing the event on is always allowed.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_MOUSE_LL with HC_ACTION, lparam points to an MSLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        // A click may move the caret. Moves and the wheel only update the time stamp, but Ctrl
        // and the wheel (zoom) is not a tap of Ctrl.
        let click = matches!(
            wparam.0 as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        );
        STATE.with_borrow_mut(|s| {
            if let Some(s) = s {
                s.last_seen = info.time;
                if matches!(wparam.0 as u32, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
                    s.tap = None;
                    if s.hold.as_ref().is_some_and(|h| modifier(h.vk).is_some()) {
                        s.forget_hold();
                    }
                }
                if click {
                    // A short press would work where the click puts the caret, not where it was.
                    s.forget_hold();
                    s.tap = None;
                    s.send(Input::Break);
                    super::tray::notify_input();
                }
            }
        });
    }
    // SAFETY: passing the event on is always allowed.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The running hooks; dropping it removes them and closes the input channel.
pub struct InputHook {
    thread: Option<JoinHandle<()>>,
    thread_id: u32,
}

/// Both hooks, installed on the calling thread.
struct Hooks {
    keyboard: HHOOK,
    mouse: Option<HHOOK>,
}

impl Hooks {
    fn install(module: Option<HINSTANCE>) -> Option<Self> {
        // SAFETY: the procedures are valid for the life of the process; the thread that
        // installs them runs a message loop.
        unsafe {
            let Ok(keyboard) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0) else {
                log::error!("keyboard hook could not be installed");
                return None;
            };
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0).ok();
            if mouse.is_none() {
                log::warn!("mouse hook could not be installed: clicks don't end the word");
            }
            Some(Self { keyboard, mouse })
        }
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: our own hooks, removed on the thread that installed them. Removing one that
        // Windows already dropped only fails.
        unsafe {
            let _ = UnhookWindowsHookEx(self.keyboard);
            if let Some(mouse) = self.mouse {
                let _ = UnhookWindowsHookEx(mouse);
            }
        }
    }
}

/// True when the system had input the hooks never saw.
fn hooks_silent() -> bool {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the struct is initialized with its size.
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return false;
    }
    STATE.with_borrow_mut(|s| {
        let Some(s) = s.as_mut() else { return false };
        // Tick counts wrap after 49 days: compare the difference, not the values.
        let silent = info.dwTime.wrapping_sub(s.last_seen) as i32 > SILENT_MS as i32;
        if silent {
            s.last_seen = info.dwTime;
        }
        silent
    })
}

/// Installs the hooks on a new thread; `None` when Windows refuses the keyboard hook.
pub fn start(tx: SyncSender<Input>) -> Option<InputHook> {
    let (ready_tx, ready_rx) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("kbg-hook".into())
        .spawn(move || {
            let caps = caps_on();
            CAPS.store(caps, Ordering::Relaxed);
            STATE.set(Some(State {
                tx,
                mods: 0,
                altgr: false,
                caps,
                caps_down: false,
                down: None,
                hold: None,
                talk: None,
                back: 0,
                back_since: 0,
                tap: None,
                foreground: 0,
                last_seen: 0,
                last_key: 0,
                timings: Timings::default(),
            }));
            // SAFETY: plain module and thread queries.
            let (module, thread_id) = unsafe {
                (
                    GetModuleHandleW(None).ok().map(Into::into),
                    GetCurrentThreadId(),
                )
            };
            let mut hooks = Hooks::install(module);
            if hooks.is_none() {
                let _ = ready_tx.send(None);
                return;
            }
            // The watchdog's first look starts from now.
            let _ = hooks_silent();
            let _ = ready_tx.send(Some(thread_id));
            // SAFETY: the timer and the message loop belong to this thread.
            unsafe {
                let timer = SetTimer(None, 0, WATCHDOG_MS, None);
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_SHORT && msg.hwnd.is_invalid() {
                        log::debug!("no long press: ended after {} ms", msg.wParam.0);
                        continue;
                    }
                    if msg.message == WM_MASK && msg.hwnd.is_invalid() {
                        super::inject::mask_modifiers();
                        continue;
                    }
                    if msg.message == WM_TIMER && msg.hwnd.is_invalid() && msg.wParam.0 != timer {
                        STATE.with_borrow_mut(|s| {
                            if let Some(s) = s {
                                s.long_press(msg.wParam.0, msg.time);
                            }
                        });
                        continue;
                    }
                    if msg.message == WM_TIMER && msg.hwnd.is_invalid() {
                        if hooks.is_none() || hooks_silent() {
                            // Also after typing on the lock screen or a UAC prompt, which
                            // no hook sees: installing again is harmless then.
                            log::info!("hooks saw no input for a while: installing them again");
                            drop(hooks.take());
                            // Refused: tried again at the next look.
                            hooks = Hooks::install(module);
                        }
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = KillTimer(None, timer);
            }
            STATE.with_borrow(|s| {
                if let Some(s) = s {
                    log::info!("keyboard hook: {}", s.timings.summary());
                }
            });
            // Drops the sender: the engine thread ends.
            STATE.set(None);
        })
        .ok()?;
    match ready_rx.recv() {
        Ok(Some(thread_id)) => Some(InputHook {
            thread: Some(thread),
            thread_id,
        }),
        _ => {
            let _ = thread.join();
            None
        }
    }
}

impl Drop for InputHook {
    fn drop(&mut self) {
        // SAFETY: posting WM_QUIT ends the hook thread's message loop.
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::voice::alone;
    use super::*;

    fn state(tx: SyncSender<Input>) -> State {
        State {
            tx,
            mods: 0,
            altgr: false,
            caps: false,
            caps_down: false,
            down: None,
            hold: None,
            talk: None,
            back: 0,
            back_since: 0,
            tap: None,
            foreground: 0,
            last_seen: 0,
            last_key: 0,
            timings: Timings::default(),
        }
    }

    /// Windows drops slow hooks: the roadmap allows 50 µs. CI runs it.
    #[test]
    #[ignore = "needs an optimized build"]
    fn speed_of_the_hook() {
        let (tx, rx) = mpsc::sync_channel(1024);
        let mut state = state(tx);
        let mut times = Vec::new();
        for i in 0..20_000 {
            // The letters' row, Q to P.
            let info = KBDLLHOOKSTRUCT {
                vkCode: [0x51, 0x57, 0x45, 0x52, 0x54][i % 5],
                scanCode: 0x10 + (i % 5) as u32,
                ..Default::default()
            };
            for down in [true, false] {
                let start = std::time::Instant::now();
                state.key(&info, down);
                times.push(start.elapsed());
            }
            while rx.try_recv().is_ok() {}
        }
        times.sort();
        let p99 = times[times.len() * 99 / 100];
        println!("the hook {p99:?} (99 of 100 are faster)");
        assert!(p99 < std::time::Duration::from_micros(50), "{p99:?}");
    }

    #[test]
    fn a_long_press_and_a_short_one_on_the_same_keys() {
        const PAUSE: u16 = 0x13;
        const K: u16 = 0x4B;
        const X: u16 = 0x58;
        let _one = alone();
        let ctrl = VK_RCONTROL.0;
        set_hotkeys(
            &Hotkeys {
                convert_last: Some(Hotkey::key(PAUSE)),
                screen_text: Some(Hotkey::key(PAUSE).held(true)),
                translate: Some(Hotkey::key(K).held(true)),
                switch_layout: Some(Hotkey::key(ctrl)),
                edit_text: Some(Hotkey::key(ctrl).held(true)),
                ..Hotkeys::NONE
            },
            3000,
        );
        let (tx, rx) = mpsc::sync_channel(64);
        let mut state = state(tx);
        let key = |state: &mut State, vk: u16, down: bool, time: u32| {
            let info = KBDLLHOOKSTRUCT {
                vkCode: vk.into(),
                scanCode: if vk == X { 0x2D } else { 0x25 },
                time,
                ..Default::default()
            };
            state.key(&info, down)
        };
        let hold = |state: &mut State, now| {
            let timer = state.hold.as_ref().expect("waiting").timer;
            state.long_press(timer, now);
        };
        let actions = || -> Vec<Action> {
            let action = |i| match i {
                Input::Action(a) => Some(a),
                _ => None,
            };
            rx.try_iter().filter_map(action).collect()
        };
        // Short: at the release, and nothing reaches the programs.
        assert!(key(&mut state, PAUSE, true, 0));
        assert_eq!(actions(), []);
        assert!(key(&mut state, PAUSE, false, 90));
        assert_eq!(actions(), [Action::ConvertLast]);
        // Long: from the timer, the release does nothing.
        assert!(key(&mut state, PAUSE, true, 200));
        assert!(key(&mut state, PAUSE, true, 700), "auto-repeat");
        hold(&mut state, 3200);
        assert_eq!(actions(), [Action::ScreenText]);
        assert!(key(&mut state, PAUSE, false, 3300));
        assert_eq!(actions(), []);
        // The next key comes before the release: the short press goes first.
        key(&mut state, PAUSE, true, 4000);
        assert!(key(&mut state, X, true, 4050), "kept back behind it");
        let order: Vec<_> = rx.try_iter().filter(|i| *i != Input::Break).collect();
        assert!(matches!(
            order[..],
            [
                Input::Action(Action::ConvertLast),
                Input::Resend(KeyEvent {
                    vk: X,
                    down: true,
                    ..
                })
            ]
        ));
        // The keys after it wait too, but never long.
        let info = |vk: u16, time| KBDLLHOOKSTRUCT {
            vkCode: vk.into(),
            time,
            ..Default::default()
        };
        assert!(state.waits(&info(X, 4060), false));
        assert!(!state.waits(&info(VK_LSHIFT.0, 4070), true), "a modifier");
        assert_eq!(state.back, 2);
        assert!(!state.waits(&info(X, 4600), true));
        assert_eq!(state.back, 0);
        rx.try_iter().for_each(drop);
        // It came back.
        assert!(!key(&mut state, X, true, 4090));
        assert!(rx.try_iter().any(|i| matches!(i, Input::Text(_))));
        assert!(key(&mut state, PAUSE, false, 4100));
        key(&mut state, X, false, 4120);
        assert_eq!(actions(), []);
        // A letter with a long press only is still typed, once.
        assert!(!key(&mut state, K, true, 5000));
        assert!(key(&mut state, K, true, 5500), "no auto-repeat");
        assert!(!key(&mut state, K, false, 5600), "the release follows");
        assert!(rx.try_iter().any(|i| matches!(i, Input::Text(_))));
        assert!(!key(&mut state, K, true, 6000));
        hold(&mut state, 9000);
        assert_eq!(actions(), [Action::Translate]);
        assert!(!key(&mut state, K, false, 9100));
        // A modifier alone: a tap, or held.
        key(&mut state, ctrl, true, 10_000);
        key(&mut state, ctrl, false, 10_100);
        assert_eq!(actions(), [Action::SwitchLayout]);
        key(&mut state, ctrl, true, 10_200);
        hold(&mut state, 13_200);
        key(&mut state, ctrl, false, 13_300);
        assert_eq!(actions(), [Action::EditText]);
        // With another key it is a shortcut.
        key(&mut state, ctrl, true, 14_000);
        key(&mut state, X, true, 14_100);
        assert!(state.hold.is_none());
    }

    #[test]
    fn speech_ends_on_release_or_the_next_press() {
        const F9: u16 = 0x78;
        let _one = alone();
        let hotkeys = |hold| Hotkeys {
            voice_input: Some(Hotkey::key(F9).held(hold)),
            ..Hotkeys::NONE
        };
        set_hotkeys(&hotkeys(true), 3000);
        let (tx, rx) = mpsc::sync_channel(64);
        let mut state = state(tx);
        let key = |state: &mut State, down: bool, time: u32| {
            let info = KBDLLHOOKSTRUCT {
                vkCode: F9.into(),
                time,
                ..Default::default()
            };
            state.key(&info, down)
        };
        let starts = || {
            let start = |i: &Input| *i == Input::Action(Action::VoiceInput);
            rx.try_iter().filter(start).count()
        };
        // Held on while speaking.
        key(&mut state, true, 0);
        let timer = state.hold.as_ref().unwrap().timer;
        state.long_press(timer, 3000);
        assert_eq!(starts(), 1);
        key(&mut state, false, 7000);
        assert!(state.talk.is_none());
        // Though it does not run yet, 4 s after its start: it ends at once.
        let late = super::super::voice::Recording::start().unwrap();
        assert!(late.stopped());
        drop(late);
        // Let go at once: it goes on until the next press, which need not be long.
        key(&mut state, true, 10_000);
        let timer = state.hold.as_ref().unwrap().timer;
        state.long_press(timer, 13_000);
        key(&mut state, false, 13_300);
        assert!(state.talk.is_some());
        assert_eq!(starts(), 1);
        assert!(key(&mut state, true, 14_500));
        assert!(state.talk.is_none() && state.hold.is_none());
        key(&mut state, false, 14_600);
        assert_eq!(starts(), 0);
        // A modifier: the press that ends it is not also a tap.
        let ctrl = |state: &mut State, down: bool, time: u32| {
            let info = KBDLLHOOKSTRUCT {
                vkCode: VK_RCONTROL.0.into(),
                time,
                ..Default::default()
            };
            state.key(&info, down)
        };
        set_hotkeys(
            &Hotkeys {
                voice_input: Some(Hotkey::key(VK_RCONTROL.0).held(true)),
                switch_layout: Some(Hotkey::key(VK_RCONTROL.0)),
                ..Hotkeys::NONE
            },
            3000,
        );
        ctrl(&mut state, true, 15_000);
        let timer = state.hold.as_ref().unwrap().timer;
        state.long_press(timer, 18_000);
        ctrl(&mut state, false, 18_200);
        assert_eq!(starts(), 1);
        ctrl(&mut state, true, 19_000);
        ctrl(&mut state, false, 19_100);
        assert!(state.talk.is_none());
        assert!(!rx.try_iter().any(|i| matches!(i, Input::Action(_))));
        // As a short press.
        set_hotkeys(&hotkeys(false), 3000);
        key(&mut state, true, 20_000);
        assert_eq!(starts(), 1);
        key(&mut state, false, 20_100);
        assert!(state.talk.is_some());
        key(&mut state, true, 21_000);
        assert!(state.talk.is_none());
        assert_eq!(starts(), 0);
    }

    /// Presses an unassigned key, which types nothing in any window.
    #[test]
    #[ignore = "installs the keyboard hook"]
    fn a_key_kept_back_comes_again_as_typed() {
        let _one = alone();
        set_hotkeys(&Hotkeys::NONE, 3000);
        let (tx, rx) = mpsc::sync_channel(64);
        let hook = start(tx).unwrap();
        let wait = std::time::Duration::from_millis(300);
        super::super::inject::resend(KeyEvent {
            vk: 0xE8,
            key: Key {
                scan: 0,
                extended: false,
            },
            down: true,
        });
        super::super::inject::resend(KeyEvent {
            vk: 0xE8,
            key: Key {
                scan: 0,
                extended: false,
            },
            down: false,
        });
        std::thread::sleep(wait);
        let seen = rx.try_iter().count();
        drop(hook);
        println!("inputs seen: {seen}");
        assert!(seen > 0);
        println!(
            "the window in front takes our keys: {}",
            super::super::admin::types_into_front()
        );
    }

    #[test]
    fn altgr_is_held_through_its_auto_repeat() {
        let _one = alone();
        let alt = VK_RMENU.0;
        set_hotkeys(
            &Hotkeys {
                edit_text: Some(Hotkey::key(alt).held(true)),
                ..Hotkeys::NONE
            },
            3000,
        );
        let (tx, _rx) = mpsc::sync_channel(16);
        let mut state = state(tx);
        for time in [0, 400, 430] {
            for (vk, scan) in [(VK_LCONTROL.0, ALTGR_FAKE_CTRL), (alt, 0x38)] {
                let info = KBDLLHOOKSTRUCT {
                    vkCode: vk.into(),
                    scanCode: scan,
                    time,
                    ..Default::default()
                };
                state.key(&info, true);
            }
        }
        assert!(state.hold.is_some());
    }

    #[test]
    fn altgr_types_its_letter_next_to_a_hotkey_with_alt() {
        const C: u32 = 0x43;
        const C_SCAN: u32 = 0x2E;
        let _one = alone();
        set_hotkeys(
            &Hotkeys {
                change_case: Some(Hotkey::key(C as u16).alt()),
                ..Hotkeys::NONE
            },
            3000,
        );
        let (tx, rx) = mpsc::sync_channel(16);
        let mut state = state(tx);
        let mut key = |vk: u32, scan: u32, down: bool| {
            let info = KBDLLHOOKSTRUCT {
                vkCode: vk,
                scanCode: scan,
                ..Default::default()
            };
            state.key(&info, down)
        };
        let (ctrl, alt) = (u32::from(VK_LCONTROL.0), u32::from(VK_RMENU.0));
        // AltGr+C, `ć` in Polish: the fake left Ctrl, then right Alt.
        key(ctrl, ALTGR_FAKE_CTRL, true);
        key(alt, 0x38, true);
        assert!(!key(C, C_SCAN, true), "the letter reaches the program");
        key(C, C_SCAN, false);
        key(ctrl, ALTGR_FAKE_CTRL, false);
        key(alt, 0x38, false);
        // Right Alt on a layout without AltGr is an Alt like the left one.
        key(alt, 0x38, true);
        assert!(key(C, C_SCAN, true), "the hotkey's key is kept");
        key(C, C_SCAN, false);
        key(alt, 0x38, false);
        // With a key that types nothing, AltGr is the Ctrl+Alt the recorder saved.
        const F9: u32 = 0x78;
        set_hotkeys(
            &Hotkeys {
                change_case: Some(Hotkey::key(F9 as u16).ctrl().alt()),
                ..Hotkeys::NONE
            },
            3000,
        );
        key(ctrl, ALTGR_FAKE_CTRL, true);
        key(alt, 0x38, true);
        assert!(key(F9, 0x43, true));
        let actions = rx.try_iter().filter(|i| matches!(i, Input::Action(_)));
        assert_eq!(actions.count(), 2);
    }
}
