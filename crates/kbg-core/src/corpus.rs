//! Running text typed through the whole engine, key by key, with English and Russian installed
//! (ignored tests): what eval.rs cannot see with its word lists, such as names, slang,
//! abbreviations, punctuation, numbers, and Latin words inside Russian.
//!
//! Needs `target/packs/<code>/` as eval.rs, and the sentences: `python tools/eval-text.py`.
//! `cargo test --release -p kbg-core corpus -- --ignored --nocapture`

use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

use crate::eval::{load, target};
use crate::{Command, Detector, Engine, Input, Key, LayoutId, Layouts, Modes, Stroke};

pub(crate) const EN: LayoutId = LayoutId(0x0409_0409);
pub(crate) const RU: LayoutId = LayoutId(0x0419_0419);
const TEXTS: [(&str, LayoutId, &str); 6] = [
    ("en", EN, "everyday"),
    ("en", EN, "web"),
    ("en", EN, "tech"),
    ("en", EN, "docs"),
    ("ru", RU, "everyday"),
    ("ru", RU, "web"),
];

/// Every text key: scan code, then what it types plain and with Shift, English and Russian.
fn keys() -> Vec<(u16, [[char; 2]; 2])> {
    let scans = (0x02..=0x0D)
        .chain(0x10..=0x1B)
        .chain(0x1E..=0x29)
        .chain([0x2B])
        .chain(0x2C..=0x35);
    let rows = [
        r"1234567890-=qwertyuiop[]asdfghjkl;'`\zxcvbnm,./",
        r#"!@#$%^&*()_+QWERTYUIOP{}ASDFGHJKL:"~|ZXCVBNM<>?"#,
        r"1234567890-=йцукенгшщзхъфывапролджэё\ячсмитьбю.",
        r#"!"№;%:?*()_+ЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЁ/ЯЧСМИТЬБЮ,"#,
    ]
    .map(|r| r.chars().collect::<Vec<char>>());
    assert!(rows.iter().all(|r| r.len() == 47));
    scans
        .enumerate()
        .map(|(i, s)| (s, [[rows[0][i], rows[1][i]], [rows[2][i], rows[3][i]]]))
        .collect()
}

/// The two real layouts; the current one changes as on a real keyboard.
pub(crate) struct Keyboard {
    keys: Vec<(u16, [[char; 2]; 2])>,
    pub(crate) current: Cell<LayoutId>,
}

impl Keyboard {
    pub(crate) fn new() -> Self {
        Self {
            keys: keys(),
            current: Cell::new(EN),
        }
    }

    /// The keys that type `word` in `layout`.
    pub(crate) fn strokes(&self, layout: LayoutId, word: &str) -> Option<Vec<Stroke>> {
        word.chars().map(|c| self.stroke(layout, c)).collect()
    }
}

fn index(layout: LayoutId) -> usize {
    usize::from(layout == RU)
}

fn other(layout: LayoutId) -> LayoutId {
    if layout == EN { RU } else { EN }
}

impl Layouts for Keyboard {
    fn current(&self) -> Option<LayoutId> {
        Some(self.current.get())
    }

    fn installed(&self) -> Vec<LayoutId> {
        vec![EN, RU]
    }

    fn render(&self, layout: LayoutId, strokes: &[Stroke]) -> Option<String> {
        strokes
            .iter()
            .map(|s| {
                let (_, chars) = self.keys.iter().find(|(scan, _)| *scan == s.key.scan)?;
                Some(chars[index(layout)][usize::from(s.shift)])
            })
            .collect()
    }

    fn stroke(&self, layout: LayoutId, c: char) -> Option<Stroke> {
        self.keys.iter().find_map(|(scan, chars)| {
            let shift = chars[index(layout)].iter().position(|&k| k == c)? == 1;
            Some(Stroke {
                shift,
                ..Stroke::plain(*scan)
            })
        })
    }
}

pub(crate) fn engine() -> Engine {
    let mut engine = Engine::new();
    engine.set_detector(Some(Detector::new(vec![
        (EN, load("en")),
        (RU, load("ru")),
    ])));
    engine
}

fn sentences(code: &str, kind: &str) -> Vec<String> {
    let path = target().join(format!("pack-data/text-{code}-{kind}.txt"));
    let text = fs::read_to_string(path).expect("run tools/eval-text.py first");
    text.lines().map(str::to_string).collect()
}

fn has_letters(word: &str) -> bool {
    word.chars().any(char::is_alphabetic)
}

fn percent(part: usize, all: usize) -> f64 {
    100.0 * part as f64 / all.max(1) as f64
}

