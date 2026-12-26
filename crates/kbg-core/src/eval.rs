//! The detector on the real packs, for tuning (ignored test). For pairs of installed layouts, the
//! 50 000 most used words of each language (wordfreq), weighted by use, are typed in their own
//! layout (any switch is false) and with the other layout on (should switch back).
//!
//! Needs `target/packs/<code>/` (kbg-pack-builder output, unzipped) and
//! `target/pack-data/eval-<code>.txt` (`word frequency` lines); see CLAUDE.md.
//! `cargo test --release -p kbg-core eval -- --ignored --nocapture`

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use crate::{Detector, Key, LayoutId, Layouts, Pack, Stroke};

/// The text keys, in the order of the tables below: digits row, Q row, A row and `` ` ``, the key
/// left of Enter, Z row.
fn scans() -> Vec<u16> {
    (0x02..=0x0D)
        .chain(0x10..=0x1B)
        .chain(0x1E..=0x29)
        .chain([0x2B])
        .chain(0x2C..=0x35)
        .collect()
}

/// Unshifted characters per layout; `\0` = dead key. Capitals come from Shift as uppercase, unless
/// [`SHIFTED`] says otherwise. Arabic's keys that type two letters are the one-character forms here
/// ([`two_letters`]).
const LAYOUTS: &[(&str, usize, &str)] = &[
    (
        "en",
        0x0409_0409,
        "1234567890-=qwertyuiop[]asdfghjkl;'`\\zxcvbnm,./",
    ),
    (
        "ru",
        0x0419_0419,
        "1234567890-=йцукенгшщзхъфывапролджэё\\ячсмитьбю.",
    ),
    (
        "es",
        0x040A_040A,
        "1234567890'¡qwertyuiop\0+asdfghjklñ\0ºçzxcvbnm,.-",
    ),
    (
        "fr",
        0x040C_040C,
        "&é\"'(-è_çà)=azertyuiop\0$qsdfghjklmù²*wxcvbn,;:!",
    ),
    (
        "de",
        0x0407_0407,
        "1234567890ß\0qwertzuiopü+asdfghjklöä\0#yxcvbnm,.-",
    ),
    // Polish (Programmers) types US letters; its own letters need AltGr.
    (
        "pl",
        0x0415_0415,
        "1234567890-=qwertyuiop[]asdfghjkl;'`\\zxcvbnm,./",
    ),
    // Arabic (101) and Persian.
    (
        "ar",
        0x0401_0401,
        "1234567890-=ضصثقفغعهخحجدشسيبلاتنمكطذ\\ئءؤرﻻىةوزظ",
    ),
    (
        "fa",
        0x0429_0429,
        "1234567890-=ضصثقفغعهخحجچشسیبلاتنمکگ÷پظطزرذدئو./",
    ),
];

/// Layouts whose letters have no capitals: what their keys type with Shift.
const SHIFTED: &[(&str, &str)] = &[
    (
        "ar",
        "!@#$%^&*)(_+\u{64e}\u{64b}\u{64f}\u{64c}ﻹإ‘÷×؛<>\u{650}\u{64d}][ﻷأـ،/:\"\u{651}|~\u{652}}{ﻵآ’,.؟",
    ),
    (
        "fa",
        "!@#$%^&*)(_+\u{64b}\u{64c}\u{64d}\0،؛,][\\}{\u{64e}\u{64f}\u{650}\u{651}ۀآـ«»:\"×|ةيژؤإأء<>؟",
    ),
];

/// `لا` and its variants, one key each on Arabic layouts.
fn two_letters(c: char) -> Option<&'static str> {
    Some(match c {
        'ﻻ' => "لا",
        'ﻷ' => "لأ",
        'ﻹ' => "لإ",
        'ﻵ' => "لآ",
        _ => return None,
    })
}

/// The keys that type `word`, `لا` with its own key where there is one.
fn type_word(layouts: &Tables, layout: LayoutId, word: &str) -> Option<Vec<Stroke>> {
    let mut keys = Vec::new();
    let mut rest = word;
    while let Some(c) = rest.chars().next() {
        let pair = ['ﻻ', 'ﻷ', 'ﻹ', 'ﻵ'].into_iter().find_map(|one| {
            let two = two_letters(one).filter(|two| rest.starts_with(two))?;
            Some((layouts.stroke(layout, one)?, two.len()))
        });
        let (stroke, len) = match pair {
            Some(pair) => pair,
            None => (layouts.stroke(layout, c)?, c.len_utf8()),
        };
        keys.push(stroke);
        rest = &rest[len..];
    }
    Some(keys)
}

struct Tables {
    installed: Vec<LayoutId>,
}

fn table(layout: LayoutId) -> Vec<char> {
    let (.., keys) = LAYOUTS.iter().find(|l| l.1 == layout.0).unwrap();
    keys.chars().collect()
}

fn shifted(layout: LayoutId) -> Option<Vec<char>> {
    let (code, ..) = LAYOUTS.iter().find(|l| l.1 == layout.0)?;
    let (_, keys) = SHIFTED.iter().find(|s| s.0 == *code)?;
    Some(keys.chars().collect())
}

