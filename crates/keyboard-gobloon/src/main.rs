// Release builds run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod logfile;
mod packs;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{PoisonError, RwLock};
use std::time::{Duration, Instant};

use gob_i18n::I18n;
use kbg_core::{Command, Engine, Input, Layouts, Modes};
use kbg_platform::{AdminCopy, AdminStep, SystemLayouts, TrayEvent, TrayMenu};
use kbg_settings::{Exclusions, Hotkeys, PasteAs, Settings, Words};

pub const APP_NAME: &str = "Keyboard Gobloon";
/// Set by build.rs: CI's release version, else git describe, else the crate version.
pub const VERSION: &str = env!("KEYBOARD_GOBLOON_VERSION");

pub const LANGUAGES: [(&str, &str); 2] = [
    ("en", include_str!("../../../lang/en.ftl")),
    ("ru", include_str!("../../../lang/ru.ftl")),
];

/// The settings panel next to this exe; its window title is the product name.
const SETTINGS_EXE: &str = "KeyboardGobloonSettings.exe";
/// Records speech and types it: also next to this exe.
const VOICE_EXE: &str = "KeyboardGobloonVoice.exe";

/// Room for bursts of keys while the engine thread is busy typing a conversion.
const INPUT_QUEUE: usize = 256;

/// Bumped when the engine thread must load the language packs and the user's words again (start,
/// settings saved).
static DETECTOR: AtomicU32 = AtomicU32::new(0);
/// What the engine does as words end: [`AUTO_SWITCH`] and the bits after it.
static MODES: AtomicU8 = AtomicU8::new(0);
const AUTO_SWITCH: u8 = 1;
const FIX_TYPOS: u8 = 2;
const FIX_CASE: u8 = 4;
/// The language packs are needed; else none is loaded.
const PACKS: u8 = 8;
const CAPITALS: u8 = 16;

/// The user's own words and replacements.
static WORDS: RwLock<Option<Words>> = RwLock::new(None);

/// Where words are not fixed by themselves; read only when one is about to be.
static EXCLUSIONS: RwLock<Option<Exclusions>> = RwLock::new(None);

fn set_exclusions(settings: &Settings) {
    let mut exclusions = EXCLUSIONS.write().unwrap_or_else(PoisonError::into_inner);
    *exclusions = Some(settings.exclusions.clone());
}

/// Whether the program in front is one where words stay as typed.
fn excluded() -> bool {
    let exclusions = EXCLUSIONS.read().unwrap_or_else(PoisonError::into_inner);
    exclusions.as_ref().is_some_and(|e| {
        let app = kbg_platform::front_app();
        e.covers(&app.exe, app.full_screen)
    })
}

fn want_detector(settings: &Settings) {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let modes = (if settings.auto_switch { AUTO_SWITCH } else { 0 })
        | (if settings.fix_typos { FIX_TYPOS } else { 0 })
        | (if settings.fix_case { FIX_CASE } else { 0 })
        | (if settings.capitals { CAPITALS } else { 0 });
    // Packs also for the typo hotkey alone.
    let packs = modes != 0 || settings.hotkeys.fix_typo.is_some();
    MODES.store(modes | if packs { PACKS } else { 0 }, Ordering::Relaxed);
    *WORDS.write().unwrap_or_else(PoisonError::into_inner) = Some(settings.words.clone());
    // Last, and seen with everything above.
    DETECTOR.store(NEXT.fetch_add(1, Ordering::Relaxed), Ordering::Release);
}

/// Folder of settings and the log (a portable copy keeps them next to the exe).
pub fn data_dir() -> Option<&'static Path> {
    kbg_settings::data_dir(kbg_platform::default_data_dir)
}

fn load_settings() -> Settings {
    data_dir().map(Settings::load).unwrap_or_default()
}

/// The lines of a language file this process shows: parsed whole, both files take 0.5 MB.
fn tray_lines(source: &str) -> String {
    source
        .lines()
        .filter(|line| line.starts_with("tray-"))
        .flat_map(|line| [line, "\n"])
        .collect()
}