/// The most frequent `examples`, with how often each came.
fn top(examples: &HashMap<String, usize>, n: usize) -> String {
    let mut sorted: Vec<_> = examples.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let shown: Vec<String> = sorted
        .iter()
        .take(n)
        .map(|(e, count)| format!("{e} x{count}"))
        .collect();
    shown.join(" | ")
}

/// Why a right word may have looked like a typo, for the summary.
fn cause(word: &str, fixed: &str, before: Option<&str>) -> &'static str {
    let starts = before.is_none_or(|b| b.ends_with(['.', '!', '?', ':', '"', '-', '*']));
    let first = word.chars().find(|c| c.is_alphanumeric());
    if word.to_lowercase() == fixed.to_lowercase() {
        "two capitals"
    } else if word.contains(['`', '_', '/']) || word.chars().any(|c| c.is_ascii_digit()) {
        "code"
    } else if word.replace('-', "") == fixed {
        "hyphen"
    } else if !starts && first.is_some_and(char::is_uppercase) {
        "capital inside a sentence"
    } else {
        "other"
    }
}

/// Types a word and its space; the space's commands.
fn type_word(engine: &mut Engine, keyboard: &Keyboard, strokes: &[Stroke]) -> Vec<Command> {
    for &s in strokes {
        engine.handle(Input::Text(s), keyboard);
    }
    engine.handle(Input::Space, keyboard)
}

/// The roadmap's limits, several times what it takes on a desktop, as CI's computers are slower.
/// Needs only the packs; CI runs it.
#[test]
#[ignore = "needs the packs, and an optimized build"]
fn speed_of_a_words_end() {
    // Right, in the wrong layout, with slips, unknown, code: each takes another way.
    const TEXT: [(LayoutId, &str); 4] = [
        (
            EN,
            "the keyboard should becuase knowlege wierd internationalization xqzvkjw created_at",
        ),
        (EN, "ghbdtn rfr ltkf ghtlghbzntkmcndj cjj,otybt nfv 'nj"),
        (
            RU,
            "привет сообщение предприятие превет клавиатруа здравстуйте йцфыкщзхъ",
        ),
        (RU, "руддщ ерщгпре штеуктфешщтфдшяфешщт лунищфкв"),
    ];
    let (mut engine, keyboard) = (engine(), Keyboard::new());
    let (mut keys, mut ends) = (Vec::new(), Vec::new());
    for _ in 0..200 {
        for (layout, text) in TEXT {
            for word in text.split(' ') {
                keyboard.current.set(layout);
                engine.handle(Input::Break, &keyboard);
                for stroke in keyboard.strokes(layout, word).unwrap() {
                    let start = Instant::now();
                    engine.handle(Input::Text(stroke), &keyboard);
                    keys.push(start.elapsed());
                }
                let start = Instant::now();
                engine.handle(Input::Space, &keyboard);
                ends.push(start.elapsed());
                // Else a fix taken back once would never be looked for again.
                engine.handle(Input::Break, &keyboard);
            }
        }
    }
    let p99 = |list: &mut Vec<Duration>| {
        list.sort();
        list[list.len() * 99 / 100]
    };
    let (key, end) = (p99(&mut keys), p99(&mut ends));
    println!("a key {key:?}, a word's end {end:?} (99 of 100 are faster)");
    assert!(key < Duration::from_micros(20), "a key takes {key:?}");
    assert!(end < Duration::from_millis(2), "a word's end takes {end:?}");
}

/// Text typed right, every word in the layout that has its letters: any change is a mistake (which
/// the user takes back).
#[test]
#[ignore = "needs the packs and texts; see the module comment"]
fn right_text_stays() {
    for (code, home, kind) in TEXTS {
        let (mut engine, keyboard) = (engine(), Keyboard::new());
        let (mut words, mut untyped, mut hit) = (0, 0, 0);
        let (mut switched, mut fixed) = (HashMap::new(), HashMap::new());
        let mut causes: HashMap<String, usize> = HashMap::new();
        let texts = sentences(code, kind);
        for sentence in &texts {
            engine.handle(Input::Break, &keyboard);
            keyboard.current.set(home);
            let mut clean = true;
            let mut before = None;
            for word in sentence.split(' ') {
                let last = before.replace(word);
                let now = keyboard.current.get();
                // Back to the sentence's own language as soon as a word allows it.
                let layout = [home, now, other(now)]
                    .into_iter()
                    .find(|&l| keyboard.strokes(l, word).is_some());
                let Some(layout) = layout else {
                    untyped += 1;
                    engine.handle(Input::Break, &keyboard);
                    continue;
                };
                if layout != now {
                    keyboard.current.set(layout);
                    engine.handle(Input::Break, &keyboard);
                }
                words += usize::from(has_letters(word));
                let strokes = keyboard.strokes(layout, word).unwrap();
                let commands = type_word(&mut engine, &keyboard, &strokes);
                let Some(Command::Replace { text, .. }) = commands.first() else {
                    continue;
                };
                clean = false;
                let list = if commands.len() > 1 {
                    &mut switched
                } else {
                    let cause = cause(word, text.trim_end(), last);
                    *causes.entry(cause.into()).or_insert(0) += 1;
                    &mut fixed
                };
                *list
                    .entry(format!("{word} -> {}", text.trim_end()))
                    .or_insert(0) += 1;
                engine.keep_typed(&keyboard);
            }
            hit += usize::from(!clean);
        }
        let (s, f) = (switched.values().sum(), fixed.values().sum::<usize>());
        println!(
            "RIGHT {code} {kind}: {words} words ({untyped} not typeable); switched by mistake \
             {:.3}% ({s}), \"typos\" fixed by mistake {:.3}% ({f}), sentences touched {:.2}%\n    \
switched: {}\n    fixed, by cause: {}\n    fixed: {}",
            percent(s, words),
            percent(f, words),
            percent(hit, texts.len()),
            top(&switched, 25),
            top(&causes, 9),
            top(&fixed, 40),
        );
    }
}