impl Layouts for Tables {
    fn current(&self) -> Option<LayoutId> {
        self.installed.first().copied()
    }

    fn installed(&self) -> Vec<LayoutId> {
        self.installed.clone()
    }

    fn render(&self, layout: LayoutId, strokes: &[Stroke]) -> Option<String> {
        let (scans, keys, shifted) = (scans(), table(layout), shifted(layout));
        let mut text = String::new();
        for s in strokes {
            let i = scans.iter().position(|&k| k == s.key.scan)?;
            let c = match &shifted {
                Some(shifted) if s.shift => shifted[i],
                None if s.shift => keys[i].to_uppercase().next()?,
                _ => keys[i],
            };
            match two_letters(c) {
                Some(two) => text += two,
                None if c == '\0' => return None,
                None => text.push(c),
            }
        }
        Some(text)
    }

    fn stroke(&self, layout: LayoutId, c: char) -> Option<Stroke> {
        let (scans, keys) = (scans(), table(layout));
        let at = |keys: &[char]| keys.iter().position(|&k| k == c && k != '\0');
        let (i, shift) = match at(&keys) {
            Some(i) => (i, false),
            None => (at(&shifted(layout)?)?, true),
        };
        Some(Stroke {
            key: Key::new(scans[i]),
            shift,
            caps: false,
            altgr: false,
        })
    }
}

pub(crate) fn target() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target")
}

pub(crate) fn load(code: &str) -> Arc<Pack> {
    let dir = target().join("packs").join(code);
    let pack = Pack::new(
        &fs::read_to_string(dir.join("pack.toml")).unwrap(),
        crate::Bytes::new(fs::read(dir.join("words.fst")).unwrap()),
        crate::Bytes::new(fs::read(dir.join("trigrams.bin")).unwrap()),
    );
    Arc::new(pack.unwrap())
}

fn id(code: &str) -> LayoutId {
    LayoutId(LAYOUTS.iter().find(|l| l.0 == code).unwrap().1)
}

#[test]
#[ignore = "needs the built packs; see the module comment"]
fn eval() {
    let pairs = [
        ("en", "ru"),
        ("en", "fr"),
        ("en", "de"),
        ("en", "es"),
        ("en", "pl"),
        ("ru", "fr"),
        ("ru", "de"),
        ("ru", "es"),
        ("ru", "pl"),
        ("fr", "de"),
        ("en", "ar"),
        ("en", "fa"),
        ("ru", "fa"),
        ("fr", "ar"),
        ("ar", "fa"),
    ];
    for (a, b) in pairs {
        let detector = Detector::new(vec![(id(a), load(a)), (id(b), load(b))]);
        let layouts = Tables {
            installed: vec![id(a), id(b)],
        };
        for (code, other) in [(a, b), (b, a)] {
            let (here, there) = (id(code), id(other));
            let list =
                fs::read_to_string(target().join(format!("pack-data/eval-{code}.txt"))).unwrap();
            let (mut total, mut long, mut false_switch, mut caught) = (0.0, 0.0, 0.0, 0.0);
            let (mut wrong, mut missed) = (Vec::new(), Vec::new());
            for line in list.lines() {
                let (word, f) = line.split_once(' ').unwrap();
                let f: f64 = f.parse().unwrap();
                // Not typeable without Shift (as a capital) or dead keys here.
                let Some(keys) = type_word(&layouts, here, word) else {
                    continue;
                };
                total += f;
                if detector.detect(&keys, here, &layouts).is_some() {
                    false_switch += f;
                    wrong.push(word);
                }
                // Only words that look different in the other layout can be caught.
                let differs = layouts.render(there, &keys).is_some_and(|t| t != word);
                if keys.len() >= 3 && differs {
                    long += f;
                    if detector.detect(&keys, there, &layouts) == Some(here) {
                        caught += f;
                    } else {
                        missed.push(word);
                    }
                }
            }
            println!(
                "{a}+{b} {code}: false {:.3}%  caught {:.1}%  false top: {:?}  missed top: {:?}",
                100.0 * false_switch / total,
                100.0 * caught / long.max(f64::MIN_POSITIVE),
                &wrong[..wrong.len().min(8)],
                &missed[..missed.len().min(12)]
            );
        }
    }
}

