use std::collections::HashSet;

use kbg_settings::{Action, PasteAs};

use crate::detect::{Detector, Verdict};
use crate::keys::{Key, LayoutId, Stroke};
use crate::replace::Replacements;

/// Longest word kept; longer ones are not converted (nobody mistypes a whole line as one word).
const MAX_WORD: usize = 64;
/// Short words kept waiting for the next word (`I a ...`).
const MAX_BEFORE: usize = 3;
/// Words whose fix was taken back, kept in memory at most.
const MAX_TAKEN_BACK: usize = 500;

/// What the platform reports from the keyboard and mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// A layout-dependent character key.
    Text(Stroke),
    Space,
    Backspace,
    /// The caret may have moved or the word context is gone: Enter, Tab, arrows, a shortcut,
    /// a mouse click, another window...
    Break,
    /// A hotkey from the settings.
    Action(Action),
    /// A character key typed before the action's keys were let go: the action was asked for first, but
    /// the character is on screen already. Only for `ConvertLast` and `FixTypo`.
    Crossed(Action, Stroke),
}

/// What the platform must do, in this order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Delete `erase` characters before the caret, then type `text`.
    Replace {
        erase: usize,
        text: String,
    },
    SwitchLayout(LayoutId),
    /// It was left on by mistake.
    CapsLockOff,
    /// Retype the selected text in the next layout ([`crate::convert_text`]).
    ConvertSelection,
    /// Give the selected text the next case ([`crate::cycle_case`]).
    ChangeCase,
    /// Give the selected text in the other alphabet ([`crate::Transliterator`]).
    Transliterate,
    /// Offer the selected text with its mistakes fixed or in other words.
    EditText,
    /// Offer the selected rough prompt made ready for an AI assistant.
    OptimizePrompt,
    /// Offer the selected text in another language.
    Translate,
    /// Let the user draw a box on the screen and copy the text in it.
    ScreenText,
    /// Record speech and type what was said.
    VoiceInput,
    /// Paste the clipboard as something else ([`PasteAs`]).
    Paste(PasteAs),
}

/// The keyboard layouts, as the platform sees them.
pub trait Layouts {
    /// The layout of the window being typed into.
    fn current(&self) -> Option<LayoutId>;
    /// Every installed layout, in the order the system switches through them.
    fn installed(&self) -> Vec<LayoutId>;
    /// What `strokes` type in `layout`; `None` when a key types nothing there (or a dead key).
    fn render(&self, layout: LayoutId, strokes: &[Stroke]) -> Option<String>;
    /// The key and Shift/AltGr state that type `c` in `layout`; `None` when no key does.
    fn stroke(&self, layout: LayoutId, c: char) -> Option<Stroke>;
}

/// The layout after `current` in the system's order (a layout not in the list counts as before
/// the first); `None` with fewer than two layouts.
pub fn next_layout(layouts: &dyn Layouts, current: LayoutId) -> Option<LayoutId> {
    let installed = layouts.installed();
    let next = installed
        .iter()
        .position(|&l| l == current)
        .map_or(0, |i| (i + 1) % installed.len());
    installed.get(next).copied().filter(|&l| l != current)
}

/// Characters on screen for `word` typed in `layout`: one per key, but two for Arabic's `لا` key; a
/// dead key counts as one.
fn typed_chars(word: &[Stroke], layout: Option<LayoutId>, layouts: &dyn Layouts) -> usize {
    word.iter()
        .map(|key| {
            layout
                .and_then(|l| layouts.render(l, std::slice::from_ref(key)))
                .map_or(1, |text| text.chars().count())
        })
        .sum()
}

/// Has an emoji of several characters (`❤️`, a flag, a family): some programs delete it with one
/// Backspace, others piece by piece.
fn joined(text: &str) -> bool {
    text.contains(|c| {
        matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f3fb}'..='\u{1f3ff}')
    })
}

/// What the engine does by itself as words end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modes {
    /// Retype words typed in the wrong layout.
    pub auto_switch: bool,
    pub fix_typos: bool,
    /// Fix slips of Shift and Caps Lock.
    pub fix_case: bool,
    /// Start sentences with a capital letter.
    pub capitals: bool,
}

/// Where in its sentence a word stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// After a click, Enter or another window: nothing before it is known.
    Unknown,
    /// The word before it ended a sentence.
    Start,
    Inside,
}

/// A word before the last one, as keys, with the characters it shows and the spaces after it.
struct Before {
    word: Vec<Stroke>,
    shown: usize,
    spaces: usize,
}

/// The last word typed, as keys, and the spaces typed after it.
pub struct Engine {
    word: Vec<Stroke>,
    /// Characters of the word on screen ([`typed_chars`] until a fix or a conversion).
    shown: usize,
    trailing: usize,
    /// Too long to keep, or edited so that its keys are not known any more: ignored until the
    /// next word, only `shown` is counted.
    overflow: bool,
    /// The window's layout at the word's last key: the user may switch before the space.
    typed_in: Option<LayoutId>,
    /// The layout the word is shown in since we converted it; the system may not have
    /// switched the window yet when the hotkey comes again.
    shown_in: Option<LayoutId>,
    /// The layout the word was typed in, when the detector converted it: the hotkey undoes that.
    auto_from: Option<LayoutId>,
    /// Judges words as they end (wrong layout, typos) with the language packs.
    detector: Option<Detector>,
    /// The user's own replacements, also without any language pack.
    replacements: Replacements,
    modes: Modes,
    /// Words whose fix the user took back, as typed (in small letters unless their capitals were
    /// fixed): left alone from then on. Never written anywhere, forgotten on exit.
    taken_back: HashSet<String>,
    /// The last fix is not remembered when taken back: a replacement, or only a capital.
    forget: bool,
    /// The word's keys as typed, when such a fix changed them.
    cased: Option<Vec<Stroke>>,
    /// The word as typed, when a typo or case fix changed it: the hotkey puts it back.
    typo: Option<String>,
    place: Place,
    /// The next word's place, known once this one ended.
    next_place: Place,
    /// The word ended too short or too doubtful for the detector to judge, in this layout: it waits in
    /// `before` when the next word starts.
    short_in: Option<LayoutId>,
    /// Short words right before this one (oldest first), all typed in `before_in`: when the
    /// detector moves the next word to another layout, those that belong there go along
    /// (`Ш ьфлу` becomes `I make`, not `Ш make`).
    before: Vec<Before>,
    before_in: Option<LayoutId>,
    /// The words before this one that were converted with it, shown in `shown_in` too.
    prefix: Vec<Before>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Input {
    /// Shift+Space comes as a key: a space nearly everywhere, but Persian's joiner (inside a word)
    /// on its standard layout.
    pub fn sorted(self, layouts: &dyn Layouts) -> Self {
        match self {
            Input::Text(stroke) if stroke.key == Key::SPACE => {
                let text = layouts.current().and_then(|l| layouts.render(l, &[stroke]));
                if text.is_none_or(|t| t == " ") {
                    Input::Space
                } else {
                    self
                }
            }
            _ => self,
        }
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            word: Vec::with_capacity(MAX_WORD),
            shown: 0,
            trailing: 0,
            overflow: false,
            typed_in: None,
            shown_in: None,
            auto_from: None,
            detector: None,
            replacements: Replacements::default(),
            modes: Modes {
                auto_switch: true,
                fix_typos: true,
                fix_case: true,
                capitals: false,
            },
            taken_back: HashSet::new(),
            forget: false,
            cased: None,
            typo: None,
            place: Place::Unknown,
            next_place: Place::Unknown,
            short_in: None,
            before: Vec::new(),
            before_in: None,
            prefix: Vec::new(),
        }
    }

