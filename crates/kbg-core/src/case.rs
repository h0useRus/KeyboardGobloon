//! Capitals as a word ends: slips of Shift and Caps Lock, and a sentence's first letter. Shift held a letter too long: `ПРивет`, `THis`.
//! Caps Lock left on, with Shift for the first letter: `пРИВЕТ`, `tHIS`. The fix changes the keys'
//! Shift and Caps Lock, not the text, so the word can still be shown in any layout.

use crate::detect::{Detector, Verdict};
use crate::engine::{Layouts, Modes};
use crate::keys::{LayoutId, Stroke};
use crate::typo::{CODE, one_char};

/// Two capitals and one small letter may be meant (`PCs`, `MHz`): only very common words
/// (Zipf x 10) are taken for a slip...
const MIN_FREQ_SHORT: u64 = 50;
/// ... longer ones when they are this common.
const MIN_FREQ: u64 = 30;

/// Names that really start with two capitals and are common enough to be in a pack.
const NAMES: [&str; 1] = ["вконтакте"];

/// A full stop after these does not end a sentence (single letters never do).
const ABBREVIATIONS: &[&str] = &[
    "mr",
    "mrs",
    "ms",
    "dr",
    "prof",
    "st",
    "vs",
    "etc",
    "eg",
    "ie",
    "no",
    "nos",
    "inc",
    "ltd",
    "corp",
    "co",
    "approx",
    "fig",
    "dept",
    "est",
    "jr",
    "sr",
    "др",
    "пр",
    "см",
    "ср",
    "руб",
    "коп",
    "тыс",
    "млн",
    "млрд",
    "стр",
    "рис",
    "им",
    "ул",
    "обл",
    "гг",
    "вв",
    "мин",
    "сек",
    "чел",
    "тел",
    "проф",
    "акад",
    "напр",
    "мн",
    "ед",
    "вин",
    "дат",
    "род",
    "твор",
    "предл",
];

/// A word with its capitals as they were meant.
pub(crate) struct CaseSlip {
    pub word: Vec<Stroke>,
    /// Caps Lock was on: it is to be turned off.
    pub caps: bool,
}

impl Detector {
    /// The word `word` was meant to be, when its capitals look like a slip: in `current`, or
    /// (`auto_switch`) in the layout it is about to be moved to.
    pub(crate) fn case_slip(
        &self,
        word: &[Stroke],
        current: LayoutId,
        layouts: &dyn Layouts,
        auto_switch: bool,
    ) -> Option<CaseSlip> {
        self.case_slip_in(word, current, layouts).or_else(|| {
            self.layouts()
                .filter(|&l| auto_switch && l != current)
                .find_map(|l| {
                    let slip = self.case_slip_in(word, l, layouts)?;
                    (self.judge(&slip.word, current, layouts) == Verdict::Switch(l)).then_some(slip)
                })
        })
    }

    /// Whether a sentence ends with `text`: a word of `layout`'s language and `.`, `!` or `?`.
    pub(crate) fn ends_sentence(&self, text: &str, layout: LayoutId) -> bool {
        let Some(pack) = self.pack(layout) else {
            return false;
        };
        let said = text;
        let text = text.trim_end_matches(['"', '\'', ')', '»', '”']);
        let word = text.trim_end_matches(['.', '!', '?']);
        let marks = &text[word.len()..];
        // `...` may go on, and so does `"Really?" she asked`.
        let speech = said.len() > text.len() && marks != ".";
        if marks.is_empty() || marks.contains("..") || speech {
            return false;
        }
        let word = word
            .trim_start_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        let abbreviation = word.chars().count() < 2 || ABBREVIATIONS.contains(&word.as_str());
        (marks != "." || !abbreviation) && (pack.frequency(&word).is_some() || self.is_own(&word))
    }

    /// `word`, the first of a sentence, with a capital letter: when it is all small and a word (or
    /// a typo in one) of `current`'s language, or of the layout it is about to be moved to.
    pub(crate) fn sentence_capital(
        &self,
        word: &[Stroke],
        current: LayoutId,
        layouts: &dyn Layouts,
        modes: Modes,
    ) -> Option<CaseSlip> {
        let other = self
            .layouts()
            .filter(|&l| modes.auto_switch && l != current);
        std::iter::once(current).chain(other).find_map(|l| {
            let word = self.capital_in(word, l, layouts, modes.fix_typos && l == current)?;
            let there = l == current || self.judge(&word, current, layouts) == Verdict::Switch(l);
            there.then_some(CaseSlip { word, caps: false })
        })
    }

