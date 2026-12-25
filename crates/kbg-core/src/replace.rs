//! The user's replacements: `omw` becomes `on my way`, `(c)` becomes `©` as the word ends.

use crate::engine::Layouts;
use crate::keys::{LayoutId, Stroke};

/// Punctuation that may follow the word: `omw,`.
const AFTER: &str = ".,!?;:";

#[derive(Default)]
pub(crate) struct Replacements(Vec<(String, String)>);

impl Replacements {
    pub fn new(pairs: &[(String, String)]) -> Self {
        // A list written by hand: a line break would be an Enter key.
        let pairs = pairs.iter().filter_map(|(from, to)| {
            Some((
                kbg_settings::Words::word(from)?,
                kbg_settings::Words::replacement(to)?,
            ))
        });
        Self(pairs.collect())
    }

    /// What `word`, shown in `layout`, becomes.
    pub fn find(&self, word: &[Stroke], layout: LayoutId, layouts: &dyn Layouts) -> Option<String> {
        if self.0.is_empty() {
            return None;
        }
        // One character per key, as the engine counts them.
        let typed = layouts
            .render(layout, word)
            .filter(|t| t.chars().count() == word.len())?;
        self.text(&typed, |_| true).or_else(|| {
            // `(c)` typed in Russian is `(с)` with another letter. Only what has a symbol in it:
            // the letters of a word alone are another word there.
            layouts
                .installed()
                .into_iter()
                .filter(|&l| l != layout)
                .find_map(|l| {
                    let symbols = |from: &str| from.contains(|c: char| !c.is_alphanumeric());
                    self.text(&layouts.render(l, word)?, symbols)
                })
        })
    }

    /// The replacement for `typed`, of those whose word `allowed` accepts.
    fn text(&self, typed: &str, allowed: impl Fn(&str) -> bool) -> Option<String> {
        if let Some(text) = self.exact(typed, &allowed) {
            return Some(text);
        }
        let word = typed.trim_end_matches(|c| AFTER.contains(c));
        let after = &typed[word.len()..];
        if after.is_empty() {
            return None;
        }
        self.exact(word, &allowed).map(|text| text + after)
    }

    /// As it is in the list, or `Omw` for `omw`: a capital letter for a capital letter.
    fn exact(&self, typed: &str, allowed: &impl Fn(&str) -> bool) -> Option<String> {
        let mut list = self.0.iter().filter(|(from, _)| allowed(from));
        if let Some((_, to)) = list.clone().find(|(from, _)| from == typed) {
            return Some(to.clone());
        }
        list.find(|(from, _)| capital(from) == typed)
            .map(|(_, to)| capital(to))
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{EN, Fake, RU, strokes};

    fn find(layout: LayoutId, typed: &str) -> Option<String> {
        let pairs = [("omw", "on my way"), ("-c", "©"), ("тк", "так как")];
        let pairs = pairs.map(|(a, b)| (a.to_string(), b.to_string()));
        Replacements::new(&pairs).find(&strokes(layout, typed), layout, &Fake::new(layout))
    }

    #[test]
    fn replaces_whole_words() {
        assert_eq!(find(EN, "omw").as_deref(), Some("on my way"));
        assert_eq!(find(EN, "Omw").as_deref(), Some("On my way"));
        assert_eq!(find(EN, "omw,").as_deref(), Some("on my way,"));
        assert_eq!(find(RU, "тк").as_deref(), Some("так как"));
        assert_eq!(find(EN, "omws"), None);
        assert_eq!(find(EN, "OMW"), None);
    }

    #[test]
    fn symbols_work_in_every_layout() {
        // The C key in Russian types `с`.
        assert_eq!(find(EN, "-c").as_deref(), Some("©"));
        assert_eq!(find(RU, "-с").as_deref(), Some("©"));
        // `omw` in Russian is `щьц`, `тк` in English `nr`: words of their own.
        assert_eq!(find(RU, "щьц"), None);
        assert_eq!(find(EN, "nr"), None);
    }

    #[test]
    fn a_line_break_never_becomes_enter() {
        let r = Replacements::new(&[("hi".into(), "a\nb".into()), ("x y".into(), "z".into())]);
        assert_eq!(r.0, [("hi".to_string(), "a b".to_string())]);
    }
}