    pub fn set_detector(&mut self, detector: Option<Detector>) {
        self.detector = detector;
    }

    /// What the user types and what it becomes as the word ends.
    pub fn set_replacements(&mut self, pairs: &[(String, String)]) {
        self.replacements = Replacements::new(pairs);
    }

    pub fn set_modes(&mut self, modes: Modes) {
        self.modes = modes;
    }

    pub fn handle(&mut self, input: Input, layouts: &dyn Layouts) -> Vec<Command> {
        match input {
            Input::Text(stroke) => self.text(stroke, layouts),
            Input::Space => {
                if !self.word.is_empty() {
                    self.trailing += 1;
                    if self.trailing == 1 {
                        let commands = self.word_ended(layouts);
                        self.next_place = self.place_after(layouts);
                        return commands;
                    }
                } else {
                    // The end of a word not kept.
                    self.overflow = false;
                    self.shown = 0;
                }
            }
            Input::Backspace => self.backspace(layouts),
            Input::Break => self.clear(),
            Input::Action(action) => return self.action(action, layouts),
            Input::Crossed(action, stroke) => return self.crossed(action, stroke, layouts),
        }
        Vec::new()
    }

    /// The commands of the word's end were not carried out: the word is on screen as it was typed,
    /// and the hotkeys still work on it.
    pub fn keep_typed(&mut self, layouts: &dyn Layouts) {
        self.restore_case();
        self.shown = typed_chars(&self.word, self.typed_in, layouts);
        self.shown_in = None;
        self.auto_from = None;
        self.typo = None;
        self.prefix.clear();
    }

    fn action(&mut self, action: Action, layouts: &dyn Layouts) -> Vec<Command> {
        if action == Action::ConvertLast {
            return self.convert(layouts);
        }
        if action == Action::FixTypo {
            return match self.typo.take() {
                Some(typed) => self.put_back(typed),
                None => self
                    .word_layout(layouts)
                    .map(|layout| self.fix_typo(layout, layouts, false))
                    .unwrap_or_default(),
            };
        }
        let current = self.shown_in.or_else(|| layouts.current());
        // Every other action leaves the word behind.
        self.clear();
        match action {
            Action::SwitchLayout => current
                .and_then(|c| next_layout(layouts, c))
                .map(Command::SwitchLayout)
                .into_iter()
                .collect(),
            Action::ConvertSelection => vec![Command::ConvertSelection],
            Action::ChangeCase => vec![Command::ChangeCase],
            Action::Transliterate => vec![Command::Transliterate],
            Action::EditText => vec![Command::EditText],
            Action::OptimizePrompt => vec![Command::OptimizePrompt],
            Action::Translate => vec![Command::Translate],
            Action::ScreenText => vec![Command::ScreenText],
            Action::VoiceInput => vec![Command::VoiceInput],
            Action::Paste(how) => vec![Command::Paste(how)],
            Action::ConvertLast | Action::FixTypo | Action::ToggleEnabled => Vec::new(),
        }
    }

    /// The action fixes what was before `stroke`, whose character is erased and typed again after it.
    fn crossed(&mut self, action: Action, stroke: Stroke, layouts: &dyn Layouts) -> Vec<Command> {
        let space = stroke == Stroke::plain(Key::SPACE.scan);
        let render = |layout: Option<LayoutId>| {
            if space {
                return Some(" ".to_string());
            }
            layouts.render(layout?, &[stroke])
        };
        let current = layouts.current();
        let typed = render(current);
        let mut commands = self.action(action, layouts);
        let switched = commands.iter().find_map(|c| match c {
            Command::SwitchLayout(layout) => Some(*layout),
            _ => None,
        });
        let target = switched.or(current);
        if let Some(Command::Replace { erase, text }) = commands.first_mut() {
            let (Some(typed), Some(becomes)) = (&typed, render(target)) else {
                // A dead key: what it shows is not known, so nothing is touched.
                self.clear();
                return Vec::new();
            };
            *erase += typed.chars().count();
            *text += &becomes;
        }
        if typed.as_deref() == Some(" ") {
            // The word is not judged: the user just said how they want it.
            if self.word.is_empty() {
                self.overflow = false;
                self.shown = 0;
            } else {
                self.trailing += 1;
                self.short_in = None;
                self.next_place = self.place_after(layouts);
            }
            return commands;
        }
        self.text(stroke, layouts);
        // The window may not have switched yet, but the character is in the new layout.
        if target != current && !self.word.is_empty() {
            let chars = |layout| typed_chars(&[stroke], layout, layouts);
            self.shown = self.shown + chars(target) - chars(current);
            self.typed_in = target;
        }
        commands
    }

    /// The word's keys as they were typed, before a case fix.
    fn restore_case(&mut self) {
        if let Some(typed) = self.cased.take() {
            self.word = typed;
        }
    }

    /// The layout the word is shown in.
    fn word_layout(&self, layouts: &dyn Layouts) -> Option<LayoutId> {
        self.shown_in
            .or(self.typed_in)
            .or_else(|| layouts.current())
    }

    /// The word's characters are those its keys type: no fix changed them.
    fn matches_keys(&self, layouts: &dyn Layouts) -> bool {
        self.shown == typed_chars(&self.word, self.word_layout(layouts), layouts)
    }

    /// The word's keys are not known any more, `left` characters of it are on screen: ignored
    /// until the next word, or until they are deleted.
    fn lose_word(&mut self, left: usize) {
        self.clear();
        self.overflow = left > 0;
        self.shown = left;
    }

