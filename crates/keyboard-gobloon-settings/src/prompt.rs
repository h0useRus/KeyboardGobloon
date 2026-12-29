//! A rough prompt made ready for an AI assistant. The model on this computer only sorts it into
//! lines (what to do, facts, limits, the form of the answer: prompt.toml); the version for each
//! assistant is built from them here. So one answer serves all of them, the structure is always
//! right, and pasted text or code is taken from the source, never from the model.

use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::{Value, json};

const RULES: &str = include_str!("prompt.toml");

/// Whom the prompt is for.
pub use kbg_settings::PromptTarget as Target;

#[derive(Deserialize)]
struct Rules {
    rules: String,
    language: String,
    language_ru: String,
    language_other: String,
    /// By language code.
    #[serde(flatten)]
    examples: HashMap<String, Vec<Example>>,
}

#[derive(Deserialize)]
struct Example {
    rough: String,
    lines: String,
}

/// The request in `source` and the text pasted with it: paragraphs of their own, or whole
/// sentences after a colon. The request comes first, unless the first paragraph is finished
/// sentences and the last one a line without an end. A wrong guess leaves a part as it was.
fn split(source: &str) -> (&str, &str) {
    let source = source.trim();
    let finished = |t: &str| {
        t.trim_end()
            .ends_with(['.', '!', '?', '…', '"', '»', '}', ';'])
    };
    let words = |t: &str| t.split_whitespace().count();
    if let (Some(first), Some(last)) = (source.find("\n\n"), source.rfind("\n\n")) {
        let (head, tail) = (&source[..first], source[last..].trim());
        let request_last = finished(head)
            && !finished(tail)
            && !tail.contains('\n')
            && (3..words(head)).contains(&words(tail));
        return if request_last {
            (tail, source[..last].trim_end())
        } else {
            (head, source[first..].trim_matches('\n'))
        };
    }
    if let Some((head, text)) = source.split_once(": ")
        && text.starts_with(char::is_uppercase)
        && finished(text)
        && words(text) >= 4
    {
        return (head, text);
    }
    (source, "")
}

/// How many of the commonest words of each language with Latin letters `text` has, and of English.
pub fn common_words(text: &str) -> ([(&'static str, &'static str, usize); 4], usize) {
    const WORDS: [(&str, &str, &[&str]); 4] = [
        (
            "de",
            "German",
            &[
                "und", "der", "die", "das", "ich", "ist", "mit", "für", "ein", "eine", "nicht",
                "bis", "seit", "wie", "auf", "zu", "mir",
            ],
        ),
        (
            "fr",
            "French",
            &[
                "le", "les", "des", "une", "pour", "est", "et", "je", "avec", "pas", "dans", "sur",
                "mon", "ma", "du", "au", "moi",
            ],
        ),
        (
            "es",
            "Spanish",
            &[
                "el", "los", "las", "una", "para", "que", "con", "del", "mi", "por", "es", "y",
                "como", "sin", "un", "en",
            ],
        ),
        (
            "pl",
            "Polish",
            &[
                "w", "na", "z", "do", "jest", "nie", "się", "dla", "że", "jak", "mój", "moja",
                "po", "od", "mi", "mnie", "bez",
            ],
        ),
    ];
    const ENGLISH: &[&str] = &[
        "the", "is", "to", "of", "for", "my", "i", "and", "in", "it", "with", "how", "what", "me",
        "not", "this", "on",
    ];
    let low = text.to_lowercase();
    let count = |list: &[&str]| {
        low.split(|c: char| !c.is_alphabetic())
            .filter(|w| list.contains(w))
            .count()
    };
    (
        WORDS.map(|(code, name, list)| (code, name, count(list))),
        count(ENGLISH),
    )
}

/// The language of a prompt that is neither Russian nor English, by its commonest words. The
/// examples would pull it into English.
fn other_language(text: &str) -> Option<(&'static str, &'static str)> {
    if text
        .to_lowercase()
        .contains(|c: char| ('а'..='ґ').contains(&c))
    {
        return Some(("uk", "Ukrainian"));
    }
    if text.contains(|c: char| "پچژگکی".contains(c)) {
        return Some(("fa", "Persian"));
    }
    if text.contains(|c: char| ('ء'..='ي').contains(&c)) {
        return Some(("ar", "Arabic"));
    }
    let (languages, english) = common_words(text);
    let (code, name, most) = languages.into_iter().max_by_key(|l| l.2)?;
    (most >= 2 && most > english).then_some((code, name))
}

