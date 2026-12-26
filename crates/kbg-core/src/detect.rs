//! Wrong-layout detection: the last word's keys are shown in every layout that has a language
//! pack, and each rendering is scored by its pack (a dictionary word, or how familiar its letter
//! runs are). The detector only answers when another layout clearly wins; a word it is unsure
//! about stays as typed. The thresholds are tuned on the real packs with eval.rs (2026-10-31: en, ru,
//! es, fr, de, pl in pairs, top 50 000 words weighted by use: false switches at most 0.021%, wrong
//! layout caught 95.6-99.6% wherever the layouts type different letters).

use std::collections::HashSet;
use std::sync::Arc;

use crate::engine::Layouts;
use crate::keys::{LayoutId, Stroke};
use crate::pack::Pack;

/// Shorter words are too ambiguous to judge.
const MIN_LETTERS: usize = 3;
/// When neither rendering is a dictionary word, the other one needs this many letters...
const MIN_LETTERS_UNKNOWN: usize = 4;
/// ... must look this much more like its language (bits per letter) ...
const MARGIN: f32 = 2.5;
/// ... and must look like a word at all.
const MAX_COST: f32 = 6.0;
/// When both renderings are dictionary words, the other one must be this much more common
/// (Zipf x 10: 20 = a hundred times): `the` typed in Russian is `еру`, a rare word form.
const FREQ_MARGIN: u64 = 20;
/// A dictionary word at least this common (Zipf x 10) wins over a non-word however familiar its
/// letters look: `тут` typed in English is `nen`.
const FREQ_COMMON: u64 = 40;
/// A short word goes along with the next word when it is this much more common there (Zipf x 10:
/// 5 = about three times): the next word already tells the language. `у` (6.6) typed in English
/// is `e` (5.3); `I` (7.1) typed in Russian is `Ш` (4.4); `я` (6.9) stays rather than become `z`.
const SHORT_MARGIN: u64 = 5;

/// A three-letter word that is rarer than this (Zipf x 10) in the other language does not switch
/// alone: `cfg` typed in English is `сап`.
const FREQ_SHORT: u64 = 35;
/// Capitals up to this long may be an acronym: `TLS` typed in English is `ЕДЫ`.
const MAX_ACRONYM: usize = 4;

/// What the detector makes of a word that ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Stay,
    /// Maybe the wrong layout: the next word decides ([`Detector::follows`]).
    Wait,
    /// It was meant to be typed in this layout.
    Switch(LayoutId),
}

pub struct Detector {
    packs: Vec<(LayoutId, Arc<Pack>)>,
    /// The user's own words, in small letters: they stay as typed.
    own: HashSet<String>,
}

/// How a rendering fits a pack.
struct Score {
    /// A dictionary word.
    hit: bool,
    /// Its frequency (Zipf x 10, 0 = rare or unknown).
    freq: u64,
    /// Bits per letter; infinite when a letter is not in the alphabet.
    cost: f32,
    letters: usize,
}

impl Detector {
    /// `packs`: the installed layouts that have a language pack.
    pub fn new(packs: Vec<(LayoutId, Arc<Pack>)>) -> Self {
        Self {
            packs,
            own: HashSet::new(),
        }
    }