    fn text(&mut self, stroke: Stroke, layouts: &dyn Layouts) {
        if self.trailing > 0 {
            let place = self.next_place;
            self.next_word();
            self.place = place;
        }
        // Typed on into a word a fix changed: its keys no longer match what it shows, and
        // putting the old word back would lose the new letters.
        if self.overflow || self.typo.is_some() || self.word.len() == MAX_WORD {
            let more = typed_chars(&[stroke], layouts.current(), layouts);
            self.lose_word(self.shown + more);
            return;
        }
        self.typed_in = layouts.current();
        self.word.push(stroke);
        self.shown += typed_chars(&[stroke], self.typed_in, layouts);
    }

    fn backspace(&mut self, layouts: &dyn Layouts) {
        if self.trailing > 0 {
            self.trailing -= 1;
            if self.trailing == 0 {
                // Back into the word: it is judged again at its next space.
                self.short_in = None;
            }
        } else if self.overflow
            || self.typo.is_some()
            || !self.matches_keys(layouts)
            || self
                .word
                .last()
                .is_some_and(|&key| typed_chars(&[key], self.word_layout(layouts), layouts) != 1)
            || self
                .word_layout(layouts)
                .is_some_and(|l| layouts.render(l, &self.word).is_none())
        {
            // Inside a word we don't know, or one whose characters don't match its keys (also a
            // dead key: two keys, one character; or `لا`: one key, two characters, of which one
            // is deleted). What is typed next is not a word of its own.
            self.lose_word(self.shown.saturating_sub(1));
        } else if self.word.pop().is_some() {
            self.shown -= 1;
            if self.word.is_empty() {
                self.clear();
            }
        }
    }

    fn clear(&mut self) {
        self.clear_word();
        self.before.clear();
        self.before_in = None;
        self.place = Place::Unknown;
        self.next_place = Place::Unknown;
    }

    fn clear_word(&mut self) {
        self.word.clear();
        self.shown = 0;
        self.trailing = 0;
        self.overflow = false;
        self.typed_in = None;
        self.shown_in = None;
        self.auto_from = None;
        self.short_in = None;
        self.cased = None;
        self.forget = false;
        self.typo = None;
        self.prefix.clear();
    }

    /// A new word starts after spaces: a short word the detector could not judge waits for it,
    /// anything else ends what came before.
    fn next_word(&mut self) {
        let waits = self
            .short_in
            .filter(|&l| self.before_in.is_none_or(|b| b == l) && self.before.len() < MAX_BEFORE);
        let Some(layout) = waits else {
            self.clear();
            return;
        };
        let word = std::mem::replace(&mut self.word, Vec::with_capacity(MAX_WORD));
        self.before.push(Before {
            word,
            shown: self.shown,
            spaces: self.trailing,
        });
        self.before_in = Some(layout);
        self.clear_word();
    }

    /// The place of the word after the one that just ended.
    fn place_after(&self, layouts: &dyn Layouts) -> Place {
        let Some(layout) = self.word_layout(layouts) else {
            return Place::Unknown;
        };
        let last = self
            .word
            .last_chunk::<1>()
            .and_then(|last| layouts.render(layout, last)?.chars().next());
        if last.is_some_and(|c| c.is_alphanumeric() || ",;)".contains(c)) {
            return Place::Inside;
        }
        let ends = |detector: &Detector| {
            let word = layouts.render(layout, &self.word);
            word.is_some_and(|word| detector.ends_sentence(&word, layout))
        };
        if self.modes.capitals && self.detector.as_ref().is_some_and(ends) {
            Place::Start
        } else {
            Place::Unknown
        }
    }

    /// Remembers that the user took back the fix of the word they typed as `typed`.
    fn take_back(&mut self, typed: &str) {
        if std::mem::take(&mut self.forget) || self.taken_back.len() >= MAX_TAKEN_BACK {
            return;
        }
        // `THis` taken back says nothing about `this`.
        let small = typed.to_lowercase();
        self.taken_back.insert(if self.cased.is_some() {
            typed.to_string()
        } else {
            small
        });
    }

    fn is_taken_back(&self, typed: &str) -> bool {
        !self.taken_back.is_empty()
            && (self.taken_back.contains(typed) || self.taken_back.contains(&typed.to_lowercase()))
    }

    /// The word just got its first space: its capitals, layout and typos are fixed.
    fn word_ended(&mut self, layouts: &dyn Layouts) -> Vec<Command> {
        self.short_in = None;
        // A word we converted already, or one whose characters no longer match its keys.
        if self.shown_in.is_some() || !self.matches_keys(layouts) {
            return Vec::new();
        }
        if let Some(layout) = self.word_layout(layouts)
            && let Some(text) = self.replacements.find(&self.word, layout, layouts)
        {
            let typed = layouts.render(layout, &self.word);
            self.forget = true;
            let erase = self.shown + self.trailing;
            let spaces = " ".repeat(self.trailing);
            if joined(&text) {
                // How many Backspaces take it back is not known: it stays.
                self.clear();
            } else {
                self.shown = text.chars().count();
                self.typo = typed;
            }
            return vec![Command::Replace {
                erase,
                text: text + &spaces,
            }];
        }
        let (Some(detector), Some(current)) = (&self.detector, layouts.current()) else {
            return Vec::new();
        };
        // The layout was switched after the word, for the next one: the word is not in `current`,
        // and moving it would switch the layout back.
        if self.typed_in != Some(current) {
            return Vec::new();
        }
        let typed = layouts.render(current, &self.word);
        if typed.as_deref().is_some_and(|t| self.is_taken_back(t)) {
            return Vec::new();
        }
        let modes = self.modes;
        let slip = modes
            .fix_case
            .then(|| detector.case_slip(&self.word, current, layouts, modes.auto_switch))
            .flatten();
        let capital = slip.is_none() && modes.capitals && self.place == Place::Start;
        let slip = slip.or_else(|| {
            capital
                .then(|| detector.sentence_capital(&self.word, current, layouts, modes))
                .flatten()
        });
        let Some(slip) = slip else {
            return self.judge_word(current, layouts);
        };
        // The rest sees the word with its capitals right.
        self.cased = Some(std::mem::replace(&mut self.word, slip.word));
        let mut commands = self.judge_word(current, layouts);
        if commands.is_empty() {
            let Some(text) = layouts.render(current, &self.word) else {
                self.restore_case();
                return commands;
            };
            self.forget = capital;
            commands.push(Command::Replace {
                erase: self.shown + self.trailing,
                text: text + &" ".repeat(self.trailing),
            });
        }
        // Moved to another layout, the hotkey takes that back; else it puts the typed word back.
        if self.shown_in.is_none() {
            self.typo = typed;
        }
        if slip.caps {
            commands.push(Command::CapsLockOff);
        }
        commands
    }