/// What the model is asked for the rough prompt `source` (with `\n` line ends).
pub fn messages(source: &str, russian: bool) -> Value {
    let (text, _) = split(source);
    let rules: Rules = toml::from_str(RULES).expect("prompt.toml is checked by a test");
    let (code, language) = if russian {
        ("ru", rules.language_ru)
    } else if let Some((code, name)) = other_language(text) {
        (code, rules.language_other.replace("{name}", name))
    } else {
        ("en", rules.language)
    };
    let wrap = |t: &str| format!("<rough_prompt>\n{t}\n</rough_prompt>\n{language}");
    let mut out = vec![json!({ "role": "system", "content": rules.rules.trim() })];
    for e in rules.examples.get(code).into_iter().flatten() {
        out.push(json!({ "role": "user", "content": wrap(&e.rough) }));
        out.push(json!({ "role": "assistant", "content": e.lines.trim() }));
    }
    out.push(json!({ "role": "user", "content": wrap(text) }));
    out.into()
}

/// The words that carry the meaning: longer ones, numbers and days.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.chars().count() >= STEM || w.contains(|c: char| c.is_ascii_digit()))
}

/// Words are the same when they begin with the same letters: `поставка`, `поставки`.
const STEM: usize = 4;

/// The words of `source` that `result` does not have in any form.
fn gone<'a>(source: &'a str, result: &str) -> Vec<&'a str> {
    let low = result.to_lowercase();
    let doubtful = doubtful(source, result);
    words(source)
        .filter(|w| {
            let word = w.to_lowercase();
            // `devs` and `developers`: a letter less of the short ones.
            let letters = STEM.min(word.chars().count() - 1);
            let stem: String = word.chars().take(letters).collect();
            let number = w.contains(|c: char| c.is_ascii_digit());
            doubtful.contains(&word) || !number && !low.contains(&stem)
        })
        .collect()
}

/// A sorted prompt.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parts {
    task: String,
    facts: Vec<String>,
    limits: Vec<String>,
    answer: Vec<String>,
    /// Pasted text or code, as it stands in the source.
    text: String,
}

/// The text in `source` that begins with `start`, to the end.
fn pasted(source: &str, start: &str) -> Option<String> {
    let start = start.trim().trim_matches(['"', '«', '»', '“', '”', '…']);
    // The model may stop anywhere in a word or tidy up the end: fewer words still find it.
    let mut words: Vec<&str> = start.split_whitespace().take(5).collect();
    while !words.is_empty() {
        if let Some(at) = find_words(source, &words) {
            // From the very start it would be the request too.
            return (at > 0).then(|| source[at..].trim_end().to_string());
        }
        words.pop();
        if words.len() < 2 {
            break;
        }
    }
    None
}

/// Where `words` follow each other in `source`, whatever spaces are between them.
fn find_words(source: &str, words: &[&str]) -> Option<usize> {
    source.match_indices(words[0]).find_map(|(at, first)| {
        let mut rest = &source[at + first.len()..];
        for word in &words[1..] {
            rest = rest.trim_start().strip_prefix(word)?;
        }
        Some(at)
    })
}

impl Parts {
    /// Reads the model's `lines`, also unfinished ones while it writes.
    pub fn read(source: &str, lines: &str) -> Self {
        let (request, text) = split(source);
        let mut parts = Self {
            text: text.into(),
            ..Self::default()
        };
        for line in lines.lines() {
            let line = line.trim().trim_start_matches(['-', '*', ' ']);
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            // Nothing there, or a rule repeated.
            if value.is_empty() || repeats_a_rule(value) {
                continue;
            }
            match name.trim_matches('*').to_ascii_lowercase().as_str() {
                "task" if parts.task.is_empty() => parts.task = value.into(),
                // A second task is one more thing to do.
                "task" => parts.limits.push(value.into()),
                "fact" => parts.facts.push(own_voice(value)),
                "limit" => parts.limits.push(value.into()),
                "answer" => parts.answer.push(value.into()),
                "text" => {
                    if parts.text.is_empty() {
                        parts.text = pasted(request, value).unwrap_or_default();
                    }
                    // Always last: what follows is the text copied on.
                    break;
                }
                _ => {}
            }
        }
        parts
    }