/// Sentences started in the wrong layout and typed on until the engine switches: how soon it does,
/// and what is left wrong on the screen.
#[test]
#[ignore = "needs the packs and texts; see the module comment"]
fn wrong_layout_is_caught() {
    for (code, home, kind) in TEXTS {
        let (mut engine, keyboard) = (engine(), Keyboard::new());
        // Switched at the 1st, 2nd, 3rd word, later, never.
        let mut at = [0usize; 5];
        let (mut total, mut perfect, mut words, mut wrong) = (0, 0, 0, 0);
        let mut left = HashMap::new();
        for sentence in sentences(code, kind) {
            let list: Vec<&str> = sentence.split(' ').collect();
            let typed: Option<Vec<Vec<Stroke>>> =
                list.iter().map(|w| keyboard.strokes(home, w)).collect();
            let Some(typed) = typed.filter(|_| list.len() >= 2) else {
                continue;
            };
            total += 1;
            engine.handle(Input::Break, &keyboard);
            keyboard.current.set(other(home));
            let mut screen: Vec<char> = Vec::new();
            let mut switched = None;
            for (i, strokes) in typed.iter().enumerate() {
                // The layout is right from here on (or wrong again after a false switch).
                let shown = keyboard.render(keyboard.current.get(), strokes).unwrap();
                screen.extend(shown.chars().chain([' ']));
                for command in type_word(&mut engine, &keyboard, strokes) {
                    match command {
                        Command::Replace { erase, text } => {
                            screen.truncate(screen.len() - erase);
                            screen.extend(text.chars());
                        }
                        Command::SwitchLayout(l) => {
                            keyboard.current.set(l);
                            switched.get_or_insert(i);
                        }
                        _ => {}
                    }
                }
            }
            at[switched.map_or(4, |i| i.min(3))] += 1;
            let screen: String = screen.into_iter().collect();
            let mut clean = true;
            for (word, shown) in list.iter().zip(screen.split(' ')) {
                words += usize::from(has_letters(word));
                // `-` or `5` look the same, `.` differs: only words with letters count.
                if *word != shown && has_letters(word) {
                    wrong += 1;
                    clean = false;
                    *left.entry(format!("{word} as {shown}")).or_insert(0) += 1;
                }
            }
            perfect += usize::from(clean);
        }
        println!(
            "WRONG LAYOUT {code} {kind}: {total} sentences; switched at word 1: {:.1}%, 2: {:.1}%, \
             3: {:.1}%, later: {:.1}%, never: {:.1}%; all words right in the end {:.1}%, words \
             left wrong {:.2}%\n    left: {}",
            percent(at[0], total),
            percent(at[1], total),
            percent(at[2], total),
            percent(at[3], total),
            percent(at[4], total),
            percent(perfect, total),
            percent(wrong, words),
            top(&left, 40),
        );
    }
}