    /// The word that ended, typed in `current`: retyped if the detector says it is in the wrong
    /// layout, else its typo is fixed.
    fn judge_word(&mut self, current: LayoutId, layouts: &dyn Layouts) -> Vec<Command> {
        let Some(detector) = &self.detector else {
            return Vec::new();
        };
        let verdict = if self.modes.auto_switch {
            detector.judge(&self.word, current, layouts)
        } else {
            Verdict::Stay
        };
        let Verdict::Switch(target) = verdict else {
            if verdict == Verdict::Wait {
                self.short_in = Some(current);
            }
            if self.modes.fix_typos {
                return self.fix_typo(current, layouts, true);
            }
            return Vec::new();
        };
        // The short words right before it that belong to the target layout go along.
        if self.before_in == Some(current) {
            let along = self
                .before
                .iter()
                .rev()
                .take_while(|b| {
                    b.shown == typed_chars(&b.word, Some(current), layouts)
                        && detector.follows(&b.word, current, target, layouts)
                })
                .count();
            self.prefix = self.before.split_off(self.before.len() - along);
        }
        self.before.clear();
        self.before_in = None;
        let commands = self.convert_to(target, layouts);
        if !commands.is_empty() {
            self.auto_from = Some(current);
        }
        commands
    }

    /// Fixes a typo in the word as shown in `layout`; it can be put back with the hotkey.
    /// `unasked`: as the word ended, not by the hotkey.
    fn fix_typo(&mut self, layout: LayoutId, layouts: &dyn Layouts, unasked: bool) -> Vec<Command> {
        // Its characters must still match its keys.
        if !self.matches_keys(layouts) || !self.prefix.is_empty() {
            return Vec::new();
        }
        let Some(detector) = &self.detector else {
            return Vec::new();
        };
        let fixed = if unasked {
            detector.typo_unasked(&self.word, layout, layouts, self.place == Place::Inside)
        } else {
            detector.typo(&self.word, layout, layouts)
        };
        let (Some(typed), Some(fixed)) = (layouts.render(layout, &self.word), fixed) else {
            return Vec::new();
        };
        let erase = self.shown + self.trailing;
        self.shown = fixed.chars().count();
        self.typo = Some(typed);
        vec![Command::Replace {
            erase,
            text: fixed + &" ".repeat(self.trailing),
        }]
    }

    /// Undoes a typo or case fix: the word as it was typed.
    fn put_back(&mut self, typed: String) -> Vec<Command> {
        self.take_back(&typed);
        self.restore_case();
        let erase = self.shown + self.trailing;
        self.shown = typed.chars().count();
        vec![Command::Replace {
            erase,
            text: typed + &" ".repeat(self.trailing),
        }]
    }

    fn convert(&mut self, layouts: &dyn Layouts) -> Vec<Command> {
        if self.word.is_empty() {
            return Vec::new();
        }
        // Right after a typo fix the hotkey puts the word back first.
        if let Some(typed) = self.typo.take() {
            return self.put_back(typed);
        }
        // A dead key (´ then e types é) shows fewer characters than keys: how many to erase is not
        // known, so the word stays.
        if self.shown_in.is_none()
            && let Some(current) = self.word_layout(layouts)
            && layouts.render(current, &self.word).is_none()
        {
            return Vec::new();
        }
        // Undoing an automatic switch goes back to where the word came from.
        let target = if let Some(from) = self.auto_from.take() {
            // As typed, before a case fix that came with the switch.
            self.restore_case();
            if let Some(typed) = layouts.render(from, &self.word) {
                self.take_back(&typed);
            }
            Some(from)
        } else {
            // Asked for: the word is not one to leave alone after all.
            if let Some(shown) = self
                .word_layout(layouts)
                .and_then(|l| layouts.render(l, &self.word))
            {
                self.taken_back.remove(&shown.to_lowercase());
            }
            self.word_layout(layouts)
                .and_then(|c| next_layout(layouts, c))
        };
        match target {
            Some(target) => self.convert_to(target, layouts),
            None => Vec::new(),
        }
    }

    fn convert_to(&mut self, target: LayoutId, layouts: &dyn Layouts) -> Vec<Command> {
        let Some(word) = layouts.render(target, &self.word) else {
            return Vec::new();
        };
        let Some(before) = self
            .prefix
            .iter()
            .map(|b| layouts.render(target, &b.word))
            .collect::<Option<Vec<String>>>()
        else {
            return Vec::new();
        };
        let mut erase = self.shown + self.trailing;
        let mut text = String::new();
        for (b, rendered) in self.prefix.iter_mut().zip(before) {
            erase += b.shown + b.spaces;
            b.shown = rendered.chars().count();
            text += &rendered;
            text += &" ".repeat(b.spaces);
        }
        self.shown = word.chars().count();
        self.shown_in = Some(target);
        let text = text + &word + &" ".repeat(self.trailing);
        vec![
            Command::Replace { erase, text },
            Command::SwitchLayout(target),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{EN, Fake, KEYS, RU};

    fn typed(engine: &mut Engine, layouts: &Fake, word: &str) {
        for c in word.chars() {
            let input = if c == ' ' {
                Input::Space
            } else {
                let lower = c.to_lowercase().next().unwrap();
                let key = KEYS
                    .iter()
                    .find(|k| k.1 == lower || k.2 == lower)
                    .expect("key in KEYS");
                let mut stroke = Stroke::plain(key.0);
                stroke.shift = c.is_uppercase();
                Input::Text(stroke)
            };
            engine.handle(input, layouts);
        }
    }

    fn replace(erase: usize, text: &str) -> Command {
        Command::Replace {
            erase,
            text: text.into(),
        }
    }

    #[test]
    fn converts_last_word() {
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        typed(&mut e, &fake, "ghbdtn");
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake),
            [replace(6, "привет"), Command::SwitchLayout(RU)]
        );
    }