    fn capital_in(
        &self,
        word: &[Stroke],
        layout: LayoutId,
        layouts: &dyn Layouts,
        typos: bool,
    ) -> Option<Vec<Stroke>> {
        let pack = self.pack(layout)?;
        let text = layouts
            .render(layout, word)
            .filter(|t| t.chars().count() == word.len())?;
        if text.contains(|c: char| c.is_uppercase() || c.is_ascii_digit() || CODE.contains(c))
            || self.is_own(&text)
        {
            return None;
        }
        let first = text.chars().position(char::is_alphanumeric)?;
        let known = text.trim_matches(|c: char| !c.is_alphanumeric());
        if word[first].caps || !known.chars().all(|c| pack.has_letter(c)) {
            return None;
        }
        let mut capital = word.to_vec();
        capital[first].shift = true;
        let fits = pack.frequency(known).is_some()
            || (typos
                && self
                    .typo_unasked(&capital, layout, layouts, false)
                    .is_some());
        fits.then_some(capital)
    }

    fn case_slip_in(
        &self,
        word: &[Stroke],
        layout: LayoutId,
        layouts: &dyn Layouts,
    ) -> Option<CaseSlip> {
        let pack = self.pack(layout)?;
        // One character per key (no dead keys), as the engine counts them.
        let chars: Vec<char> = word
            .iter()
            .map(|s| one_char(layouts.render(layout, std::slice::from_ref(s))?))
            .collect::<Option<_>>()?;
        if chars
            .iter()
            .any(|&c| c.is_ascii_digit() || CODE.contains(c))
        {
            return None;
        }
        let start = chars.iter().position(|c| c.is_alphabetic())?;
        let end = chars.iter().rposition(|c| c.is_alphabetic())? + 1;
        let core = &chars[start..end];
        let known: String = core.iter().flat_map(|c| c.to_lowercase()).collect();
        if core.len() < 2 || !known.chars().all(|c| pack.has_letter(c)) {
            return None;
        }
        let freq = pack.frequency(&known);
        let keys = &word[start..end];
        let small = |chars: &[char]| !chars.iter().any(|c| c.is_uppercase());
        let caps = keys.iter().all(|s| s.caps);
        let slip = if caps {
            // Shift with Caps Lock types a small letter: nobody means `пРИВЕТ`.
            keys[0].shift
                && core[0].is_lowercase()
                && !core[1..].iter().any(|c| c.is_lowercase())
                && (core.len() > 2 || freq.is_some())
        } else {
            let common = match core.len() {
                2 => return None,
                3 => MIN_FREQ_SHORT,
                _ => MIN_FREQ,
            };
            // `IDs`: a plural of an acronym.
            let plural = core.len() == 3 && core[2] == 's';
            core[0].is_uppercase()
                && core[1].is_uppercase()
                && small(&core[2..])
                && !plural
                && !NAMES.contains(&known.as_str())
                && !self.is_own(&chars.iter().collect::<String>())
                && freq.is_some_and(|f| f >= common)
        };
        if !slip {
            return None;
        }
        let mut word = word.to_vec();
        for (i, stroke) in word[start..end].iter_mut().enumerate() {
            // Shift stays on what is no letter (none in most words).
            if core[i].is_alphabetic() {
                stroke.shift = i == 0;
            }
            stroke.caps = false;
        }
        Some(CaseSlip { word, caps })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::tests::detector;
    use crate::fake::{EN, Fake, RU, strokes};

    /// `typed` as fixed, and whether Caps Lock was on. With `caps` the text is what Caps Lock makes
    /// of the keys.
    fn fix(layout: LayoutId, typed: &str, caps: bool) -> Option<(String, bool)> {
        let mut word = strokes(layout, typed);
        if caps {
            for s in &mut word {
                s.caps = true;
                s.shift = !s.shift;
            }
        }
        let fake = Fake::new(layout);
        assert_eq!(fake.render(layout, &word).unwrap(), typed);
        let slip = detector().case_slip(&word, layout, &fake, true)?;
        Some((fake.render(layout, &slip.word)?, slip.caps))
    }

    #[test]
    fn shift_held_too_long() {
        assert_eq!(fix(EN, "HEllo", false), Some(("Hello".into(), false)));
        assert_eq!(fix(RU, "ПРивет", false), Some(("Привет".into(), false)));
        assert_eq!(fix(RU, "ВКонтакте", false), None);
        // Right as typed, all capitals, an unknown word, an identifier.
        for word in ["Hello", "hello", "HELLO", "HEl", "QWzx", "heLlo", "HEllo2"] {
            assert_eq!(fix(EN, word, false), None, "{word}");
        }
    }

    #[test]
    fn caps_lock_left_on() {
        assert_eq!(fix(EN, "hELLO", true), Some(("Hello".into(), true)));
        assert_eq!(fix(RU, "пРИВЕТ", true), Some(("Привет".into(), true)));
        // A name no dictionary has.
        assert_eq!(fix(EN, "zORBAX", true), Some(("Zorbax".into(), true)));
        // Capitals on purpose, and the same text without Caps Lock.
        assert_eq!(fix(EN, "HELLO", true), None);
        assert_eq!(fix(EN, "hELLO", false), None);
    }
}