/// Short words (one or two letters) next to a word the detector moved: how often a right one
/// would go along by mistake, and how often a wrong-layout one goes along as it should.
#[test]
#[ignore = "needs the built packs; see the module comment"]
fn eval_short() {
    for (a, b) in [
        ("en", "ru"),
        ("en", "de"),
        ("ru", "fr"),
        ("ru", "pl"),
        ("en", "ar"),
        ("en", "fa"),
    ] {
        let detector = Detector::new(vec![(id(a), load(a)), (id(b), load(b))]);
        let layouts = Tables {
            installed: vec![id(a), id(b)],
        };
        for (code, other) in [(a, b), (b, a)] {
            let (here, there) = (id(code), id(other));
            let list =
                fs::read_to_string(target().join(format!("pack-data/eval-{code}.txt"))).unwrap();
            let (mut total, mut false_follow, mut caught) = (0.0, 0.0, 0.0);
            let (mut wrong, mut missed) = (Vec::new(), Vec::new());
            for line in list.lines() {
                let (word, f) = line.split_once(' ').unwrap();
                let f: f64 = f.parse().unwrap();
                if word.chars().count() > 2 {
                    continue;
                }
                let Some(keys) = type_word(&layouts, here, word) else {
                    continue;
                };
                if layouts.render(there, &keys).is_none_or(|t| t == word) {
                    continue;
                }
                total += f;
                if detector.follows(&keys, here, there, &layouts) {
                    false_follow += f;
                    wrong.push(word);
                }
                if detector.follows(&keys, there, here, &layouts) {
                    caught += f;
                } else {
                    missed.push(word);
                }
            }
            println!(
                "{a}+{b} {code}: short false {:.2}%  caught {:.1}%  false: {:?}  missed top: {:?}",
                100.0 * false_follow / total,
                100.0 * caught / total,
                &wrong[..wrong.len().min(8)],
                &missed[..missed.len().min(8)]
            );
        }
    }
}

/// Typos: each word of 4+ letters, typed right (any change is false), then with one slip of each
/// kind (a neighbouring key, two keys swapped, a key missed, a key doubled) at a position picked
/// by the word. Slips that make another dictionary word cannot be caught and are left out.
#[test]
#[ignore = "needs the built packs; see the module comment"]
fn eval_typos() {
    for code in ["en", "ru", "de", "fr", "es", "pl", "ar", "fa"] {
        let here = id(code);
        let pack = load(code);
        // With English installed too, as most people have it.
        let mut packs = vec![(here, Arc::clone(&pack))];
        let mut installed = vec![here];
        if code != "en" {
            packs.push((id("en"), load("en")));
            installed.push(id("en"));
        }
        let detector = Detector::new(packs);
        let layouts = Tables { installed };
        let list = fs::read_to_string(target().join(format!("pack-data/eval-{code}.txt"))).unwrap();
        let (mut total, mut false_fix) = (0.0, 0.0);
        let mut kinds = [(0.0, 0.0, 0.0); 4];
        let mut wrong = Vec::new();
        let mut bad = Vec::new();
        for (n, line) in list.lines().enumerate() {
            let (word, f) = line.split_once(' ').unwrap();
            let f: f64 = f.parse().unwrap();
            let Some(keys) = type_word(&layouts, here, word) else {
                continue;
            };
            if keys.len() < 4 {
                continue;
            }
            total += f;
            if detector.typo(&keys, here, &layouts).is_some() {
                false_fix += f;
                wrong.push(word);
            }
            let i = n % keys.len();
            let neighbour = scans()
                .into_iter()
                .filter(|&s| crate::typo::neighbours(keys[i].key.scan, s))
                .map(|s| Stroke {
                    key: Key::new(s),
                    ..keys[i]
                })
                .find(|s| {
                    layouts
                        .render(here, std::slice::from_ref(s))
                        .is_some_and(|t| t.chars().all(|c| pack.has_letter(c)))
                });
            let mut slips: [Option<Vec<Stroke>>; 4] = [None, None, None, None];
            if let Some(s) = neighbour {
                let mut k = keys.clone();
                k[i] = s;
                slips[0] = Some(k);
            }
            if i + 1 < keys.len() && keys[i] != keys[i + 1] {
                let mut k = keys.clone();
                k.swap(i, i + 1);
                slips[1] = Some(k);
            }
            let mut k = keys.clone();
            k.remove(i);
            slips[2] = Some(k);
            let mut k = keys.clone();
            k.insert(i, keys[i]);
            slips[3] = Some(k);
            for (kind, slip) in slips.into_iter().enumerate() {
                let Some(slip) = slip else { continue };
                let Some(text) = layouts.render(here, &slip) else {
                    continue;
                };
                if pack.frequency(&text).is_some() {
                    continue;
                }
                kinds[kind].0 += f;
                match detector.typo(&slip, here, &layouts) {
                    Some(fixed) if fixed == word => kinds[kind].1 += f,
                    Some(fixed) => {
                        kinds[kind].2 += f;
                        if bad.len() < 8 {
                            bad.push(format!("{text}->{fixed} ({word})"));
                        }
                    }
                    None => {}
                }
            }
        }
        let pct = |a: f64, b: f64| 100.0 * a / b.max(f64::MIN_POSITIVE);
        println!(
            "{code}: right words changed {:.3}% {:?}",
            pct(false_fix, total),
            &wrong[..wrong.len().min(8)]
        );
        for (name, (all, right, bad)) in ["neighbour", "swapped", "missed", "doubled"]
            .iter()
            .zip(kinds)
        {
            println!(
                "    {name}: fixed {:.1}%  wrong {:.2}%",
                pct(right, all),
                pct(bad, all)
            );
        }
        println!("    wrong fixes: {bad:?}");
    }
}
