//! Typo correction: a word that is not in its language's dictionary is compared with the words one
//! slip of a finger away from it. The engine knows the physical keys, so "a slip" is the same on
//! every layout: a neighbouring key instead of the right one, two keys swapped, an extra key or a
//! missed one. A word is corrected only when one such word is common and clearly more common than
//! any other; otherwise it stays as typed. Tuned on the real packs with eval.rs.

use crate::detect::Detector;
use crate::engine::Layouts;
use crate::keys::{LayoutId, Stroke};

/// Shorter words have too many neighbours to guess.
const MIN_LETTERS: usize = 4;
/// The correction must be at least this common (Zipf x 10: 30 = once in a million words)...
const MIN_FREQ: u64 = 35;
/// ... and this much more common than the next candidate (Zipf x 10: 10 = ten times).
const WIN_MARGIN: u64 = 15;

/// Where a text key sits: row (0 = digits) and column in quarters of a key, as the rows are
/// staggered on a standard keyboard.
fn position(scan: u16) -> Option<(i32, i32)> {
    let s = i32::from(scan);
    Some(match scan {
        0x29 => (0, 0),
        0x02..=0x0D => (0, (s - 0x02 + 1) * 4),
        0x10..=0x1B => (1, (s - 0x10) * 4 + 6),
        0x2B => (1, 12 * 4 + 6),
        0x1E..=0x28 => (2, (s - 0x1E) * 4 + 7),
        0x56 => (3, 5),
        0x2C..=0x35 => (3, (s - 0x2C) * 4 + 9),
        _ => return None,
    })
}

/// Keys next to each other: left or right, or touching in the row above or below.
pub(crate) fn neighbours(a: u16, b: u16) -> bool {
    let (Some((ra, ca)), Some((rb, cb))) = (position(a), position(b)) else {
        return false;
    };
    match (ra - rb).abs() {
        0 => (ca - cb).abs() == 4,
        1 => (ca - cb).abs() <= 3,
        _ => false,
    }
}

/// Every text key.
fn text_keys() -> impl Iterator<Item = u16> {
    (0x02..=0x0D)
        .chain(0x10..=0x1B)
        .chain(0x1E..=0x29)
        .chain([0x2B])
        .chain(0x2C..=0x35)
        .chain([0x56])
}