    /// [`Parts::read`] of the finished `lines`, with what the model passed over put back from the
    /// source, word for word: a text after a colon, or a part of the request.
    pub fn finished(source: &str, lines: &str) -> Self {
        let mut parts = Self::read(source, lines);
        let (request, _) = split(source);
        let result = |parts: &Self| parts.build(Target::Gemini, false);
        let most = |part: &str, gone: usize| gone > 0 && gone * 2 >= words(part).count();
        if parts.text.is_empty()
            && let Some((_, after)) = request.split_once(": ")
            && most(after, gone(after, &result(&parts)).len())
        {
            parts.text = after.trim().into();
        }
        let all = result(&parts);
        for part in request
            .split([',', ';', '\n'])
            .flat_map(|p| p.split(". "))
            .flat_map(|p| p.split(": "))
            .map(str::trim)
        {
            let gone = gone(part, &all);
            let doubtful = doubtful(part, &all);
            let exact = gone.iter().any(|w| doubtful.contains(&w.to_lowercase()));
            // The text after the colon is there already.
            if !parts.text.contains(part) && (exact || most(part, gone.len())) {
                parts.facts.push(sentence(&capital(missing(part, &gone))));
            }
        }
        parts
    }

    /// The model told what to do: without that there is no prompt.
    pub fn has_task(&self) -> bool {
        !self.task.is_empty()
    }

    /// The prompt for `target`. A simple one is the same sentence for all of them.
    pub fn build(&self, target: Target, russian: bool) -> String {
        let list = |items: &[String]| -> String {
            let lines: Vec<String> = items.iter().map(|i| format!("- {i}")).collect();
            lines.join("\n")
        };
        let answer = self.answer.join(" ");
        let extras = [&self.facts, &self.limits]
            .iter()
            .map(|l| l.len())
            .sum::<usize>()
            + usize::from(!answer.is_empty());
        // Up to two short extras read better as sentences.
        let short = extras <= 2;
        let task = if short {
            [
                std::slice::from_ref(&self.task),
                &self.facts[..],
                &self.limits,
                &self.answer,
            ]
            .concat()
            .iter()
            .map(|s| sentence(s))
            .collect::<Vec<_>>()
            .join(" ")
        } else {
            self.task.clone()
        };
        if short && self.text.is_empty() {
            return task;
        }
        let (facts, limits, answer) = if short {
            Default::default()
        } else {
            (list(&self.facts), list(&self.limits), answer)
        };
        let sections = match target {
            Target::Claude => ["task", "context", "constraints", "output_format", "text"],
            Target::ChatGpt if russian => [
                "Задача",
                "Контекст",
                "Ограничения",
                "Формат ответа",
                "Текст",
            ],
            Target::ChatGpt => ["Task", "Context", "Constraints", "Output format", "Text"],
            Target::Gemini => [""; 5],
        };
        let bodies = [task, facts, limits, answer, self.text.clone()];
        if target == Target::Gemini {
            // Its guide: short and direct, the material before the request.
            let [task, facts, limits, answer, text] = bodies;
            let list: Vec<String> = [facts, limits]
                .into_iter()
                .chain((!answer.is_empty()).then(|| format!("- {answer}")))
                .filter(|b| !b.is_empty())
                .collect();
            let text = (!text.is_empty()).then(|| format!("<text>\n{text}\n</text>\n"));
            return [text, Some(task), Some(list.join("\n"))]
                .into_iter()
                .flatten()
                .filter(|b| !b.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
        }
        sections
            .iter()
            .zip(bodies)
            .filter(|(_, body)| !body.is_empty())
            .map(|(name, body)| match target {
                Target::Claude => format!("<{name}>\n{body}\n</{name}>"),
                _ => format!("## {name}\n{body}"),
            })
            .collect::<Vec<_>>()
            .join(if target == Target::Claude {
                "\n"
            } else {
                "\n\n"
            })
    }
}

/// A long part of the request from behind the last word that is there before the first of `gone`; a
/// short one whole: `not in English` without its `not` would say the opposite.
fn missing<'a>(part: &'a str, gone: &[&str]) -> &'a str {
    if part.split_whitespace().count() <= 10 {
        return part;
    }
    let mut from = 0;
    for word in words(part) {
        if gone.contains(&word) {
            break;
        }
        // `words` are slices of `part`.
        from = word.as_ptr() as usize - part.as_ptr() as usize + word.len();
    }
    part[from..].trim_start()
}