    /// The user's own words: never fixed, and known when typed in the wrong layout.
    pub fn set_own_words<'a>(&mut self, words: impl IntoIterator<Item = &'a str>) {
        self.own = words.into_iter().map(str::to_lowercase).collect();
    }

    /// Whether `text` is one of the user's own words, with or without punctuation around it.
    pub(crate) fn is_own(&self, text: &str) -> bool {
        if self.own.is_empty() {
            return false;
        }
        let text = text.to_lowercase();
        self.own.contains(&text)
            || self
                .own
                .contains(text.trim_matches(|c: char| !c.is_alphanumeric()))
    }

    /// The pack of `layout`'s language.
    pub(crate) fn pack(&self, layout: LayoutId) -> Option<&Pack> {
        self.packs
            .iter()
            .find(|(l, _)| *l == layout)
            .map(|(_, p)| &**p)
    }

    /// The layouts with a pack.
    pub(crate) fn layouts(&self) -> impl Iterator<Item = LayoutId> {
        self.packs.iter().map(|(l, _)| *l)
    }

    /// The packs of the other layouts' languages.
    pub(crate) fn packs_but(&self, layout: LayoutId) -> impl Iterator<Item = &Pack> {
        self.packs
            .iter()
            .filter(move |(l, _)| *l != layout)
            .map(|(_, p)| &**p)
    }

    /// The layout `word` was meant to be typed in, when it is not `current`.
    pub fn detect(
        &self,
        word: &[Stroke],
        current: LayoutId,
        layouts: &dyn Layouts,
    ) -> Option<LayoutId> {
        match self.judge(word, current, layouts) {
            Verdict::Switch(layout) => Some(layout),
            Verdict::Stay | Verdict::Wait => None,
        }
    }

    /// Whether `word`, typed in `current`, belongs to another layout.
    pub fn judge(&self, word: &[Stroke], current: LayoutId, layouts: &dyn Layouts) -> Verdict {
        if let Some(verdict) = self.judge_own(word, current, layouts) {
            return verdict;
        }
        // Judged first: `эту` typed in English is `'ne`, with two letters only.
        match self.judge_long(word, current, layouts) {
            Some(verdict) => verdict,
            None if self.short(word, current, layouts) => Verdict::Wait,
            None => Verdict::Stay,
        }
    }

    /// The user's own words stay; typed in the wrong layout they are moved, unless they are a word
    /// there too.
    fn judge_own(
        &self,
        word: &[Stroke],
        current: LayoutId,
        layouts: &dyn Layouts,
    ) -> Option<Verdict> {
        if self.own.is_empty() {
            return None;
        }
        let typed = layouts.render(current, word)?;
        if self.is_own(&typed) {
            return Some(Verdict::Stay);
        }
        if word.len() < MIN_LETTERS || score(self.pack(current)?, &typed).hit {
            return None;
        }
        self.layouts()
            .filter(|&l| l != current)
            .find(|&l| layouts.render(l, word).is_some_and(|t| self.is_own(&t)))
            .map(Verdict::Switch)
    }

    fn judge_long(
        &self,
        word: &[Stroke],
        current: LayoutId,
        layouts: &dyn Layouts,
    ) -> Option<Verdict> {
        // Without a pack for the current layout there is nothing to compare against.
        let (_, pack) = self.packs.iter().find(|(l, _)| *l == current)?;
        let typed = layouts.render(current, word)?;
        let camel = camel_case(&typed);
        // `2nd` or `mp3` stay, but AZERTY types é, è, ç, à on the digit keys: `été` in US is `2t2`.
        let digits = typed.chars().any(|c| c.is_ascii_digit());
        let here = score(pack, &typed);
        let mut best: Option<(LayoutId, Score)> = None;
        for (layout, pack) in self.packs.iter().filter(|(l, _)| *l != current) {
            // The same text in another layout (Spanish and US letters): nothing to fix there.
            let Some(text) = layouts.render(*layout, word).filter(|t| *t != typed) else {
                continue;
            };
            let other = score(pack, &text);
            let better = match &best {
                None => true,
                Some((_, b)) => (other.hit, other.freq, -other.cost) > (b.hit, b.freq, -b.cost),
            };
            // `sHg` is `سأل`: Arabic has letters on Shift, but no capitals. Any other `camelCase`
            // stays.
            if camel && !(other.hit && other.freq >= FREQ_COMMON && !has_case(&text)) {
                continue;
            }
            let sure = other.hit || !digits;
            if other.letters >= MIN_LETTERS && other.cost.is_finite() && sure && better {
                best = Some((*layout, other));
            }
        }
        let (layout, other) = best?;
        // Keys count too: Arabic has two letters on one (`big` is `لاهل`).
        let whole = other.letters >= here.letters.min(word.len());
        let wins = if here.hit && here.letters < MIN_LETTERS && odd_marks(&typed) {
            // `всё` typed in English is ``dc` ``: that is no two-letter word.
            other.hit && other.freq >= FREQ_COMMON && other.letters >= word.len()
        } else if here.hit {
            // `беру` typed right is `,the` in English: a word does not become a shorter one with
            // punctuation.
            other.hit && other.freq >= here.freq + FREQ_MARGIN && whole
        } else if other.hit {
            other.cost < here.cost || other.freq >= FREQ_COMMON
        } else {
            // `github.com` or `index.html`: the parts look like this language, only the dot is no
            // letter of it.
            let cost = if here.cost.is_finite() {
                here.cost
            } else {
                parts_cost(pack, &typed)
            };
            other.letters >= MIN_LETTERS_UNKNOWN
                && other.cost <= MAX_COST
                && cost - other.cost >= MARGIN
        };
        if !wins {
            return None;
        }
        if !here.hit && other.hit {
            let rare = other.letters == MIN_LETTERS && other.freq < FREQ_SHORT;
            if rare || acronym(&typed) {
                return Some(Verdict::Wait);
            }
            // `htat` is a slip in `that` rather than the rare `рефе`.
            if other.freq < FREQ_COMMON && self.typo(word, current, layouts).is_some() {
                return None;
            }
        }
        Some(Verdict::Switch(layout))
    }

    /// Too short for [`Detector::detect`] to judge on its own (`I` typed in Russian is `Ш`):
    /// such words are judged with the next word instead ([`Detector::follows`]).
    pub fn short(&self, word: &[Stroke], layout: LayoutId, layouts: &dyn Layouts) -> bool {
        layouts.render(layout, word).is_some_and(|text| {
            let letters = text
                .trim_matches(|c: char| !c.is_alphanumeric())
                .chars()
                .count();
            (1..MIN_LETTERS).contains(&letters)
        })
    }

    /// A short word typed in `from` right before a word the detector moved to `to`: it goes along
    /// when it is a word of `to`'s language and clearly not one of `from`'s (`я` stays `я`
    /// before an English word typed in Russian, `Ш` becomes `I`).
    pub fn follows(
        &self,
        word: &[Stroke],
        from: LayoutId,
        to: LayoutId,
        layouts: &dyn Layouts,
    ) -> bool {
        let Some((_, to_pack)) = self.packs.iter().find(|(l, _)| *l == to) else {
            return false;
        };
        let (Some(here), Some(there)) = (layouts.render(from, word), layouts.render(to, word))
        else {
            return false;
        };
        // `2` stays `2`, also where AZERTY types `é` with that key.
        if here == there || self.is_own(&here) || here.chars().any(|c| c.is_ascii_digit()) {
            return false;
        }
        let other = score(to_pack, &there);
        if !other.hit {
            return false;
        }
        match self.packs.iter().find(|(l, _)| *l == from) {
            Some((_, from_pack)) => {
                let typed = score(from_pack, &here);
                // `هو` typed right is `i,` in English: a word does not become a shorter one with
                // punctuation.
                !typed.hit
                    || other.letters >= typed.letters.min(word.len())
                        && other.freq >= typed.freq + SHORT_MARGIN
            }
            None => true,
        }
    }
}

