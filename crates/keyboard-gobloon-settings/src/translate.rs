//! The selected text in another language, by the language model the user chose. The app picks the
//! language itself: the last one the user picked, or for a text that is in it already the other
//! one of the pair. The popup (edit.rs) shows the result and lets the user pick another.

use std::collections::HashMap;

use kbg_settings::{Language, Settings};

use crate::prompt;

/// The language of `text` by its letters and commonest words; `None` when they do not tell.
pub fn language_of(text: &str) -> Option<&'static str> {
    let words = |of: fn(char) -> bool| {
        text.split(|c: char| !c.is_alphabetic())
            .filter(|w| w.contains(of))
            .count()
    };
    let cyrillic = words(|c| ('\u{400}'..='\u{4ff}').contains(&c));
    let arabic = words(|c| ('\u{620}'..='\u{6ff}').contains(&c));
    let latin = words(is_latin);
    let most = cyrillic.max(arabic).max(latin);
    if most == 0 {
        return None;
    }
    // A foreign name does not decide; as many Latin words are programs' names in the other text.
    if most == cyrillic {
        return Some(if crate::edit::russian(text) {
            "ru"
        } else {
            "uk"
        });
    }
    if most == arabic {
        return Some(if text.contains(|c: char| "پچژگکی".contains(c)) {
            "fa"
        } else {
            "ar"
        });
    }
    let text: String = text
        .chars()
        .map(|c| if is_latin(c) { c } else { ' ' })
        .collect();
    // Letters only one of the languages has count as one more of its words.
    let own = [
        ("pl", "ąćęłńśźż"),
        ("de", "ßäöü"),
        ("es", "ñ"),
        ("fr", "çœèêàùû"),
    ];
    let low = text.to_lowercase();
    let (languages, english) = prompt::common_words(&text);
    let best = languages
        .into_iter()
        .map(|(code, _, words)| {
            let letters = own
                .iter()
                .any(|(c, l)| *c == code && low.contains(|c| l.contains(c)));
            (code, words + usize::from(letters))
        })
        .max_by_key(|(_, score)| *score)?;
    // One word alone may be English too (`do`, `die`): it needs a letter English does not have.
    let least = if text.is_ascii() { 2 } else { 1 };
    let sure = low
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| ENGLISH.contains(w))
        .count();
    if best.1 >= least && best.1 > english.max(sure) {
        Some(best.0)
    } else {
        // Italian and Swedish are neither.
        (sure > 0).then_some("en")
    }
}

/// English words that are no common word of another language, as `in`, `to` or `me` are.
const ENGLISH: [&str; 40] = [
    "the", "is", "of", "for", "my", "and", "it", "with", "how", "what", "not", "this", "you",
    "are", "we", "have", "please", "thanks", "thank", "was", "be", "can", "will", "that", "your",
    "from", "at", "hello", "where", "when", "there", "they", "he", "she", "don", "would", "could",
    "about", "his", "our",
];

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || ('\u{c0}'..='\u{17f}').contains(&c) && c.is_alphabetic()
}

/// What `text` is translated into unless the user picks another language.
pub fn target(settings: &Settings, text: &str) -> Language {
    let own = kbg_platform::user_language();
    let own = own.as_deref().and_then(Language::from_id);
    choose(settings, own, text)
}

fn choose(settings: &Settings, own: Option<Language>, text: &str) -> Language {
    let source = language_of(text);
    [
        Some(settings.translate_to),
        settings.translate_back,
        own,
        Some(Language::En),
        Some(Language::Es),
    ]
    .into_iter()
    .flatten()
    .find(|l| Some(l.id()) != source)
    .unwrap_or_default()
}

/// Keeps `picked` for the next text in the same language as `text`: a pair of languages works
/// both ways after one pick in each.
pub fn remember(settings: &mut Settings, text: &str, picked: Language) {
    let source = language_of(text);
    if source == Some(picked.id()) {
        // Our guess of its language was wrong, or the user only tries something.
        return;
    }
    if source == Some(settings.translate_to.id()) {
        settings.translate_back = Some(picked);
    } else {
        settings.translate_to = picked;
    }
}

/// What the model is told, from the `rules` of edit.toml.
pub fn rule(rules: &str, to: Language) -> String {
    let rules: HashMap<String, String> = toml::from_str(rules).unwrap_or_default();
    let get = |name: &str| rules.get(name).map(|r| r.trim()).unwrap_or_default();
    let name = match to {
        Language::En => "English",
        Language::Ru => "Russian",
        Language::Es => "Spanish",
        Language::Fr => "French",
        Language::De => "German",
        Language::Pl => "Polish",
        Language::Ar => "Arabic",
        Language::Fa => "Persian (Farsi)",
    };
    let translate = get("translate").replace("{language}", name);
    format!("{} {translate}", get("translate_common"))
}

/// Numbers and code words that got lost or were made up, for the user to look at.
pub fn doubtful(source: &str, result: &str) -> Vec<String> {
    let mut words = prompt::doubtful(&western_digits(source), &western_digits(result));
    words.retain(|w| !prompt::is_date(w));
    words
}