    #[test]
    fn keeps_spaces_and_case() {
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        typed(&mut e, &fake, "Ghbdtn  ");
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake)[0],
            replace(8, "Привет  ")
        );
    }

    #[test]
    fn second_press_converts_back_before_the_window_switched() {
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        typed(&mut e, &fake, "ghbdtn");
        e.handle(Input::Action(Action::ConvertLast), &fake);
        // The window still reports EN.
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake),
            [replace(6, "ghbdtn"), Command::SwitchLayout(EN)]
        );
    }

    #[test]
    fn a_key_typed_before_the_hotkey_is_let_go_comes_after_the_fix() {
        let key = |c: char| Stroke::plain(KEYS.iter().find(|k| k.1 == c).unwrap().0);
        let convert = Input::Action(Action::ConvertLast);
        let crossed = |stroke| Input::Crossed(Action::ConvertLast, stroke);
        // Inside the word: it belongs to it.
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        typed(&mut e, &fake, "ghbdt");
        assert_eq!(
            e.handle(crossed(key('n')), &fake),
            [replace(6, "привет"), Command::SwitchLayout(RU)]
        );
        assert_eq!(e.handle(convert, &fake)[0], replace(6, "ghbdtn"));
        // The next word: only the one before is fixed, and the new letter follows its layout.
        let mut e = Engine::new();
        typed(&mut e, &fake, "ghbdtn ");
        assert_eq!(
            e.handle(crossed(key('g')), &fake),
            [replace(8, "привет п"), Command::SwitchLayout(RU)]
        );
        assert_eq!(
            e.handle(convert, &fake),
            [replace(1, "g"), Command::SwitchLayout(EN)]
        );
        // A space.
        let mut e = Engine::new();
        typed(&mut e, &fake, "ghbdtn");
        assert_eq!(
            e.handle(crossed(Stroke::plain(Key::SPACE.scan)), &fake)[0],
            replace(7, "привет ")
        );
        assert_eq!(e.handle(convert, &fake)[0], replace(7, "ghbdtn "));
        // Nothing to fix.
        let mut e = Engine::new();
        assert_eq!(e.handle(crossed(key('g')), &fake), []);
        assert_eq!(e.handle(convert, &fake)[0], replace(1, "п"));
    }

    #[test]
    fn a_word_with_a_dead_key_stays() {
        /// The fake layouts with `'` as a dead key in EN (US-International).
        struct DeadKey(Fake);
        impl Layouts for DeadKey {
            fn current(&self) -> Option<LayoutId> {
                self.0.current()
            }
            fn installed(&self) -> Vec<LayoutId> {
                self.0.installed()
            }
            fn render(&self, layout: LayoutId, strokes: &[Stroke]) -> Option<String> {
                let dead = layout == EN && strokes.iter().any(|s| s.key.scan == 0x28);
                (!dead).then(|| self.0.render(layout, strokes)).flatten()
            }
            fn stroke(&self, layout: LayoutId, c: char) -> Option<Stroke> {
                self.0.stroke(layout, c)
            }
        }
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        typed(&mut e, &fake, "caf'e");
        let convert = Input::Action(Action::ConvertLast);
        let fake = DeadKey(fake);
        assert!(e.handle(convert, &fake).is_empty());
        // Edited, its keys and characters no longer match: `cat` on screen, not `caft`.
        e.handle(Input::Backspace, &fake);
        e.handle(Input::Backspace, &fake);
        typed(&mut e, &fake.0, "t");
        assert!(e.handle(convert, &fake).is_empty());
    }

    /// US keys and four of Arabic (101): B types two letters, Shift+H another one. Shift+Space is
    /// Persian's joiner.
    struct Arabic(LayoutId);

    const AR: LayoutId = LayoutId(0x0401_0401);

    impl Layouts for Arabic {
        fn current(&self) -> Option<LayoutId> {
            Some(self.0)
        }

        fn installed(&self) -> Vec<LayoutId> {
            vec![EN, AR]
        }

        fn render(&self, layout: LayoutId, strokes: &[Stroke]) -> Option<String> {
            strokes
                .iter()
                .map(|s| {
                    Some(match (s.key.scan, s.shift, layout == AR) {
                        (0x30, _, true) => "لا",
                        (0x30, _, false) => "b",
                        (0x23, true, true) => "أ",
                        (0x23, true, false) => "H",
                        (0x1F, _, true) => "س",
                        (0x1F, _, false) => "s",
                        (0x22, _, true) => "ل",
                        (0x22, _, false) => "g",
                        (0x39, true, true) => "\u{200c}",
                        (0x39, _, _) => " ",
                        _ => return None,
                    })
                })
                .collect()
        }

        fn stroke(&self, _: LayoutId, _: char) -> Option<Stroke> {
            None
        }
    }

    #[test]
    fn a_key_that_types_two_letters() {
        let arabic = Arabic(AR);
        let mut e = Engine::new();
        let mut press = |scan| e.handle(Input::Text(Stroke::plain(scan)), &arabic);
        press(0x1F);
        press(0x30);
        press(0x22);
        // سلال is four characters from three keys.
        let convert = Input::Action(Action::ConvertLast);
        assert_eq!(e.handle(convert, &arabic)[0], replace(4, "sbg"));
        assert_eq!(e.handle(convert, &arabic)[0], replace(3, "سلال"));

        // Backspace takes one letter of the two: what the keys type is not on screen any more.
        let mut e = Engine::new();
        for scan in [0x1F, 0x30, 0x22] {
            e.handle(Input::Text(Stroke::plain(scan)), &arabic);
        }
        e.handle(Input::Backspace, &arabic);
        assert_eq!(e.handle(convert, &arabic)[0], replace(3, "sb"));
        let mut e = Engine::new();
        for scan in [0x1F, 0x30] {
            e.handle(Input::Text(Stroke::plain(scan)), &arabic);
        }
        e.handle(Input::Backspace, &arabic);
        assert_eq!(e.handle(convert, &arabic), []);
    }

    #[test]
    fn shift_and_space_is_a_space_or_the_joiner() {
        let key = Input::Text(Stroke {
            shift: true,
            ..Stroke::plain(Key::SPACE.scan)
        });
        assert_eq!(key.sorted(&Arabic(EN)), Input::Space);
        assert_eq!(key.sorted(&Arabic(AR)), key);
    }

    #[test]
    fn only_the_last_word() {
        let fake = Fake::new(RU);
        let mut e = Engine::new();
        typed(&mut e, &fake, "привет ghbdtn");
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake)[0],
            replace(6, "ghbdtn")
        );
    }

    #[test]
    fn backspace_edits_the_word() {
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        typed(&mut e, &fake, "ghbdtnn ");
        e.handle(Input::Backspace, &fake);
        e.handle(Input::Backspace, &fake);
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake)[0],
            replace(6, "привет")
        );
    }

    #[test]
    fn nothing_after_break_or_into_unknown_text() {
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        typed(&mut e, &fake, "ghbdtn");
        e.handle(Input::Break, &fake);
        assert!(
            e.handle(Input::Action(Action::ConvertLast), &fake)
                .is_empty()
        );

        typed(&mut e, &fake, "g");
        e.handle(Input::Backspace, &fake);
        e.handle(Input::Backspace, &fake);
        assert!(
            e.handle(Input::Action(Action::ConvertLast), &fake)
                .is_empty()
        );
    }

    #[test]
    fn needs_two_layouts() {
        let mut fake = Fake::new(EN);
        fake.installed = vec![EN];
        let mut e = Engine::new();
        typed(&mut e, &fake, "ghbdtn");
        assert!(
            e.handle(Input::Action(Action::ConvertLast), &fake)
                .is_empty()
        );
    }

    #[test]
    fn long_words_are_left_alone() {
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        typed(&mut e, &fake, &"g".repeat(MAX_WORD + 1));
        assert!(
            e.handle(Input::Action(Action::ConvertLast), &fake)
                .is_empty()
        );
        typed(&mut e, &fake, " ghbdtn");
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake)[0],
            replace(6, "привет")
        );
    }
}