/// Scores the letters of `text` (punctuation around them is left out, digits are not).
fn score(pack: &Pack, text: &str) -> Score {
    let core = text
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    let cost = pack.letter_cost(&core).unwrap_or(f32::INFINITY);
    let freq = pack.frequency(&core).filter(|_| cost.is_finite());
    Score {
        hit: freq.is_some(),
        freq: freq.unwrap_or(0),
        cost,
        letters: core.chars().count(),
    }
}

/// Bits per letter of the runs of `pack`'s letters in `text`, other characters left out; infinite
/// without any.
fn parts_cost(pack: &Pack, text: &str) -> f32 {
    let text = text.to_lowercase();
    let (mut sum, mut symbols) = (0.0, 0.0);
    for part in text
        .split(|c| !pack.has_letter(c))
        .filter(|p| !p.is_empty())
    {
        // The end of a part counts as one more symbol, as in `letter_cost`.
        let n = part.chars().count() as f32 + 1.0;
        sum += pack.letter_cost(part).unwrap_or(f32::INFINITY) * n;
        symbols += n;
    }
    if symbols > 0.0 {
        sum / symbols
    } else {
        f32::INFINITY
    }
}

/// A few capitals and nothing else: `TLS`, `(GTK)`.
fn acronym(text: &str) -> bool {
    let core = text.trim_matches(|c: char| !c.is_alphanumeric());
    core.chars().count() <= MAX_ACRONYM && core.chars().all(char::is_uppercase)
}

/// Has a mark where no text has it: before a word anything but quotes, brackets and signs, after it
/// anything but those and the marks that end a part of a sentence.
fn odd_marks(text: &str) -> bool {
    let word = |c: char| c.is_alphanumeric();
    let before = text.split(word).next().unwrap_or_default();
    let after = text.rsplit(word).next().unwrap_or_default();
    before.contains(|c| !"\"'([{<«“‘*_@#$-/".contains(c))
        || after.contains(|c| !"\"')]}>»”’*_.,!?;:%-/".contains(c))
}

/// The script has capitals (Arabic has none).
fn has_case(text: &str) -> bool {
    text.chars().any(|c| c.is_lowercase() || c.is_uppercase())
}