/// One slip of a finger in one word (4+ letters) of each sentence.
#[test]
#[ignore = "needs the packs and texts; see the module comment"]
fn slips_are_fixed() {
    let packs = [load("en"), load("ru")];
    for (code, home, kind) in TEXTS {
        let (mut engine, keyboard) = (engine(), Keyboard::new());
        let pack = &packs[index(home)];
        let (mut total, mut real, mut right, mut bad, mut moved) = (0, 0, 0, 0, 0);
        let mut examples = HashMap::new();
        for (n, sentence) in sentences(code, kind).iter().enumerate() {
            let words: Vec<&str> = sentence.split(' ').collect();
            let long: Vec<usize> = (0..words.len())
                .filter(|&i| words[i].chars().filter(|c| c.is_alphabetic()).count() >= 4)
                .collect();
            let Some((at, word)) = long.get(n % long.len().max(1)).map(|&i| (i, &words[i])) else {
                continue;
            };
            let Some(keys) = keyboard.strokes(home, word) else {
                continue;
            };
            let letters: Vec<usize> = word
                .chars()
                .enumerate()
                .filter(|(_, c)| c.is_alphabetic())
                .map(|(i, _)| i)
                .collect();
            let i = letters[(n / 7) % letters.len()];
            let mut slip = keys.clone();
            match n % 4 {
                0 => {
                    let near = keyboard.keys.iter().find(|(scan, chars)| {
                        crate::typo::neighbours(keys[i].key.scan, *scan)
                            && pack.has_letter(chars[index(home)][0])
                    });
                    let Some((scan, _)) = near else { continue };
                    slip[i].key = Key::new(*scan);
                }
                1 if i + 1 < keys.len() && letters.contains(&(i + 1)) => {
                    // The Shift stays with the first letter.
                    let (a, b) = (keys[i].key, keys[i + 1].key);
                    (slip[i].key, slip[i + 1].key) = (b, a);
                }
                2 => {
                    slip.remove(i);
                }
                _ => slip.insert(i, keys[i]),
            }
            if slip == keys {
                continue;
            }
            total += 1;
            keyboard.current.set(home);
            let shown = keyboard.render(home, &slip).unwrap();
            let core = shown
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            // Another word of the language: nobody could tell.
            if pack.frequency(&core).is_some() {
                real += 1;
                continue;
            }
            engine.handle(Input::Break, &keyboard);
            if let Some(before) = at.checked_sub(1)
                && let Some(before) = keyboard.strokes(home, words[before])
            {
                type_word(&mut engine, &keyboard, &before);
                engine.keep_typed(&keyboard);
                keyboard.current.set(home);
            }
            let commands = type_word(&mut engine, &keyboard, &slip);
            if let Some(Command::Replace { text, .. }) = commands.first() {
                let text = text.trim_end();
                if commands.len() > 1 {
                    moved += 1;
                } else if text == *word {
                    right += 1;
                    continue;
                } else {
                    bad += 1;
                }
                *examples
                    .entry(format!("{shown} -> {text} ({word})"))
                    .or_insert(0) += 1;
            }
        }
        let known = total - real;
        println!(
            "SLIPS {code} {kind}: {total} slips, {real} made another word; of the rest fixed \
             {:.1}%, fixed wrong {:.2}%, moved to the other layout {:.2}%\n    wrong: {}",
            percent(right, known),
            percent(bad, known),
            percent(moved, known),
            top(&examples, 25),
        );
    }
}

/// Sentence capitals alone, on neighbouring lines as one text: small letters that were right as
/// typed, and first words typed small that get their capital.
#[test]
#[ignore = "needs the packs and texts; see the module comment"]
fn sentence_capitals() {
    for (code, home, kind) in TEXTS {
        let (mut engine, keyboard) = (engine(), Keyboard::new());
        engine.set_modes(Modes {
            auto_switch: false,
            fix_typos: false,
            fix_case: false,
            capitals: true,
        });
        keyboard.current.set(home);
        let (mut small, mut wrong, mut firsts, mut caught) = (0, 0, 0, 0);
        let mut examples = HashMap::new();
        for sentence in sentences(code, kind) {
            let mut before = String::new();
            for (i, word) in sentence.split(' ').enumerate() {
                let lower: String = word.to_lowercase();
                // A line's first word is typed small when it starts with a capital.
                let first =
                    i == 0 && lower != word && word.chars().skip(1).all(|c| !c.is_uppercase());
                let Some(keys) = keyboard.strokes(home, if first { &lower } else { word }) else {
                    engine.handle(Input::Break, &keyboard);
                    continue;
                };
                let fixed = !type_word(&mut engine, &keyboard, &keys).is_empty();
                engine.keep_typed(&keyboard);
                if first {
                    firsts += 1;
                    caught += usize::from(fixed);
                } else if i > 0 && lower == word && has_letters(word) {
                    small += 1;
                    if fixed {
                        wrong += 1;
                        *examples.entry(format!("{before} {word}")).or_insert(0) += 1;
                    }
                }
                before = word.to_string();
            }
        }
        println!(
            "CAPITALS {code} {kind}: {small} small words, made capital by mistake {:.3}% ({wrong}); \
             of {firsts} first words given a capital {:.1}%\n    wrong: {}",
            percent(wrong, small),
            percent(caught, firsts),
            top(&examples, 40),
        );
    }
}
