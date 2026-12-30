//! The Hotkeys tab, as Monitor Gobloon's: every action with its keys on a button; a click on it
//! records new keys, Esc cancels, Backspace clears; a right click clears it too. The tick box next to
//! it makes them a long press; one time for all of those is under the list.
//!
//! Recording reads the keys held down from the system (egui knows no Pause key and no left and
//! right modifiers), collects every key pressed until all are released, and makes a hotkey of
//! them. Meanwhile the running app's hotkeys rest, so their keys reach the recorder.

use eframe::egui::{self, RichText};
use gob_i18n::I18n;
use kbg_settings::{Action, Hotkey, Hotkeys, LONG_PRESSES, PasteAs, Settings, key_name};

/// VK_ESCAPE: pressed alone while recording, it cancels.
const ESCAPE: u16 = 0x1B;
/// VK_BACK: pressed alone while recording, it clears the hotkey.
const BACKSPACE: u16 = 0x08;

#[derive(Default)]
pub struct Recorder {
    /// The action being recorded and the keys pressed so far, in order.
    recording: Option<(Action, Vec<u16>)>,
    /// Held as recording started (Enter or Space on the button), not released since: not part of
    /// the hotkey.
    before: Vec<u16>,
}

fn action_key(action: Action) -> &'static str {
    match action {
        Action::SwitchLayout => "action-switch-layout",
        Action::ConvertLast => "action-convert-last",
        Action::ConvertSelection => "action-convert-selection",
        Action::ChangeCase => "action-change-case",
        Action::Transliterate => "action-transliterate",
        Action::EditText => "action-edit-text",
        Action::OptimizePrompt => "action-optimize-prompt",
        Action::Translate => "action-translate",
        Action::ScreenText => "action-screen-text",
        Action::VoiceInput => "action-voice-input",
        Action::FixTypo => "action-fix-typo",
        Action::ToggleEnabled => "action-toggle-enabled",
        Action::Paste(PasteAs::Plain) => "action-paste-plain",
        Action::Paste(PasteAs::Markdown) => "action-paste-markdown",
        Action::Paste(PasteAs::Json) => "action-paste-json",
        Action::Paste(PasteAs::TextFile) => "action-paste-txt-file",
        Action::Paste(PasteAs::HtmlFile) => "action-paste-html-file",
        Action::Paste(PasteAs::PngFile) => "action-paste-png-file",
        Action::Paste(PasteAs::ImageText) => "action-paste-image-text",
    }
}

/// An action's keys as text; the unbound layout switch shows the Windows hotkeys it follows.
fn keys_text(hotkeys: &Hotkeys, action: Action) -> String {
    match hotkeys.get(action) {
        Some(hotkey) => hotkey.to_string(),
        None if action == Action::SwitchLayout => kbg_platform::system_switch_keys().join(", "),
        None => String::new(),
    }
}

impl Recorder {
    fn start(&mut self, action: Action) {
        self.recording = Some((action, Vec::new()));
        self.before = kbg_platform::held_keys();
        kbg_platform::notify_recording(true);
    }

    /// Ends recording without a change (also when the panel closes or the tab changes).
    pub fn stop(&mut self) {
        if self.recording.take().is_some() {
            kbg_platform::notify_recording(false);
        }
    }

