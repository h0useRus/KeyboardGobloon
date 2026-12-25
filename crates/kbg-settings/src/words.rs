//! The user's own words, which stay as typed, and replacements for what they type.

use serde::{Deserialize, Serialize};

/// `[words]` in settings.gob.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Words {
    /// Never fixed, in any case: names, slang, terms no dictionary has.
    pub own: Vec<String>,
    /// What is typed and what it becomes as the word ends: `["(c)", "©"]`.
    pub replace: Vec<(String, String)>,
}

impl Words {
    /// `text` as a word of the lists: without spaces around it; `None` when it is empty or not one
    /// word.
    pub fn word(text: &str) -> Option<String> {
        let text = text.trim();
        let one = !text.is_empty() && !text.contains(|c: char| c.is_whitespace() || c.is_control());
        one.then(|| text.to_string())
    }

    /// What a replacement types: one line, as a line break would be an Enter key.
    pub fn replacement(text: &str) -> Option<String> {
        let line = text.split(|c: char| c.is_control()).collect::<Vec<_>>();
        let line = line.join(" ").trim().to_string();
        (!line.is_empty()).then_some(line)
    }

    /// Adds an own word; false when it is not one word or is there already.
    pub fn add(&mut self, text: &str) -> bool {
        let Some(word) = Self::word(text) else {
            return false;
        };
        let known = word.to_lowercase();
        if self.own.iter().any(|w| w.to_lowercase() == known) {
            return false;
        }
        self.own.push(word);
        true
    }

    /// Adds a replacement, or gives an existing one its new text; false when either side is
    /// missing or nothing would change.
    pub fn add_replacement(&mut self, from: &str, to: &str) -> bool {
        let (Some(from), Some(to)) = (Self::word(from), Self::replacement(to)) else {
            return false;
        };
        if from == to {
            return false;
        }
        match self.replace.iter_mut().find(|(f, _)| *f == from) {
            Some(pair) => pair.1 = to,
            None => self.replace.push((from, to)),
        }
        true
    }

    /// Values one by one, for a file with a broken one: the others stay.
    pub(crate) fn from_table(table: &toml::Table) -> Self {
        fn list<T: serde::de::DeserializeOwned>(table: &toml::Table, name: &str) -> Vec<T> {
            match table.get(name) {
                Some(toml::Value::Array(values)) => values
                    .iter()
                    .filter_map(|v| v.clone().try_into().ok())
                    .collect(),
                _ => Vec::new(),
            }
        }
        Self {
            own: list(table, "own"),
            replace: list(table, "replace"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    #[test]
    fn adds_words_and_replacements() {
        let mut words = Words::default();
        assert!(words.add(" Гоблун "));
        assert!(!words.add("гоблун"));
        assert!(!words.add("two words") && !words.add("  "));
        assert_eq!(words.own, ["Гоблун"]);
        assert!(words.add_replacement("(c)", "©"));
        assert!(words.add_replacement("omw", "on my\nway "));
        assert!(words.add_replacement("(c)", "Copyright"));
        assert!(!words.add_replacement("a b", "c") && !words.add_replacement("x", " "));
        assert!(!words.add_replacement("x", "x"));
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            words.replace,
            [pair("(c)", "Copyright"), pair("omw", "on my way")]
        );
    }

    #[test]
    fn round_trip_and_broken_values() {
        let mut s = Settings::default();
        s.words.add("Gobloon");
        s.words.add_replacement("->", "→");
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(Settings::parse(&text), s, "{text}");
        let s = Settings::parse(
            "theme = 1\n[words]\nown = [\"a\", 5]\nreplace = [[\"x\", \"y\"], [\"z\"]]\n",
        );
        assert_eq!(s.words.own, ["a"]);
        assert_eq!(s.words.replace, [("x".to_string(), "y".to_string())]);
    }
}