pub(crate) fn one_char(text: String) -> Option<char> {
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Characters of code, paths, addresses and tags: such words are not fixed unasked.
pub(crate) const CODE: &str = "`_/\\@#=<>{}[]|$&+~^%";

/// German writes every noun with a capital, not only names.
const CAPITAL_NOUNS: &str = "de";

impl Detector {
    /// [`Detector::typo`] for a fix nobody asked for: also leaves alone what only looks like a
    /// typo. That is code (`` `prost` ``, `aarch64`), a hyphen (`e-mail`), and inside a sentence
    /// (`mid_sentence`) a word with a capital, most likely a name.
    pub fn typo_unasked(
        &self,
        word: &[Stroke],
        layout: LayoutId,
        layouts: &dyn Layouts,
        mid_sentence: bool,
    ) -> Option<String> {
        let typed = layouts.render(layout, word)?;
        if typed.contains(|c: char| c.is_ascii_digit() || CODE.contains(c)) {
            return None;
        }
        let capital = typed
            .chars()
            .find(|c| c.is_alphabetic())
            .is_some_and(char::is_uppercase);
        if mid_sentence && capital && self.pack(layout)?.manifest.code != CAPITAL_NOUNS {
            return None;
        }
        let hyphens = |text: &str| text.matches('-').count();
        self.typo(word, layout, layouts)
            .filter(|fixed| hyphens(fixed) >= hyphens(&typed))
    }

    /// The word `word` was meant to be, when it is a typo in `layout`'s language: the whole
    /// rendering with the word part corrected (punctuation around it kept, a capital first letter
    /// too). `None` when it is a known word, too short, mixed case, or the fix is not clear.
    pub fn typo(&self, word: &[Stroke], layout: LayoutId, layouts: &dyn Layouts) -> Option<String> {
        let pack = self.pack(layout)?;
        // The characters and the key of each (Arabic's `لا` is one key; no dead keys).
        let mut chars = Vec::with_capacity(word.len());
        let mut keys = Vec::with_capacity(word.len());
        for stroke in word {
            for c in layouts
                .render(layout, std::slice::from_ref(stroke))?
                .chars()
            {
                chars.push(c);
                keys.push(stroke.key.scan);
            }
        }
        let start = chars.iter().position(|c| c.is_alphabetic())?;
        let end = chars.iter().rposition(|c| c.is_alphabetic())? + 1;
        let core = &chars[start..end];
        let letters: Vec<char> = core.iter().copied().map(lower).collect();
        if letters.len() < MIN_LETTERS || !letters.iter().all(|&c| pack.has_letter(c)) {
            return None;
        }
        // `Word` or `word`; `WORD`, `wOrd` and `camelCase` stay.
        if core[1..].iter().any(|c| c.is_uppercase()) {
            return None;
        }
        let typed: String = letters.iter().collect();
        if pack.frequency(&typed).is_some() || self.is_own(&chars.iter().collect::<String>()) {
            return None;
        }
        // A word of another installed language that types the same here (`keep` in German).
        if self
            .packs_but(layout)
            .any(|p| typed.chars().all(|c| p.has_letter(c)) && p.frequency(&typed).is_some())
        {
            return None;
        }
        let keys = &keys[start..end];
        // The letters this layout types without Shift, by key.
        let table: Vec<(u16, char)> = text_keys()
            .filter_map(|scan| {
                let c = one_char(layouts.render(layout, &[Stroke::plain(scan)])?)?;
                pack.has_letter(c).then_some((scan, c))
            })
            .collect();

        let mut found: Vec<(String, u64)> = Vec::new();
        let mut consider = |candidate: &[char]| {
            // `thye` is `they` rather than `the`: a slip seldom makes a short word.
            if candidate.len() < MIN_LETTERS {
                return;
            }
            let text: String = candidate.iter().collect();
            if found.iter().any(|(t, _)| *t == text) {
                return;
            }
            if let Some(freq) = pack.frequency(&text) {
                found.push((text, freq));
            }
        };
        let n = letters.len();
        let mut edit = letters.clone();
        for i in 0..n {
            // A neighbouring key instead of the right one.
            for &(scan, c) in &table {
                if c != letters[i] && neighbours(keys[i], scan) {
                    edit[i] = c;
                    consider(&edit);
                }
            }
            edit[i] = letters[i];
            // Two keys swapped.
            if i + 1 < n && letters[i] != letters[i + 1] {
                edit.swap(i, i + 1);
                consider(&edit);
                edit.swap(i, i + 1);
            }
            // An extra key.
            let c = edit.remove(i);
            consider(&edit);
            edit.insert(i, c);
        }
        // A missed key.
        for i in 0..=n {
            for &(_, c) in &table {
                edit.insert(i, c);
                consider(&edit);
                edit.remove(i);
            }
        }

        found.sort_by_key(|&(_, freq)| std::cmp::Reverse(freq));
        let (best, freq) = found.first()?;
        let clear = found.get(1).is_none_or(|(_, f)| *freq >= f + WIN_MARGIN);
        if *freq < MIN_FREQ || !clear {
            return None;
        }
        let mut out: String = chars[..start].iter().collect();
        let mut fixed = best.chars();
        if core[0].is_uppercase() {
            out.extend(fixed.next().into_iter().flat_map(char::to_uppercase));
        }
        out.extend(fixed);
        out.extend(&chars[end..]);
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::fake::{EN, Fake, RU, strokes};
    use crate::pack::tests::{EN_LETTERS, RU_LETTERS, pack};

    fn detector() -> Detector {
        let en = pack(
            "en",
            EN_LETTERS,
            "the 900\nhello 500\nhelp 300\nworld 400\nword 400\nwork 410\nworm 405\nhouse 300\nhorse 300\n",
        );
        let ru = pack(
            "ru",
            RU_LETTERS,
            "привет 500\nмир 400\nработа 400\nкошка 300\nкошки 300\n",
        );
        Detector::new(vec![(EN, Arc::new(en)), (RU, Arc::new(ru))])
    }

    fn fix(layout: LayoutId, typed: &str) -> Option<String> {
        detector().typo(&strokes(layout, typed), layout, &Fake::new(layout))
    }

    #[test]
    fn keyboard_layout() {
        // Q touches W, A, 1 and 2; A touches Q, W, S and Z; S does not touch Q.
        assert!(neighbours(0x10, 0x11));
        assert!(neighbours(0x10, 0x1E));
        assert!(neighbours(0x10, 0x02) && neighbours(0x10, 0x03));
        assert!(neighbours(0x1E, 0x11) && neighbours(0x1E, 0x2C));
        assert!(!neighbours(0x1F, 0x10));
        assert!(!neighbours(0x10, 0x12));
    }

    #[test]
    fn fixes_slips() {
        // A neighbouring key, swapped keys, an extra key, a missed key.
        assert_eq!(fix(EN, "hrllo").as_deref(), Some("hello"));
        assert_eq!(fix(EN, "hlelo").as_deref(), Some("hello"));
        assert_eq!(fix(EN, "helllo").as_deref(), Some("hello"));
        assert_eq!(fix(EN, "wrld").as_deref(), Some("world"));
        assert_eq!(fix(RU, "привте").as_deref(), Some("привет"));
        assert_eq!(fix(RU, "рабоьа").as_deref(), Some("работа"));
    }

    #[test]
    fn keeps_a_capital_and_punctuation() {
        assert_eq!(fix(EN, "Hrllo").as_deref(), Some("Hello"));
        assert_eq!(fix(RU, "Привте.").as_deref(), Some("Привет."));
    }

    #[test]
    fn unasked_leaves_names_code_and_hyphens() {
        let unasked = |typed: &str, mid_sentence| {
            detector().typo_unasked(&strokes(EN, typed), EN, &Fake::new(EN), mid_sentence)
        };
        assert_eq!(unasked("hrllo", true).as_deref(), Some("hello"));
        assert_eq!(unasked("Hrllo", false).as_deref(), Some("Hello"));
        assert_eq!(unasked("Hrllo", true), None);
        assert_eq!(unasked("hel-lo", true), None);
        assert_eq!(unasked("`hrllo`", false), None);
        // Asked for, they are fixed.
        assert_eq!(fix(EN, "`hrllo`").as_deref(), Some("`hello`"));
    }

    #[test]
    fn leaves_words_alone_when_unsure() {
        // Known words, short ones, all caps, camel case.
        assert_eq!(fix(EN, "hello"), None);
        assert_eq!(fix(EN, "teh"), None);
        assert_eq!(fix(EN, "HRLLO"), None);
        assert_eq!(fix(EN, "hrlLo"), None);
        // worj: work and worm are both one slip away and about as common.
        assert_eq!(fix(EN, "worj"), None);
        // helo: hello or help.
        assert_eq!(fix(EN, "helo"), None);
        // Nothing close.
        assert_eq!(fix(EN, "zxcvb"), None);
    }
}
