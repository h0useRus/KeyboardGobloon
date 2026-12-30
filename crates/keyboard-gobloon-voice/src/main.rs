//! `KeyboardGobloonVoice.exe`: voice typing. The app starts it for its hotkey. It records the default
//! microphone until the app says stop, writes down what was said with a speech model on this computer,
//! in the language of the keyboard layout, and types it into the text field in front; without one the
//! text goes to the clipboard. The sound is only ever in memory. The panel downloads the models.

// Release builds run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod recognizer;

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gob_i18n::I18n;
use kbg_core::Layouts;
use kbg_platform::Notice;
use kbg_settings::{Action, Settings, speech};

const LANGUAGES: [(&str, &str); 2] = [
    ("en", include_str!("../../../lang/en.ftl")),
    ("ru", include_str!("../../../lang/ru.ftl")),
];
/// The panel, next to this exe.
const SETTINGS_EXE: &str = "KeyboardGobloonSettings.exe";
/// How often the end is looked for.
const LOOK: Duration = Duration::from_millis(30);
/// The microphone stays open this long after the end: people let go on the last sound.
const POST_ROLL: Duration = Duration::from_millis(300);
/// A recording forgotten about ends by itself.
const LONGEST: Duration = Duration::from_secs(5 * 60);
/// Quieter than this all the time (1.0 is the loudest there is): the microphone is muted.
const SILENT: f32 = 0.001;
/// The notice shows this much of the text.
const SHOWN: usize = 60;

/// Debug builds only: a line in `KeyboardGobloonVoice.log` next to the exe. Never what was said.
fn note(line: std::fmt::Arguments) {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(dir) = kbg_settings::home_dir() else {
        return;
    };
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("KeyboardGobloonVoice.log"));
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{} {line}", kbg_platform::local_time());
    }
}

fn main() {
    let data = kbg_settings::data_dir(kbg_platform::default_data_dir);
    let settings = data.map(Settings::load).unwrap_or_default();
    let i18n = i18n(&settings);
    let mut notice = Notice::default();
    let last = match dictate(data, &settings, &i18n, &mut notice) {
        Ok(None) => return,
        Ok(Some(text)) | Err(text) => text,
    };
    notice.finish(&last);
}

fn i18n(settings: &Settings) -> I18n {
    let lang_dir = kbg_settings::home_dir().map(|dir| dir.join("lang"));
    let mut i18n = I18n::new(&LANGUAGES, lang_dir.as_deref());
    let code = Some(settings.language.clone())
        .filter(|c| !c.is_empty())
        .or_else(kbg_platform::user_language);
    if let Some(code) = code {
        i18n.set_language(&code);
    }
    i18n
}