#[cfg(test)]
mod action_tests {
    use super::*;
    use crate::fake::{EN, Fake, RU};

    #[test]
    fn switch_layout_goes_to_the_next_one() {
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        assert_eq!(
            e.handle(Input::Action(Action::SwitchLayout), &fake),
            [Command::SwitchLayout(RU)]
        );
    }

    #[test]
    fn selection_actions_reach_the_platform() {
        let fake = Fake::new(EN);
        let mut e = Engine::new();
        assert_eq!(
            e.handle(Input::Action(Action::ConvertSelection), &fake),
            [Command::ConvertSelection]
        );
        assert_eq!(
            e.handle(Input::Action(Action::ChangeCase), &fake),
            [Command::ChangeCase]
        );
    }
}

#[cfg(test)]
mod detector_tests {
    use super::*;
    use crate::detect::tests::detector;
    use crate::fake::{EN, Fake, RU, strokes};

    fn modes(auto_switch: bool, fix_typos: bool, fix_case: bool) -> Modes {
        Modes {
            auto_switch,
            fix_typos,
            fix_case,
            capitals: false,
        }
    }

    fn typed(engine: &mut Engine, layouts: &Fake, text: &str) -> Vec<Command> {
        let mut out = Vec::new();
        for c in text.chars() {
            let input = match c {
                ' ' => Input::Space,
                _ => Input::Text(strokes(layouts.current.get(), &c.to_string())[0]),
            };
            out = engine.handle(input, layouts);
        }
        out
    }

    fn engine() -> Engine {
        let mut e = Engine::new();
        e.set_detector(Some(detector()));
        e
    }

    #[test]
    fn converts_a_wrong_layout_word_at_its_space() {
        let fake = Fake::new(EN);
        let mut e = engine();
        assert!(typed(&mut e, &fake, "ghbdtn").is_empty());
        assert_eq!(
            typed(&mut e, &fake, " "),
            [
                Command::Replace {
                    erase: 7,
                    text: "привет ".into()
                },
                Command::SwitchLayout(RU)
            ]
        );
        // More spaces do not convert again.
        assert!(typed(&mut e, &fake, " ").is_empty());
    }