/// The texts of the tray's menu; dropped once it has them.
fn i18n(settings: &Settings) -> I18n {
    let lang_dir = kbg_settings::home_dir().map(|dir| dir.join("lang"));
    let sources = LANGUAGES.map(|(code, source)| (code, tray_lines(source)));
    let sources = sources.each_ref().map(|(code, lines)| (*code, &**lines));
    let mut i18n = I18n::new(&sources, lang_dir.as_deref());
    let code = Some(settings.language.clone())
        .filter(|c| !c.is_empty())
        .or_else(kbg_platform::user_language);
    if let Some(code) = code {
        i18n.set_language(&code);
    }
    i18n
}

fn tray_menu(i18n: &I18n, settings: &Settings) -> TrayMenu {
    TrayMenu {
        tooltip: APP_NAME.into(),
        enabled: i18n.tr("tray-enabled"),
        settings: i18n.tr("tray-settings"),
        exit: i18n.tr("tray-exit"),
        icon: settings.tray_icon,
        accent: settings.accent,
    }
}

/// The Caps Lock / Num Lock overlay as the settings say.
fn set_lock_overlay(settings: &Settings) {
    kbg_platform::set_lock_overlay(settings.lock_overlay, settings.lock_overlay_corner);
}

/// Whether this is the only running copy. `--wait-pid <pid>` (an update restarted the app):
/// waits first, at most 15 s, for the copy it replaces to exit.
fn claim_instance() -> bool {
    const WAIT: Duration = Duration::from_secs(15);
    let args: Vec<String> = std::env::args().collect();
    if let Some(pid) = args
        .iter()
        .position(|a| a == "--wait-pid")
        .and_then(|i| args.get(i + 1))
        .and_then(|p| p.parse::<u32>().ok())
    {
        let start = Instant::now();
        kbg_platform::wait_for_process(pid, WAIT);
        // One with administrator rights may not be waited for: its mutex shows when it is gone.
        while start.elapsed() < WAIT {
            if kbg_platform::claim_instance() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    kbg_platform::claim_instance()
}

/// Starts the administrator copy instead of this one when the user switched that on; true when it
/// runs. After an update Windows asks for the new version's copy first.
fn hand_over() -> bool {
    let Some(home) = kbg_settings::home_dir() else {
        return false;
    };
    if kbg_settings::admin_copy_dir().is_some() {
        return false;
    }
    let copy = kbg_platform::admin_copy(home);
    if copy == AdminCopy::None {
        return false;
    }
    // The copy must find the place free.
    kbg_platform::release_instance();
    let started = match copy {
        AdminCopy::Current => kbg_platform::start_admin_copy(),
        // Starts it, too. Refused: this copy runs, without administrator rights.
        _ => kbg_platform::run_admin_step(AdminStep::On, home),
    };
    let start = Instant::now();
    while started && start.elapsed() < Duration::from_secs(5) {
        if kbg_platform::instance_running() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // It did not come: this copy goes on, unless another one runs by now.
    !kbg_platform::claim_instance()
}

/// Starts the settings panel with `args`.
fn start_panel(args: &[String]) {
    start_program(SETTINGS_EXE, args);
}

/// Starts a program of the app's folder with `args`.
fn start_program(name: &str, args: &[String]) {
    let Some(exe) = kbg_settings::home_dir().map(|dir| dir.join(name)) else {
        return;
    };
    kbg_platform::allow_foreground();
    // Never with administrator rights: any program of the user can change that exe.
    let started = if kbg_settings::admin_copy_dir().is_some() {
        kbg_platform::start_as_user(&exe, args)
    } else {
        let start = std::process::Command::new(&exe).args(args).spawn();
        start.map(drop).map_err(|e| e.to_string())
    };
    log::debug!("{name} started: {}", started.is_ok());
    if let Err(e) = started {
        log::error!("{} could not be started: {e}", exe.display());
    }
}

/// A click on the tray icon: the panel opens next to it (`x`, `y`), or closes when it is open.
fn toggle_panel(x: i32, y: i32) {
    if !kbg_platform::close_window(APP_NAME) {
        start_panel(&["--at".into(), format!("{x},{y}")]);
    }
}

/// "Settings…" in the menu: the panel opens, or comes to the front.
fn open_settings() {
    if !kbg_platform::focus_window(APP_NAME) {
        start_panel(&[]);
    }
}

/// Runs the engine on the hooks' input until the hooks stop.
fn run_engine(rx: Receiver<Input>) {
    let layouts = SystemLayouts;
    let mut engine = Engine::new();
    let mut transliterator = kbg_core::Transliterator::default();
    let mut loaded = 0;
    let mut load_packs = |engine: &mut Engine| {
        let wanted = DETECTOR.load(Ordering::Acquire);
        if wanted != loaded {
            loaded = wanted;
            // Unmaps the old packs first: unpacking a new version replaces their files.
            engine.set_detector(None);
            let words = WORDS.read().unwrap_or_else(PoisonError::into_inner).clone();
            let words = words.unwrap_or_default();
            engine.set_replacements(&words.replace);
            let detector = (MODES.load(Ordering::Relaxed) & PACKS != 0)
                .then(|| packs::detector(&layouts.installed()))
                .flatten()
                .map(|mut detector| {
                    detector.set_own_words(words.own.iter().map(String::as_str));
                    detector
                });
            engine.set_detector(detector);
        }
    };
    // Before the first key: unpacking takes a moment, and a word judged late would be retyped
    // over what was typed since.
    load_packs(&mut engine);
    // Made for the first fix (some 10 ms): it takes 1 MB that Windows never gives back.
    let mut passwords = None;
    // Came in while a password check waited; handled next.
    let mut waiting = None;
    while let Some(input) = waiting.take().or_else(|| rx.recv().ok()) {
        let input = input.sorted(&layouts);
        if matches!(input, Input::Action(_)) {
            kbg_platform::mask_modifiers();
        }
        load_packs(&mut engine);
        let modes = MODES.load(Ordering::Relaxed);
        engine.set_modes(Modes {
            auto_switch: modes & AUTO_SWITCH != 0,
            fix_typos: modes & FIX_TYPOS != 0,
            fix_case: modes & FIX_CASE != 0,
            capitals: modes & CAPITALS != 0,
        });
        let commands = engine.handle(input, &layouts);
        // A fix nobody asked for (a hotkey is asked for) never touches an excluded program or a
        // password. Nor is it typed when the user went on during the check: it would erase the
        // new keys.
        if input == Input::Space && !commands.is_empty() {
            let hands_off = excluded()
                || passwords
                    .get_or_insert_with(kbg_platform::PasswordFields::new)
                    .focused();
            waiting = rx.try_recv().ok();
            if hands_off || waiting.is_some() {
                engine.keep_typed(&layouts);
                continue;
            }
        }
        for command in commands {
            match command {
                Command::Replace { erase, text } => kbg_platform::replace(erase, &text),
                Command::SwitchLayout(layout) => kbg_platform::switch_layout(layout),
                Command::CapsLockOff => kbg_platform::caps_lock_off(),
                Command::ConvertSelection => {
                    let mut target = None;
                    kbg_platform::transform_selection(|text| {
                        let (converted, layout) = kbg_core::convert_text(text, &layouts)?;
                        target = Some(layout);
                        Some(converted)
                    });
                    // Keep typing in the language the text is in now.
                    if let Some(layout) = target {
                        kbg_platform::switch_layout(layout);
                    }
                }
                // Plain text right here; the others need converters this process does not
                // carry: the panel's exe does them without a window.
                Command::Paste(PasteAs::Plain) => kbg_platform::paste_plain(),
                Command::Paste(how) => start_panel(&["--paste".into(), how.id().into()]),
                // The popup and the model run in the panel's exe.
                Command::EditText => start_panel(&["--edit".into()]),
                Command::OptimizePrompt => start_panel(&["--edit".into(), "prompt".into()]),
                Command::Translate => start_panel(&["--edit".into(), "translate".into()]),
                Command::ScreenText => start_panel(&["--screen-text".into()]),
                Command::VoiceInput => start_program(VOICE_EXE, &[]),
                Command::Resend(event) => kbg_platform::resend(event),
                Command::ChangeCase => kbg_platform::transform_selection(|text| {
                    let changed = kbg_core::cycle_case(text);
                    (changed != text).then_some(changed)
                }),
                Command::Transliterate => {
                    kbg_platform::transform_selection(|text| transliterator.turn(text));
                }
            }
        }
        kbg_platform::notify_input();
    }
}

fn main() {
    if let Some(step) = AdminStep::asked() {
        logfile::init();
        let done = kbg_settings::home_dir().is_some_and(|h| kbg_platform::run_admin_step(step, h));
        std::process::exit(i32::from(!done));
    }
    if !claim_instance() {
        return;
    }
    logfile::init();
    if hand_over() {
        return;
    }
    let settings = load_settings();
    logfile::set_debug(settings.debug_log);
    // The panel's exe looks for a new version without a window: no HTTP client in this process.
    if settings.check_updates && !cfg!(debug_assertions) {
        start_panel(&["--update".into()]);
    }
    kbg_platform::set_hotkeys(&settings.hotkeys, settings.long_press_ms);
    set_exclusions(&settings);
    want_detector(&settings);
    let menu = tray_menu(&i18n(&settings), &settings);
    set_lock_overlay(&settings);
    kbg_platform::set_program_layouts(settings.layout_per_program);
    kbg_platform::set_language_mark(settings.language_mark);
    let (tx, rx) = sync_channel(INPUT_QUEUE);
    let Some(hook) = kbg_platform::start_input(tx) else {
        log::error!("no keyboard input: exiting");
        return;
    };
    let engine = std::thread::Builder::new()
        .name("kbg-engine".into())
        .spawn(move || run_engine(rx));
    let settings = Rc::new(RefCell::new(settings));
    let on_event = move |event| match event {
        TrayEvent::OpenPanel { x, y } => toggle_panel(x, y),
        TrayEvent::OpenSettings => open_settings(),
        TrayEvent::Reload => {
            let new = load_settings();
            logfile::set_debug(new.debug_log);
            kbg_platform::set_hotkeys(&new.hotkeys, new.long_press_ms);
            set_exclusions(&new);
            // Also picks up layouts added in Windows since.
            want_detector(&new);
            kbg_platform::set_tray_menu(tray_menu(&i18n(&new), &new));
            set_lock_overlay(&new);
            kbg_platform::set_program_layouts(new.layout_per_program);
            kbg_platform::set_language_mark(new.language_mark);
            log::info!("settings reloaded");
            *settings.borrow_mut() = new;
        }
        // No hotkeys while the settings window records one: its keys must reach it.
        TrayEvent::Recording(on) => {
            let settings = settings.borrow();
            let hotkeys = if on {
                &Hotkeys::NONE
            } else {
                &settings.hotkeys
            };
            kbg_platform::set_hotkeys(hotkeys, settings.long_press_ms);
        }
    };
    kbg_platform::run_tray(menu, Rc::new(on_event));
    // Removing the hooks closes the channel, which ends the engine thread.
    drop(hook);
    if let Ok(engine) = engine {
        let _ = engine.join();
    }
    log::info!("exited");
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_language_has_every_key() {
        assert_eq!(gob_i18n::check_complete(&super::LANGUAGES), Ok(()));
    }

    #[test]
    fn languages_load() {
        let settings = |code: &str| kbg_settings::Settings {
            language: code.into(),
            ..Default::default()
        };
        let menu = |code| super::tray_menu(&super::i18n(&settings(code)), &settings(code));
        assert_eq!(menu("ru").exit, "Выход");
        // Every text of the menu is among the lines kept.
        for menu in [menu("en"), menu("ru")] {
            for text in [menu.enabled, menu.settings, menu.exit] {
                assert!(!text.starts_with("tray-"), "{text}");
            }
        }
    }
}