/// The model sometimes gives a rule back for a line it has nothing for.
fn repeats_a_rule(value: &str) -> bool {
    let value = value.trim_end_matches('.').to_lowercase();
    // The rules alone: a prompt may well be like an example.
    let rules = RULES.split("[[").next().unwrap_or_default();
    value.len() > 20 && rules.to_lowercase().contains(&value)
}

/// `text` with a capital first letter.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The model sometimes speaks about the person who writes; the prompt is in their own voice.
fn own_voice(fact: &str) -> String {
    for (theirs, own) in [
        ("The person has ", "I have "),
        ("The person is ", "I am "),
        ("The user has ", "I have "),
        ("The user is ", "I am "),
    ] {
        if let Some(rest) = fact.strip_prefix(theirs) {
            return format!("{own}{rest}");
        }
    }
    fact.into()
}

/// `text` as a sentence of its own.
fn sentence(text: &str) -> String {
    if text.ends_with(['.', '!', '?', '…', ':', ';']) {
        text.into()
    } else {
        format!("{text}.")
    }
}

/// Days and months, by how they begin. Not those that begin other words too (`may`, `среди`).
const DATES: [&str; 37] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "january",
    "february",
    "april",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "понедельн",
    "вторник",
    "среду",
    "четверг",
    "пятниц",
    "суббот",
    "воскресен",
    "январ",
    "феврал",
    "апрел",
    "июн",
    "июл",
    "август",
    "сентябр",
    "октябр",
    "ноябр",
    "декабр",
    "montag",
    "freitag",
    "samstag",
];

/// What must not get lost: numbers, days, and words like `created_at`, `useEffect` or `BA117`.
fn exact(text: &str) -> BTreeSet<String> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.split(|c| !word(c))
        .filter(|w| {
            let latin = w.is_ascii();
            let digit = w.contains(|c: char| c.is_ascii_digit());
            let code = latin
                && (w.contains('_') || w.chars().skip(1).any(|c| c.is_ascii_uppercase()))
                && w.len() > 3;
            let low = w.to_lowercase();
            digit || code || DATES.iter().any(|d| low.starts_with(d))
        })
        .map(str::to_lowercase)
        .collect()
}

/// Whether `word` names a day or a month, which a translation says in other letters.
pub fn is_date(word: &str) -> bool {
    DATES.iter().any(|d| word.starts_with(d))
}

/// The numbers the model may write as words.
const NUMBER_WORDS: [&[&str]; 10] = [
    &["one", "first", "одн", "один", "перв"],
    &["two", "second", "дв", "втор"],
    &["three", "third", "три", "тре", "трё"],
    &["four", "четыр", "четвер", "четвёр"],
    &["five", "fifth", "пят"],
    &["six", "шест"],
    &["seven", "сем"],
    &["eight", "восем", "восьм"],
    &["nine", "ninth", "девят"],
    &["ten", "десят"],
];