/// Records, writes down and types. What is left to tell the user, if anything.
fn dictate(
    data: Option<&Path>,
    settings: &Settings,
    i18n: &I18n,
    notice: &mut Notice,
) -> Result<Option<String>, String> {
    let Some(recording) = kbg_platform::Recording::start() else {
        note(format_args!("another one is recording"));
        return Ok(None);
    };
    // Where the words belong.
    let window = kbg_platform::front_window();
    // The language the user types in now.
    let layout = kbg_platform::SystemLayouts
        .current()
        .ok_or_else(|| i18n.tr("voice-no-layout"))?;
    let code = kbg_platform::language_letters(layout).to_lowercase();
    let name = || [("language", kbg_platform::language_name(layout).into())];
    note(format_args!("started, layout {code}"));
    let model = speech::Model::of(&code).ok_or_else(|| i18n.trf("voice-no-language", &name()))?;
    let Some(model) = data.map(|d| model.path(d)).filter(|m| m.is_file()) else {
        open_panel();
        return Err(i18n.trf("voice-no-model", &name()));
    };

    let failed = |e: String| i18n.trf("voice-failed", &[("problem", e.into())]);
    let (tx, rx) = std::sync::mpsc::channel();
    let recognizer = recognizer::start(model, code, rx).map_err(|e| failed(e.to_string()))?;
    let loudest = Arc::new(AtomicU32::new(0));
    let peak = loudest.clone();
    let microphone = kbg_audio::Capture::open(settings.voice_volume, move |samples| {
        let block = samples.iter().fold(0f32, |a, s| a.max(s.abs()));
        let so_far = f32::from_bits(peak.load(Ordering::Relaxed));
        peak.store(block.max(so_far).to_bits(), Ordering::Relaxed);
        let _ = tx.send(samples.to_vec());
    })
    .map_err(|e| i18n.trf("voice-no-microphone", &[("problem", e.into())]))?;
    let start = Instant::now();
    let app = kbg_platform::instance_running();
    let mut told = false;
    let mut lost = false;
    while !recording.stopped() && start.elapsed() < LONGEST {
        // Not before the microphone gives sound: some take seconds.
        if !told && microphone.listening() {
            told = true;
            note(format_args!("listening"));
            notice.show(&listening(settings, i18n));
        }
        // What was said until then is written down.
        lost = microphone.lost();
        // The recognizer ends by itself only when the model does not work: said now, not after the
        // whole speech.
        if lost || recognizer.is_finished() || app && !kbg_platform::instance_running() {
            break;
        }
        notice.wait(LOOK);
    }
    note(format_args!(
        "ended after {} ms, microphone lost: {lost}",
        start.elapsed().as_millis()
    ));
    if !lost {
        notice.wait(POST_ROLL);
    }
    let microphone_name = microphone.name().to_string();
    // Closes the microphone, and the recognizer's channel with it.
    drop(microphone);
    drop(recording);

    notice.show(&i18n.tr("voice-writing"));
    while !recognizer.is_finished() {
        notice.wait(LOOK);
    }
    let text = recognizer
        .join()
        .unwrap_or_else(|_| Err("crash".into()))
        .map_err(failed)?;
    let loudest = f32::from_bits(loudest.load(Ordering::Relaxed));
    note(format_args!(
        "loudest {loudest:.4}, {} characters",
        text.chars().count()
    ));
    if text.trim().is_empty() {
        let silent = loudest < SILENT;
        return Err(if silent {
            i18n.trf("voice-silent", &[("microphone", microphone_name.into())])
        } else {
            i18n.tr("voice-nothing")
        });
    }
    // Asks the program in front: on a thread of its own.
    let field = std::thread::spawn(kbg_platform::takes_text).join();
    let reached = kbg_platform::types_into_front();
    // Last: another window may have come to the front meanwhile.
    let same = kbg_platform::front_window() == window;
    note(format_args!(
        "a text field in front: {field:?}, takes our keys: {reached}, the same window: {same}"
    ));
    if field.unwrap_or(false) && reached && same {
        kbg_platform::dictate(&text);
        return Ok(None);
    }
    if kbg_platform::copy_text(&text) {
        let start = [("text", beginning(&text).into())];
        Ok(Some(i18n.trf("voice-copied", &start)))
    } else {
        Err(i18n.tr("screen-text-busy"))
    }
}

/// What the notice says while the user speaks: which keys end it.
fn listening(settings: &Settings, i18n: &I18n) -> String {
    match settings.hotkeys.get(Action::VoiceInput) {
        Some(keys) => {
            let keys = keys.held(false).to_string();
            i18n.trf("voice-listening", &[("keys", keys.into())])
        }
        None => i18n.tr("voice-listening-no-keys"),
    }
}

/// The Home tab has the download.
fn open_panel() {
    if let Some(exe) = kbg_settings::home_dir().map(|dir| dir.join(SETTINGS_EXE)) {
        let _ = std::process::Command::new(exe).spawn();
    }
}

/// The first words of `text`.
fn beginning(text: &str) -> String {
    if text.chars().count() <= SHOWN {
        return text.into();
    }
    let cut: String = text.chars().take(SHOWN).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_shows_the_start() {
        assert_eq!(beginning("One two."), "One two.");
        let long = beginning(&"слово ".repeat(30));
        assert!(long.chars().count() <= SHOWN + 1);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn the_notice_names_the_keys() {
        let settings = Settings {
            language: "en".into(),
            ..Settings::default()
        };
        let text = listening(&settings, &i18n(&settings));
        assert!(text.contains("Pause") && !text.contains("Hold"), "{text}");
    }
}