/// Arabic and Persian digits as `0`-`9`.
fn western_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_of_a_text() {
        for (text, code) in [
            ("Where is the report?", "en"),
            ("Где отчёт?", "ru"),
            ("Де звіт і лист?", "uk"),
            ("Ask Иван about the new report", "en"),
            ("Обнови Windows и Office", "ru"),
            ("Ich komme mit dem Bericht zu dir", "de"),
            ("Schöne Grüße", "de"),
            ("Mañana", "es"),
            ("Disculpe, llegaré con 20 minutos de retraso.", "es"),
            ("Merci pour votre aide, vous m'avez beaucoup aidé !", "fr"),
            (
                "Votre compte sera fermé le 30 juin à moins que vous ne répondiez.",
                "fr",
            ),
            ("Dziękuję", "pl"),
            ("Très bien", "fr"),
            ("We met at the Café Müller near my office today", "en"),
            ("أين التقرير", "ar"),
            ("گزارش کجاست", "fa"),
        ] {
            assert_eq!(language_of(text), Some(code), "{text}");
        }
        for unknown in [
            "12:30, 5 %",
            "Dove sei? Ci vediamo domani",
            "Sono in ritardo",
            "Hola amigo, gracias",
            "Do better",
        ] {
            assert_eq!(language_of(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn a_pair_works_both_ways() {
        let mut s = Settings::default();
        let ru = Some(Language::Ru);
        assert_eq!(choose(&s, ru, "Где отчёт?"), Language::En);
        assert_eq!(choose(&s, ru, "Where is the report?"), Language::Ru);
        // An English speaker with nothing picked yet.
        assert_eq!(
            choose(&s, Some(Language::En), "Where is the report?"),
            Language::Es
        );
        // Picked for an English text: a German one still goes into English.
        remember(&mut s, "Where is the report?", Language::De);
        assert_eq!(choose(&s, ru, "Where is it?"), Language::De);
        assert_eq!(choose(&s, ru, "Schöne Grüße"), Language::En);
        // Picked for a Russian text.
        remember(&mut s, "Где отчёт?", Language::Fr);
        assert_eq!(choose(&s, ru, "Как дела?"), Language::Fr);
        // Nobody knows which language that is: into the picked one, and a pick is kept.
        let mut fresh = Settings::default();
        let hola = "Hola amigo, gracias";
        assert_eq!(choose(&fresh, Some(Language::En), hola), Language::En);
        remember(&mut fresh, hola, Language::Ru);
        assert_eq!(choose(&fresh, ru, hola), Language::Ru);
        // The text's own language is nothing to remember.
        let before = s.clone();
        remember(&mut s, "Где отчёт?", Language::Ru);
        assert_eq!(s, before);
    }

    #[test]
    fn the_rule_names_the_language_and_lets_it_change() {
        for to in Language::ALL {
            let rule = rule(include_str!("edit.toml"), to);
            assert!(rule.starts_with("You translate"), "{rule}");
            assert!(!rule.contains('{') && !rule.contains("Keep its language"));
        }
    }

    #[test]
    fn numbers_are_checked_but_days_may_change() {
        assert!(doubtful("by friday, 15 people", "до пятницы, 15 человек").is_empty());
        assert!(doubtful("at 10:30", "في الساعة ١٠:٣٠").is_empty());
        assert_eq!(doubtful("15 people", "50 человек"), ["15", "50"]);
    }

    #[derive(serde::Deserialize)]
    struct Cases {
        t: Vec<Case>,
    }

    #[derive(serde::Deserialize)]
    struct Case {
        to: Language,
        text: String,
        #[serde(default)]
        keep: Vec<String>,
    }

    /// Prints every translation with what is wrong with it: read them too. Needs the model.
    #[test]
    #[ignore = "needs the model"]
    fn measure_translations() {
        use crate::model::{Model, State};
        let cases = include_str!("../../../tools/prompt-eval/translate.toml");
        let cases: Cases = toml::from_str(cases).unwrap();
        let dir = std::env::var_os("KEYBOARD_GOBLOON_DATA")
            .map(std::path::PathBuf::from)
            .or_else(kbg_platform::default_data_dir)
            .unwrap();
        let model = Model::start(&dir, &Settings::default()).unwrap();
        let ctx = eframe::egui::Context::default();
        let mut clean = 0;
        for case in &cases.t {
            let start = std::time::Instant::now();
            let source = case.text.trim();
            let rule = rule(include_str!("edit.toml"), case.to);
            let answer = model.ask(&rule, source, &ctx);
            while !matches!(answer.state(), State::Done | State::Failed) {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let out = answer.text();
            let out = out.trim();
            let mut bad = Vec::new();
            if answer.state() == State::Failed {
                bad.push("failed".to_string());
            }
            let language = language_of(out);
            if language != Some(case.to.id()) {
                bad.push(format!("language {language:?}"));
            }
            if out.lines().count() != source.lines().count() {
                bad.push("lines".into());
            }
            bad.extend(
                doubtful(source, out)
                    .iter()
                    .map(|d| format!("doubtful {d:?}")),
            );
            let lost = case.keep.iter().filter(|k| !out.contains(k.as_str()));
            bad.extend(lost.map(|k| format!("lost {k:?}")));
            clean += usize::from(bad.is_empty());
            println!(
                "### {} {:.1} s {bad:?}\n{source}\n->\n{out}",
                case.to.id(),
                start.elapsed().as_secs_f32()
            );
        }
        println!("clean {clean}/{}", cases.t.len());
    }
}