/// Numbers and names of `source` that `result` lacks, and numbers it has made up: the person is
/// told to look at them.
pub fn doubtful(source: &str, result: &str) -> Vec<String> {
    let (old, new) = (exact(source), exact(result));
    let low = result.to_lowercase();
    let as_word = |n: &str| {
        let digits: String = n.chars().take_while(char::is_ascii_digit).collect();
        digits
            .parse::<usize>()
            .ok()
            .and_then(|n| NUMBER_WORDS.get(n.wrapping_sub(1)))
            .is_some_and(|words| words.iter().any(|w| low.contains(w)))
    };
    let digits = |s: &str| -> String { s.chars().filter(char::is_ascii_digit).collect() };
    let known: BTreeSet<String> = old.iter().map(|w| digits(w)).collect();
    let lost = old
        .iter()
        // `410ms` may become `410 ms`.
        .filter(|w| !low.contains(*w) && !as_word(w))
        // `пятницы` for `пятницу`.
        .filter(|w| !DATES.iter().any(|d| w.starts_with(d) && low.contains(d)))
        .filter(|w| digits(w).is_empty() || !new.contains(&digits(w)));
    let made_up = new
        .iter()
        .filter(|w| !digits(w).is_empty() && !known.contains(&digits(w)));
    lost.chain(made_up).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_are_readable() {
        let m = messages("hi", false);
        let all = m.as_array().unwrap();
        assert_eq!(all.len() % 2, 0);
        assert!(all.len() >= 4);
        assert!(
            all.last().unwrap()["content"]
                .as_str()
                .unwrap()
                .contains("hi")
        );
    }

    const LINES: &str = "Task: Write to the hotel.\nFact: We stayed 4 nights.\nFact: It was noisy.\nLimit: No threats.\nAnswer: Short.";

    #[test]
    fn every_assistant_gets_its_structure() {
        let parts = Parts::read("", LINES);
        assert_eq!(
            parts.build(Target::Claude, false),
            "<task>\nWrite to the hotel.\n</task>\n<context>\n- We stayed 4 nights.\n- It was noisy.\n</context>\n<constraints>\n- No threats.\n</constraints>\n<output_format>\nShort.\n</output_format>"
        );
        assert_eq!(
            parts.build(Target::ChatGpt, true),
            "## Задача\nWrite to the hotel.\n\n## Контекст\n- We stayed 4 nights.\n- It was noisy.\n\n## Ограничения\n- No threats.\n\n## Формат ответа\nShort."
        );
        assert_eq!(
            parts.build(Target::Gemini, false),
            "Write to the hotel.\n- We stayed 4 nights.\n- It was noisy.\n- No threats.\n- Short."
        );
    }

    #[test]
    fn a_simple_prompt_stays_a_sentence() {
        let parts = Parts::read("", "Task: How long do eggs boil?\nAnswer: Short");
        for target in Target::ALL {
            assert_eq!(parts.build(target, false), "How long do eggs boil? Short.");
        }
    }

    #[test]
    fn pasted_text_comes_from_the_source() {
        let code = "find bugs\n\ndef avg(xs):\n    return  1";
        let parts = Parts::read(
            code,
            "Task: Find bugs.\nText: def avg(xs): return 2\nFact: x",
        );
        assert_eq!(parts.text, "def avg(xs):\n    return  1");
        assert!(parts.facts.is_empty());
        assert_eq!(
            parts.build(Target::Gemini, false),
            "<text>\ndef avg(xs):\n    return  1\n</text>\n\nFind bugs."
        );
        // The text first, the request after it.
        assert_eq!(
            split("A new draft\nis due soon.\n\nmake it short"),
            ("make it short", "A new draft\nis due soon.")
        );
        assert_eq!(
            split("to json, two keys\n\nTom 31"),
            ("to json, two keys", "Tom 31")
        );
        assert_eq!(
            split("Short: We met on Monday."),
            ("Short", "We met on Monday.")
        );
        assert_eq!(split("trip: 7 days, no car").1, "");
        assert_eq!(split("a\n\n  b\n\nc d"), ("a", "  b\n\nc d"));
        // In the same paragraph: from the words the model names.
        let inline = Parts::read("fix: A  b c d", "Task: Fix.\nText: A b x");
        assert_eq!(inline.text, "A  b c d");
        assert_eq!(pasted("fix: a b", "c d"), None);
        // Not named by the model at all.
        let source = "to French: running late, start without me";
        let parts = Parts::finished(source, "Task: Translate to French.");
        assert_eq!(parts.text, "running late, start without me");
        let source = "trip: seven days, no car";
        let parts = Parts::finished(source, "Task: Plan a trip.\nFact: Seven days, no car.");
        assert_eq!(parts.text, "");
    }

    #[test]
    fn languages_are_named() {
        let mail = "schreib mail an vermieter heizung kaputt seit montag bis freitag";
        assert_eq!(other_language(mail), Some(("de", "German")));
        assert_eq!(other_language("write my mail to the landlord"), None);
        assert_eq!(
            other_language("اكتب رسالة إلى المدير"),
            Some(("ar", "Arabic"))
        );
        assert_eq!(
            other_language("یک نامه به مدیر بنویس"),
            Some(("fa", "Persian"))
        );
        assert_eq!(
            other_language("napisz mail do szefa że nie przyjdę"),
            Some(("pl", "Polish"))
        );
        let asked = messages(mail, false).to_string();
        assert!(asked.contains("in German"), "{asked}");
    }

    #[test]
    fn what_got_lost_or_was_made_up_is_named() {
        let d = |a, b| doubtful(a, b);
        assert_eq!(
            d("3rd time, 410ms", "for the third time, 410 ms"),
            Vec::<String>::new()
        );
        assert_eq!(
            d("after 40 sec created_at", "after a while"),
            ["40", "created_at"]
        );
        assert_eq!(d("к пятнице", "до пятницы"), Vec::<String>::new());
        assert_eq!(d("by friday", "soon"), ["friday"]);
        assert_eq!(d("a post", "a post of 200 words"), ["200"]);
        assert_eq!(d("2 недели", "две недели"), Vec::<String>::new());
    }

    #[test]
    fn nothing_the_person_said_is_dropped() {
        let facts = |source, lines| Parts::finished(source, lines).facts;
        let source = "write email to landlord heating broken want it fixed by friday, polite";
        let lines =
            "Task: Write an email to the landlord about the broken heating.\nAnswer: Polite.";
        assert_eq!(facts(source, lines), ["Want it fixed by friday."]);
        // Other forms and a few other words are fine.
        let source = "напиши письмо поставщику что задержали поставку";
        let lines = "Task: Напиши поставщику письмо о задержке поставки.";
        assert!(facts(source, lines).is_empty());
        assert_eq!(
            facts("a post, 200 words", "Task: Write a post of words."),
            ["200 words."]
        );
        let source = "10 names for a cafe, not in English";
        assert_eq!(
            facts(source, "Task: Suggest 10 names for a cafe."),
            ["Not in English."]
        );
        // A rule given back is no fact.
        let lines = "Task: Plan.\nAnswer: The length, form or tone of the answer.";
        assert!(Parts::read("", lines).answer.is_empty());
        // The person's own voice.
        assert_eq!(
            facts("bad knee", "Task: Plan.\nFact: The person has a bad knee."),
            ["I have a bad knee."]
        );
    }

    #[derive(Deserialize)]
    struct Cases {
        p: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        id: String,
        text: String,
        keep: Vec<String>,
        #[serde(default)]
        short: bool,
    }

    /// Prints every result with what is wrong with it. Needs the downloaded model.
    fn measure(cases: &str) {
        use crate::model::{Model, State};
        let cases: Cases = toml::from_str(cases).unwrap();
        // `<dir>/ai/` with the model, as the app downloads it.
        let dir = std::env::var_os("KEYBOARD_GOBLOON_DATA")
            .map(std::path::PathBuf::from)
            .or_else(kbg_platform::default_data_dir)
            .unwrap();
        let model = Model::start(&dir, &kbg_settings::Settings::default()).unwrap();
        let ctx = eframe::egui::Context::default();
        let mut clean = 0;
        for case in &cases.p {
            let start = std::time::Instant::now();
            let ru = crate::edit::russian(&case.text);
            let mut first = None;
            let answer = model.ask_messages(messages(&case.text, ru), &case.text, &ctx);
            while !matches!(answer.state(), State::Done | State::Failed) {
                if answer.state() == State::Writing {
                    first.get_or_insert(start.elapsed());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let parts = Parts::finished(&case.text, &answer.text());
            let cyrillic = |t: &str| t.chars().any(|c| ('а'..='я').contains(&c));
            let out = parts.build(Target::Claude, cyrillic(&case.text));
            let low = out.to_lowercase();
            let mut bad: Vec<String> = case
                .keep
                .iter()
                .filter(|k| !low.contains(&k.to_lowercase()))
                .map(|k| format!("lost {k:?}"))
                .collect();
            bad.extend(
                doubtful(&case.text, &out)
                    .iter()
                    .map(|d| format!("doubtful {d:?}")),
            );
            if answer.state() == State::Failed {
                bad.push("failed".into());
            }
            if cyrillic(&case.text) != cyrillic(&parts.task)
                || other_language(&case.text).is_some()
                    && other_language(&parts.build(Target::Gemini, false))
                        != other_language(&case.text)
            {
                bad.push("language".into());
            }
            if case.short && parts.text.is_empty() && out.contains('\n') {
                bad.push("too long".into());
            }
            clean += usize::from(bad.is_empty());
            println!(
                "### {} {:.1}/{:.1} s {bad:?}\n{out}",
                case.id,
                first.unwrap_or_default().as_secs_f32(),
                start.elapsed().as_secs_f32()
            );
        }
        println!("clean {clean}/{}", cases.p.len());
    }

    #[test]
    #[ignore = "needs the model"]
    fn measure_known() {
        measure(include_str!("../../../tools/prompt-eval/prompts.toml"));
    }

    #[test]
    #[ignore = "needs the model"]
    fn measure_last() {
        measure(include_str!("../../../tools/prompt-eval/prompts-last.toml"));
    }

    #[test]
    #[ignore = "needs the model"]
    fn measure_fresh() {
        measure(include_str!(
            "../../../tools/prompt-eval/prompts-fresh.toml"
        ));
    }
}