    #[test]
    fn the_hotkey_undoes_an_automatic_switch() {
        let mut fake = Fake::new(EN);
        // A third layout: undo must go back to EN, not on to the next one.
        fake.installed = vec![EN, RU, crate::LayoutId(0x0407_0407)];
        let mut e = engine();
        typed(&mut e, &fake, "ghbdtn ");
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake),
            [
                Command::Replace {
                    erase: 7,
                    text: "ghbdtn ".into()
                },
                Command::SwitchLayout(EN)
            ]
        );
    }

    #[test]
    fn a_fix_not_carried_out_leaves_the_word_to_the_hotkey() {
        let fake = Fake::new(EN);
        let mut e = engine();
        assert!(!typed(&mut e, &fake, "ghbdtn ").is_empty());
        e.keep_typed(&fake);
        // Converts what is on screen, not an undo of the fix.
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake),
            [
                Command::Replace {
                    erase: 7,
                    text: "привет ".into()
                },
                Command::SwitchLayout(RU)
            ]
        );
    }

    #[test]
    fn right_words_and_switched_off_detection_stay() {
        let fake = Fake::new(EN);
        let mut e = engine();
        assert!(typed(&mut e, &fake, "hello ").is_empty());
        e.set_detector(None);
        assert!(typed(&mut e, &fake, "ghbdtn ").is_empty());
    }

    #[test]
    fn a_short_word_before_goes_along() {
        // "I make" typed in Russian; only `make` is long enough to judge.
        let fake = Fake::new(RU);
        let mut e = engine();
        assert!(typed(&mut e, &fake, "Ш ").is_empty());
        assert_eq!(
            typed(&mut e, &fake, "руддщ "),
            [
                Command::Replace {
                    erase: 8,
                    text: "I hello ".into()
                },
                Command::SwitchLayout(EN)
            ]
        );
        // The hotkey undoes both.
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake),
            [
                Command::Replace {
                    erase: 8,
                    text: "Ш руддщ ".into()
                },
                Command::SwitchLayout(RU)
            ]
        );
    }

    #[test]
    fn a_short_word_of_its_own_language_stays() {
        // я in Russian, then an English word typed in Russian.
        let fake = Fake::new(RU);
        let mut e = engine();
        typed(&mut e, &fake, "я ");
        assert_eq!(
            typed(&mut e, &fake, "руддщ "),
            [
                Command::Replace {
                    erase: 6,
                    text: "hello ".into()
                },
                Command::SwitchLayout(EN)
            ]
        );
        // A break (Enter, a click) in between: the short word is not touched.
        let mut e = engine();
        typed(&mut e, &fake, "Ш ");
        e.handle(Input::Break, &fake);
        assert_eq!(
            typed(&mut e, &fake, "руддщ ")[0],
            Command::Replace {
                erase: 6,
                text: "hello ".into()
            }
        );
        // A judged word in between ends the wait.
        let mut e = engine();
        typed(&mut e, &fake, "Ш кот ");
        assert_eq!(
            typed(&mut e, &fake, "руддщ ")[0],
            Command::Replace {
                erase: 6,
                text: "hello ".into()
            }
        );
    }

    #[test]
    fn a_word_converted_by_hand_is_not_judged_again() {
        let fake = Fake::new(RU);
        let mut e = engine();
        // руддщ is hello typed in RU; the hotkey made it hello, and the window still says RU.
        typed(&mut e, &fake, "руддщ");
        e.handle(Input::Action(Action::ConvertLast), &fake);
        assert!(typed(&mut e, &fake, " ").is_empty());
    }

    #[test]
    fn fixes_a_typo_at_its_space_and_the_hotkey_puts_it_back() {
        let fake = Fake::new(EN);
        let mut e = engine();
        assert_eq!(
            typed(&mut e, &fake, "hrllo "),
            [Command::Replace {
                erase: 6,
                text: "hello ".into()
            }]
        );
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake),
            [Command::Replace {
                erase: 6,
                text: "hrllo ".into()
            }]
        );
        // Once more: now the layout.
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake)[0],
            Command::Replace {
                erase: 6,
                text: "ркддщ ".into()
            }
        );
    }

    #[test]
    fn the_typo_hotkey_fixes_and_puts_back() {
        let fake = Fake::new(EN);
        let mut e = engine();
        e.set_modes(modes(true, false, true));
        assert!(typed(&mut e, &fake, "hrllo ").is_empty());
        let fix = Input::Action(Action::FixTypo);
        assert_eq!(
            e.handle(fix, &fake),
            [Command::Replace {
                erase: 6,
                text: "hello ".into()
            }]
        );
        assert_eq!(
            e.handle(fix, &fake),
            [Command::Replace {
                erase: 6,
                text: "hrllo ".into()
            }]
        );
    }

    #[test]
    fn an_edited_fixed_word_is_not_put_back() {
        let fake = Fake::new(EN);
        let convert = Input::Action(Action::ConvertLast);
        // Back into the fixed word and one letter off.
        let mut e = engine();
        assert_eq!(typed(&mut e, &fake, "hrllo ").len(), 1);
        e.handle(Input::Backspace, &fake);
        e.handle(Input::Backspace, &fake);
        assert!(e.handle(convert, &fake).is_empty());
        // Back to its end and typed on.
        let mut e = engine();
        assert_eq!(typed(&mut e, &fake, "hrllo ").len(), 1);
        e.handle(Input::Backspace, &fake);
        assert!(typed(&mut e, &fake, "s").is_empty());
        assert!(e.handle(convert, &fake).is_empty());
        // The next word is judged as always.
        assert_eq!(typed(&mut e, &fake, " hrllo ").len(), 1);
    }

    #[test]
    fn typos_stay_when_switched_off() {
        let fake = Fake::new(EN);
        let mut e = engine();
        e.set_modes(modes(true, false, true));
        assert!(typed(&mut e, &fake, "hrllo ").is_empty());
        // Typos are fixed without auto-switching too.
        e.set_modes(modes(false, true, true));
        assert!(typed(&mut e, &fake, "ghbdtn ").is_empty());
        assert_eq!(typed(&mut e, &fake, "hrllo ").len(), 1);
    }

    #[test]
    fn a_layout_switched_before_the_space_is_left_alone() {
        // `hello` typed in EN, then Alt+Shift for the next word, then the space.
        let fake = Fake::new(EN);
        let mut e = engine();
        typed(&mut e, &fake, "hello");
        fake.current.set(RU);
        assert!(typed(&mut e, &fake, " ").is_empty());
        // The hotkey still starts from the layout the word is shown in.
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake),
            [
                Command::Replace {
                    erase: 6,
                    text: "руддщ ".into()
                },
                Command::SwitchLayout(RU)
            ]
        );
    }

    #[test]
    fn the_rest_of_an_edited_fixed_word_is_not_a_word_of_its_own() {
        let fake = Fake::new(EN);
        let mut e = engine();
        // `hello ` after the fix, back to `h`, then `hrllo`: `hhrllo` on screen.
        assert_eq!(typed(&mut e, &fake, "hrllo ").len(), 1);
        for _ in 0..5 {
            e.handle(Input::Backspace, &fake);
        }
        assert!(typed(&mut e, &fake, "hrllo ").is_empty());
        // Deleted to its start, the next one is a new word.
        let mut e = engine();
        assert_eq!(typed(&mut e, &fake, "hrllo ").len(), 1);
        for _ in 0..6 {
            e.handle(Input::Backspace, &fake);
        }
        assert_eq!(typed(&mut e, &fake, "hrllo ").len(), 1);
    }

    /// `keys` typed with Caps Lock on.
    fn typed_with_caps(e: &mut Engine, fake: &Fake, layout: LayoutId, keys: &str) -> Vec<Command> {
        for mut s in crate::fake::strokes(layout, keys) {
            s.caps = true;
            e.handle(Input::Text(s), fake);
        }
        e.handle(Input::Space, fake)
    }

    fn text(erase: usize, text: &str) -> Command {
        Command::Replace {
            erase,
            text: text.into(),
        }
    }

    #[test]
    fn shift_held_too_long_is_fixed_and_put_back() {
        let fake = Fake::new(EN);
        let mut e = engine();
        assert_eq!(typed(&mut e, &fake, "HEllo "), [text(6, "Hello ")]);
        let convert = Input::Action(Action::ConvertLast);
        assert_eq!(e.handle(convert, &fake), [text(6, "HEllo ")]);
        // Once more: the word as typed, in the other layout.
        assert_eq!(
            e.handle(convert, &fake),
            [text(6, "РУддщ "), Command::SwitchLayout(RU)]
        );
    }

    #[test]
    fn caps_lock_left_on_is_fixed_and_turned_off() {
        let fake = Fake::new(EN);
        let mut e = engine();
        assert_eq!(
            typed_with_caps(&mut e, &fake, EN, "Hello"),
            [text(6, "Hello "), Command::CapsLockOff]
        );
        // In the wrong layout too.
        e.handle(Input::Break, &fake);
        assert_eq!(
            typed_with_caps(&mut e, &fake, RU, "Привет"),
            [
                text(7, "Привет "),
                Command::SwitchLayout(RU),
                Command::CapsLockOff
            ]
        );
    }

    #[test]
    fn a_case_fix_not_carried_out_leaves_the_word_as_typed() {
        let fake = Fake::new(EN);
        let mut e = engine();
        assert!(!typed(&mut e, &fake, "HEllo ").is_empty());
        e.keep_typed(&fake);
        assert_eq!(
            e.handle(Input::Action(Action::ConvertLast), &fake)[0],
            text(6, "РУддщ ")
        );
        // Turned off.
        let mut e = engine();
        e.set_modes(modes(true, true, false));
        assert!(typed(&mut e, &fake, "HEllo ").is_empty());
    }

    #[test]
    fn own_words_stay_and_are_known_in_the_wrong_layout() {
        let own = |words: &[&str]| {
            let mut detector = detector();
            detector.set_own_words(words.iter().copied());
            let mut e = Engine::new();
            e.set_detector(Some(detector));
            e
        };
        let fake = Fake::new(EN);
        assert_eq!(typed(&mut engine(), &fake, "hrllo ").len(), 1);
        assert!(typed(&mut own(&["Hrllo"]), &fake, "hrllo ").is_empty());
        assert!(typed(&mut own(&["hrllo"]), &fake, "Hrllo. ").is_empty());
        // `ghbdtn` as a name of the user's: not moved to Russian.
        assert!(typed(&mut own(&["ghbdtn"]), &fake, "ghbdtn ").is_empty());
        assert!(typed(&mut own(&["HEllo"]), &fake, "HEllo ").is_empty());
        // `iOS` typed with Caps Lock on.
        assert!(typed_with_caps(&mut own(&["iOS"]), &fake, EN, "Ios").is_empty());
        // A word no pack has, typed in the wrong layout.
        assert_eq!(
            typed(&mut own(&["Гоблун"]), &fake, "Uj,key "),
            [text(7, "Гоблун "), Command::SwitchLayout(RU)]
        );
    }

    #[test]
    fn replacements_are_put_back_by_the_hotkey() {
        let fake = Fake::new(EN);
        // Without any language pack.
        let mut e = Engine::new();
        e.set_replacements(&[("omw".into(), "on my way".into())]);
        assert_eq!(typed(&mut e, &fake, "omw "), [text(4, "on my way ")]);
        let convert = Input::Action(Action::ConvertLast);
        assert_eq!(e.handle(convert, &fake), [text(10, "omw ")]);
        assert_eq!(
            e.handle(convert, &fake),
            [text(4, "щьц "), Command::SwitchLayout(RU)]
        );
        // Not carried out: the word is still `omw`.
        e.handle(Input::Break, &fake);
        assert_eq!(typed(&mut e, &fake, "omw ").len(), 1);
        e.keep_typed(&fake);
        assert_eq!(e.handle(convert, &fake)[0], text(4, "щьц "));
    }

    #[test]
    fn a_word_taken_back_is_left_alone() {
        let convert = Input::Action(Action::ConvertLast);
        // A typo fix, in any case from then on.
        let fake = Fake::new(EN);
        let mut e = engine();
        assert_eq!(typed(&mut e, &fake, "hrllo ").len(), 1);
        e.handle(convert, &fake);
        assert!(typed(&mut e, &fake, "hrllo Hrllo. ").is_empty());
        assert_eq!(typed(&mut e, &fake, "hlelo ").len(), 1);
        // A switched layout.
        let mut e = engine();
        assert_eq!(typed(&mut e, &fake, "ghbdtn ").len(), 2);
        e.handle(convert, &fake);
        e.handle(Input::Break, &fake);
        assert!(typed(&mut e, &fake, "ghbdtn ").is_empty());
        // Converted by hand: it was meant in Russian, and is moved again.
        assert_eq!(e.handle(convert, &fake).len(), 2);
        e.handle(Input::Break, &fake);
        assert_eq!(typed(&mut e, &fake, "ghbdtn ").len(), 2);
        // Capitals: only as they were typed.
        let mut e = engine();
        assert_eq!(typed(&mut e, &fake, "HEllo ").len(), 1);
        e.handle(convert, &fake);
        assert!(typed(&mut e, &fake, "HEllo ").is_empty());
        assert_eq!(typed(&mut e, &fake, "hrllo ").len(), 1);
    }

    #[test]
    fn a_switch_with_its_capitals_fixed_is_taken_back_as_typed() {
        let convert = Input::Action(Action::ConvertLast);
        let fake = Fake::new(EN);
        let mut e = engine();
        e.set_modes(Modes {
            capitals: true,
            ..modes(true, true, true)
        });
        typed(&mut e, &fake, "world. ");
        assert_eq!(typed(&mut e, &fake, "ghbdtn ")[0], text(7, "Привет "));
        assert_eq!(
            e.handle(convert, &fake),
            [text(7, "ghbdtn "), Command::SwitchLayout(EN)]
        );
        typed(&mut e, &fake, "world. ");
        assert!(typed(&mut e, &fake, "ghbdtn ").is_empty());
        // Shift held too long.
        let mut e = engine();
        assert_eq!(typed(&mut e, &fake, "GHbdtn ")[0], text(7, "Привет "));
        assert_eq!(e.handle(convert, &fake)[0], text(7, "GHbdtn "));
        assert!(typed(&mut e, &fake, "GHbdtn ").is_empty());
    }

    #[test]
    fn an_emoji_of_several_characters_is_not_taken_back() {
        let fake = Fake::new(EN);
        let mut e = engine();
        e.set_replacements(&[("omw".into(), "❤\u{fe0f}".into())]);
        assert_eq!(typed(&mut e, &fake, "omw "), [text(4, "❤\u{fe0f} ")]);
        assert_eq!(e.handle(Input::Action(Action::ConvertLast), &fake), []);
        assert_eq!(typed(&mut e, &fake, "hrllo "), [text(6, "hello ")]);
    }

    #[test]
    fn a_replacement_taken_back_works_again() {
        let fake = Fake::new(EN);
        let mut e = engine();
        e.set_replacements(&[("omw".into(), "on my way".into())]);
        assert_eq!(typed(&mut e, &fake, "omw ").len(), 1);
        e.handle(Input::Action(Action::ConvertLast), &fake);
        assert_eq!(typed(&mut e, &fake, "omw ").len(), 1);
    }

    #[test]
    fn sentences_start_with_a_capital() {
        let with_capitals = || {
            let mut e = engine();
            e.set_modes(Modes {
                capitals: true,
                ..modes(true, true, true)
            });
            e
        };
        let fake = Fake::new(EN);
        let mut e = with_capitals();
        // The first word: what is before it is not known.
        assert!(typed(&mut e, &fake, "hello ").is_empty());
        assert!(typed(&mut e, &fake, "there ").is_empty());
        assert!(typed(&mut e, &fake, "world. ").is_empty());
        assert_eq!(typed(&mut e, &fake, "the "), [text(4, "The ")]);
        assert!(typed(&mut e, &fake, "cat ").is_empty());
        // Taken back, only this once.
        typed(&mut e, &fake, "world. ");
        assert_eq!(typed(&mut e, &fake, "the ").len(), 1);
        let back = e.handle(Input::Action(Action::ConvertLast), &fake);
        assert_eq!(back, [text(4, "the ")]);
        typed(&mut e, &fake, "world. ");
        assert_eq!(typed(&mut e, &fake, "the ").len(), 1);
        // With a typo, and in the wrong layout.
        typed(&mut e, &fake, "world. ");
        assert_eq!(typed(&mut e, &fake, "hrllo "), [text(6, "Hello ")]);
        typed(&mut e, &fake, "world. ");
        assert_eq!(
            typed(&mut e, &fake, "ghbdtn "),
            [text(7, "Привет "), Command::SwitchLayout(RU)]
        );
        // An unknown word, an ellipsis, and the switch off.
        let mut e = with_capitals();
        typed(&mut e, &fake, "world. ");
        assert!(typed(&mut e, &fake, "qwzx ").is_empty());
        typed(&mut e, &fake, "world... ");
        assert!(typed(&mut e, &fake, "the ").is_empty());
        let mut e = engine();
        typed(&mut e, &fake, "world. ");
        assert!(typed(&mut e, &fake, "the ").is_empty());
    }
}