/// `camelCase` or `snake_Case`-like identifiers: a capital after a small letter.
fn camel_case(text: &str) -> bool {
    let mut lower = false;
    text.chars().any(|c| {
        let camel = lower && c.is_uppercase();
        lower = c.is_lowercase();
        camel
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fake::{EN, Fake, RU, strokes};
    use crate::pack::tests::{EN_LETTERS, RU_LETTERS, pack};

    pub fn detector() -> Detector {
        let en = pack(
            "en",
            EN_LETTERS,
            "the 900\ni 800\na 700\nhello 50\nthere 40\nworld 30\nother 20\nhouse 20\nmother 10\nnothing 10\ncat 10\n",
        );
        let ru = pack(
            "ru",
            RU_LETTERS,
            "я 600\nв 700\nи 800\nпривет 50\nмир 40\nкот 30\nлюблю 20\nдом 20\nпривета 10\nприветы 10\nкотик 10\nкотики 10\nработа 10\n",
        );
        Detector::new(vec![(EN, Arc::new(en)), (RU, Arc::new(ru))])
    }

    fn detect(current: crate::LayoutId, typed: &str) -> Option<crate::LayoutId> {
        let fake = Fake::new(current);
        detector().detect(&strokes(current, typed), current, &fake)
    }

    #[test]
    fn dictionary_words_in_the_wrong_layout() {
        assert_eq!(detect(EN, "ghbdtn"), Some(RU));
        // Привет. (the RU full stop is the US slash key)
        assert_eq!(detect(EN, "Ghbdtn/"), Some(RU));
        assert_eq!(detect(EN, "rjn"), Some(RU));
        // Russian letters on the punctuation keys of the US layout.
        assert_eq!(detect(EN, "k.,k."), Some(RU));
        assert_eq!(detect(RU, "руддщ"), Some(EN));
    }

    #[test]
    fn right_words_stay() {
        assert_eq!(detect(EN, "hello"), None);
        assert_eq!(detect(RU, "привет"), None);
        assert_eq!(detect(RU, "кот"), None);
    }

    #[test]
    fn doubtful_words_wait_for_the_next() {
        let judge = |current, typed: &str| {
            detector().judge(&strokes(current, typed), current, &Fake::new(current))
        };
        assert_eq!(judge(EN, "rjn"), Verdict::Switch(RU));
        // КОТ in capitals may be an acronym of the other language, КОТИК is too long for one.
        assert_eq!(judge(EN, "RJN"), Verdict::Wait);
        assert_eq!(judge(EN, "RJNBR"), Verdict::Switch(RU));
        assert_eq!(judge(EN, "lf"), Verdict::Wait);
        // люблю: only two letters of it are letters in English.
        assert_eq!(judge(EN, "k.,k."), Verdict::Switch(RU));
        assert_eq!(judge(EN, "cat"), Verdict::Stay);
    }

    #[test]
    fn unknown_words_by_their_letters() {
        // приветик: not in the dictionary, but made of Russian letter runs.
        assert_eq!(detect(EN, "ghbdtnbr"), Some(RU));
        // Not a word in either language.
        assert_eq!(detect(EN, "qwzx"), None);
    }

    #[test]
    fn short_numeric_and_code_words_stay() {
        assert_eq!(detect(EN, "lf"), None); // да
        assert_eq!(detect(EN, "ghbdtn2"), None);
        assert_eq!(detect(EN, "ghbDtn"), None);
    }

    #[test]
    fn short_words_follow_only_when_they_are_words_there() {
        let d = detector();
        let follows =
            |from, to, typed: &str| d.follows(&strokes(from, typed), from, to, &Fake::new(from));
        // I typed in Russian, a typed in Russian.
        assert!(d.short(&strokes(RU, "Ш"), RU, &Fake::new(RU)));
        assert!(follows(RU, EN, "Ш"));
        assert!(follows(RU, EN, "ф"));
        // я and в are Russian words: they stay before an English word typed in Russian.
        assert!(!follows(RU, EN, "я"));
        assert!(!follows(RU, EN, "в"));
        // в typed in English is d: not an English word, so it goes along to Russian.
        assert!(follows(EN, RU, "d"));
        assert!(!d.short(&strokes(EN, "cat"), EN, &Fake::new(EN)));
    }

    #[test]
    fn layouts_without_a_pack_are_never_left() {
        let fake = Fake::new(EN);
        let ru_only = Detector::new(
            detector()
                .packs
                .into_iter()
                .filter(|(l, _)| *l == RU)
                .collect(),
        );
        assert_eq!(ru_only.detect(&strokes(EN, "ghbdtn"), EN, &fake), None);
    }

    #[test]
    fn layouts_typing_the_same_text_are_not_candidates() {
        // A Latin layout whose keys type what US keys type; its pack lacks the English word.
        let es = LayoutId(0x040A_040A);
        let fake = Fake::new(es);
        let mut packs = detector().packs;
        packs.push((
            es,
            Arc::new(pack(
                "es",
                EN_LETTERS,
                "hola 50
casa 40
",
            )),
        ));
        let detector = Detector::new(packs);
        assert_eq!(detector.detect(&strokes(EN, "hello"), es, &fake), None);
        assert_eq!(detector.detect(&strokes(EN, "ghbdtn"), es, &fake), Some(RU));
    }
}