    /// A hotkey is being recorded (Esc belongs to it then).
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Draws the tab. `Some` when the hotkeys changed and must be saved, with a note for the
    /// footer when a hotkey moved from another action.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        i18n: &I18n,
        settings: &mut Settings,
    ) -> Option<Option<String>> {
        let mut result = None;
        let hotkeys = &mut settings.hotkeys;
        for action in Action::ALL {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(change) = self.row(ui, i18n, hotkeys, action) {
                        result = Some(change);
                    }
                    let seconds = settings.long_press_ms;
                    if let Some(change) = hold_box(ui, i18n, hotkeys, action, seconds) {
                        self.stop();
                        result = Some(change);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let text = i18n.tr(action_key(action));
                        ui.add(egui::Label::new(text.clone()).truncate())
                            .on_hover_text(text);
                    });
                });
            });
        }
        ui.add_space(gob_ui::SPACE_S);
        ui.horizontal(|ui| {
            ui.label(i18n.tr("hotkeys-long-press"));
            let ms = &mut settings.long_press_ms;
            let before = *ms;
            egui::ComboBox::from_id_salt("long-press")
                .selected_text(seconds(i18n, before))
                .show_ui(ui, |ui| {
                    for choice in LONG_PRESSES {
                        ui.selectable_value(ms, choice, seconds(i18n, choice));
                    }
                });
            if *ms != before {
                result = Some(None);
            }
        });
        ui.label(RichText::new(i18n.tr("hotkeys-intro")).small().weak());
        result
    }

    /// The keys button.
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        i18n: &I18n,
        hotkeys: &mut Hotkeys,
        action: Action,
    ) -> Option<Option<String>> {
        let recording = match &mut self.recording {
            Some((a, keys)) if *a == action => Some(keys),
            _ => None,
        };
        let Some(keys) = recording else {
            let text = match hotkeys.get(action) {
                // The tick box says that it is a long press.
                Some(hotkey) => RichText::new(hotkey.held(false).to_string()),
                // Unbound, the Windows hotkey switches and the app follows.
                None if action == Action::SwitchLayout => {
                    let keys = kbg_platform::system_switch_keys();
                    let first = keys.first().cloned().unwrap_or_default();
                    RichText::new(first).weak()
                }
                None => RichText::new(i18n.tr("keys-none")).weak(),
            };
            let mut tip = i18n.tr("keys-record");
            if action == Action::SwitchLayout && hotkeys.get(action).is_none() {
                let keys = keys_text(hotkeys, action);
                tip = format!(
                    "{}\n{tip}",
                    i18n.trf("switch-system", &[("keys", keys.into())])
                );
            }
            if hotkeys.get(action).is_some() {
                tip = format!("{tip}\n{}", i18n.tr("keys-clear"));
            }
            let button = key_button(ui, text, false).on_hover_text(tip);
            if button.secondary_clicked() && hotkeys.get(action).is_some() {
                self.stop();
                hotkeys.set(action, None);
                return Some(None);
            }
            if button.clicked() {
                self.stop();
                self.start(action);
            }
            return None;
        };

        // Recording: show the keys pressed so far, finish when all are released.
        let mut held = kbg_platform::held_keys();
        self.before.retain(|k| held.contains(k));
        held.retain(|k| !self.before.contains(k));
        for k in &held {
            if !keys.contains(k) {
                keys.push(*k);
            }
        }
        let text = if keys.is_empty() {
            RichText::new(i18n.tr("keys-press")).color(gob_ui::accent(ui))
        } else {
            let names: Vec<String> = keys.iter().map(|&k| key_name(k)).collect();
            RichText::new(names.join(" + ")).color(gob_ui::accent(ui))
        };
        let button = key_button(ui, text, true);
        let cancel = button.clicked();
        let clear = button.secondary_clicked();
        ui.ctx().request_repaint();
        if cancel || (held.is_empty() && keys.as_slice() == [ESCAPE]) {
            self.stop();
            return None;
        }
        if clear || (held.is_empty() && keys.as_slice() == [BACKSPACE]) {
            self.stop();
            hotkeys.set(action, None);
            return Some(None);
        }
        if !held.is_empty() || keys.is_empty() {
            return None;
        }
        // All keys released: a hotkey, or (two plain keys) try again.
        let Some(hotkey) = Hotkey::from_keys(keys) else {
            keys.clear();
            return None;
        };
        self.stop();
        // New keys stay a long press, or become one where that is the default.
        let hold = hotkeys
            .get(action)
            .or_else(|| Hotkeys::default().get(action))
            .is_some_and(|h| h.hold);
        Some(assign(i18n, hotkeys, action, hotkey.held(hold)))
    }
}

/// Gives `action` its keys; a note when another action had them.
fn assign(i18n: &I18n, hotkeys: &mut Hotkeys, action: Action, hotkey: Hotkey) -> Option<String> {
    let note = hotkeys.bound_elsewhere(action, hotkey).map(|other| {
        hotkeys.set(other, None);
        i18n.trf(
            "keys-moved",
            &[
                ("keys", hotkey.held(false).to_string().into()),
                ("action", i18n.tr(action_key(other)).into()),
            ],
        )
    });
    hotkeys.set(action, Some(hotkey));
    note
}

/// The tick box that makes an action's keys a long press.
fn hold_box(
    ui: &mut egui::Ui,
    i18n: &I18n,
    hotkeys: &mut Hotkeys,
    action: Action,
    long_press_ms: u32,
) -> Option<Option<String>> {
    let hotkey = hotkeys.get(action);
    let mut hold = hotkey.is_some_and(|h| h.hold);
    let tip = i18n.trf(
        "keys-hold-tip",
        &[("time", seconds(i18n, long_press_ms).into())],
    );
    let clicked = ui
        .add_enabled(
            hotkey.is_some(),
            egui::Checkbox::new(&mut hold, i18n.tr("keys-hold")),
        )
        .on_hover_text(tip)
        .changed();
    let hotkey = hotkey.filter(|_| clicked)?;
    Some(assign(i18n, hotkeys, action, hotkey.held(hold)))
}

/// `1.5 s`
pub fn seconds(i18n: &I18n, ms: u32) -> String {
    let number = format!("{}", f64::from(ms) / 1000.0);
    i18n.trf("seconds", &[("seconds", number.into())])
}

/// The button that shows an action's keys; a click records new ones, a right click clears them.
fn key_button(ui: &mut egui::Ui, text: RichText, recording: bool) -> egui::Response {
    ui.add(
        egui::Button::new(text)
            .selected(recording)
            .corner_radius(gob_ui::RADIUS)
            .min_size(egui::vec2(130.0, 24.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticking_moves_the_keys_only_from_the_same_kind_of_press() {
        let i18n = I18n::new(crate::LANGUAGES, None);
        let mut hotkeys = Hotkeys::default();
        let pause = hotkeys.convert_last.unwrap();
        // Unticked, voice typing takes Pause from converting the last word.
        let note = assign(&i18n, &mut hotkeys, Action::VoiceInput, pause);
        assert!(note.is_some());
        assert_eq!(hotkeys.convert_last, None);
        // Ticked again and Pause given back: both have it.
        let hold = pause.held(true);
        assert_eq!(assign(&i18n, &mut hotkeys, Action::VoiceInput, hold), None);
        assert_eq!(
            assign(&i18n, &mut hotkeys, Action::ConvertLast, pause),
            None
        );
        assert_eq!(hotkeys, Hotkeys::default());
        assert!(seconds(&i18n, 1500).contains("1.5"));
        assert!(!seconds(&i18n, 3000).contains('.'));
    }
}
