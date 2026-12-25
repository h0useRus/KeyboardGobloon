//! Selected text in the other alphabet: `привет` as `privet` and back. Latin letters do not tell
//! everything (`den` was `день`), so the last text is kept to give it back as it was.

/// Cyrillic letters (Russian, Ukrainian, Belarusian) in Latin ones, as passports and chats write
/// them. The signs `ъ` and `ь` have no sound of their own and are left out.
const TO_LATIN: [(char, &str); 38] = [
    ('а', "a"),
    ('б', "b"),
    ('в', "v"),
    ('г', "g"),
    ('д', "d"),
    ('е', "e"),
    ('ё', "yo"),
    ('ж', "zh"),
    ('з', "z"),
    ('и', "i"),
    ('й', "y"),
    ('к', "k"),
    ('л', "l"),
    ('м', "m"),
    ('н', "n"),
    ('о', "o"),
    ('п', "p"),
    ('р', "r"),
    ('с', "s"),
    ('т', "t"),
    ('у', "u"),
    ('ф', "f"),
    ('х', "kh"),
    ('ц', "ts"),
    ('ч', "ch"),
    ('ш', "sh"),
    ('щ', "shch"),
    ('ъ', ""),
    ('ы', "y"),
    ('ь', ""),
    ('э', "e"),
    ('ю', "yu"),
    ('я', "ya"),
    ('і', "i"),
    ('ї', "yi"),
    ('є', "ye"),
    ('ґ', "g"),
    ('ў', "u"),
];

/// Latin letters in Russian ones, the longest first; `y` alone depends on what is before it.
const TO_CYRILLIC: [(&str, &str); 38] = [
    ("shch", "щ"),
    ("sh", "ш"),
    ("ch", "ч"),
    ("zh", "ж"),
    ("kh", "х"),
    ("ts", "ц"),
    ("yo", "ё"),
    ("yu", "ю"),
    ("ya", "я"),
    ("ye", "е"),
    ("jo", "ё"),
    ("ju", "ю"),
    ("ja", "я"),
    ("a", "а"),
    ("b", "б"),
    ("c", "ц"),
    ("d", "д"),
    ("e", "е"),
    ("f", "ф"),
    ("g", "г"),
    ("h", "х"),
    ("i", "и"),
    ("j", "й"),
    ("k", "к"),
    ("l", "л"),
    ("m", "м"),
    ("n", "н"),
    ("o", "о"),
    ("p", "п"),
    ("q", "к"),
    ("r", "р"),
    ("s", "с"),
    ("t", "т"),
    ("u", "у"),
    ("v", "в"),
    ("w", "в"),
    ("x", "кс"),
    ("z", "з"),
];

fn small(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Longer texts are not kept.
const MAX_KEPT: usize = 10_000;

/// Transliterates, and gives back the last text as it was when its result comes in again.
#[derive(Default)]
pub struct Transliterator {
    /// The last text and what it became.
    last: Option<(String, String)>,
}

impl Transliterator {
    /// `text` in the other alphabet; `None` when nothing in it changes.
    pub fn turn(&mut self, text: &str) -> Option<String> {
        let last = self.last.take();
        let turned = match last {
            Some((from, to)) if to == text => from,
            _ => transliterate(text),
        };
        if turned == text {
            return None;
        }
        if text.len() <= MAX_KEPT {
            self.last = Some((text.into(), turned.clone()));
        }
        Some(turned)
    }
}

/// The text in the other alphabet: its Cyrillic letters in Latin ones, or a text without any in
/// Cyrillic ones. Everything else stays.
fn transliterate(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let cyrillic = |c: &char| TO_LATIN.iter().any(|(from, _)| *from == small(*c));
    if chars.iter().any(cyrillic) {
        to_latin(&chars)
    } else {
        to_cyrillic(&chars)
    }
}

/// `text` for a letter that was `capital`; all of it in capitals within a word in capitals.
fn push(out: &mut String, text: &str, capital: bool, all: bool) {
    let mut chars = text.chars();
    if all {
        out.extend(chars.flat_map(char::to_uppercase));
    } else if capital {
        out.extend(chars.next().into_iter().flat_map(char::to_uppercase));
        out.push_str(chars.as_str());
    } else {
        out.push_str(text);
    }
}

fn to_latin(chars: &[char]) -> String {
    let mut out = String::with_capacity(chars.len() * 2);
    for (i, &c) in chars.iter().enumerate() {
        let Some((_, latin)) = TO_LATIN.iter().find(|(from, _)| *from == small(c)) else {
            out.push(c);
            continue;
        };
        let letter = |c: Option<&char>| c.copied().filter(|c| c.is_alphabetic());
        let before = i.checked_sub(1).and_then(|i| letter(chars.get(i)));
        // `ЩИ` is `SHCHI`, `Щи` is `Shchi`; the last letter goes by the one before it.
        let all = letter(chars.get(i + 1))
            .or(before)
            .is_some_and(char::is_uppercase);
        push(&mut out, latin, c.is_uppercase(), c.is_uppercase() && all);
    }
    out
}

fn to_cyrillic(chars: &[char]) -> String {
    let mut out = String::with_capacity(chars.len() * 2);
    let mut i = 0;
    // In single quotes: the next one closes them.
    let mut quoted = false;
    while let Some(&c) = chars.get(i) {
        let before = i.checked_sub(1).map(|i| small(chars[i]));
        let in_word = before.is_some_and(char::is_alphabetic);
        let consonant = in_word && before.is_some_and(|b| !"aeiouy".contains(b));
        if c == '\'' {
            // `den'` ends in a soft sign, `'dom'` in a quote.
            let ends = !chars.get(i + 1).is_some_and(|c| c.is_alphabetic());
            let soft = consonant && !(quoted && ends);
            if !in_word || ends {
                quoted = !in_word;
            }
            out.push(if soft { 'ь' } else { c });
            i += 1;
            continue;
        }
        let letter = |i: usize| chars.get(i).is_some_and(|c| c.is_alphabetic());
        let matches = |from: &str| {
            let n = from.len();
            let word = chars.get(i..i + n)?;
            let same = word.iter().map(|&c| small(c)).eq(from.chars());
            same.then_some(n)
        };
        let found = TO_CYRILLIC
            .iter()
            .find_map(|(from, to)| Some((matches(from)?, *to)))
            // After a consonant `ye` is `ые` (`vyekhal`): `е` is `e` there. `vyu` is `выу`, no
            // word starts with `вю`.
            .filter(|(n, to)| {
                let vy = before == Some('v') && !i.checked_sub(2).is_some_and(letter);
                !(*n == 2 && small(c) == 'y' && (consonant && *to == "е" || vy && *to == "ю"))
            })
            // `novyy`: `ы` after a consonant, `й` after a vowel and at the start.
            .or_else(|| (small(c) == 'y').then_some((1, if consonant { "ы" } else { "й" })));
        let Some((n, cyrillic)) = found else {
            out.push(c);
            i += 1;
            continue;
        };
        // `X` in `TAXI` goes by the letters next to it, as in [`to_latin`].
        let capital = |i: usize| chars.get(i).is_some_and(|c| c.is_uppercase());
        let all = if n > 1 {
            (i..i + n).all(capital)
        } else if letter(i + 1) {
            capital(i + 1)
        } else {
            in_word && capital(i - 1)
        };
        let all = all && c.is_uppercase();
        push(&mut out, cyrillic, c.is_uppercase(), all);
        i += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyrillic_to_latin() {
        for (from, to) in [
            ("привет", "privet"),
            ("Щука и ёж", "Shchuka i yozh"),
            ("ЩУКА", "SHCHUKA"),
            ("БОРЩ!", "BORSHCH!"),
            ("Я и Юля", "Ya i Yulya"),
            ("подъезд, день", "podezd, den"),
            ("їжак", "yizhak"),
            ("файл Google.txt 5\n", "fayl Google.txt 5\n"),
        ] {
            assert_eq!(transliterate(from), to, "{from}");
        }
    }

    #[test]
    fn latin_to_cyrillic() {
        for (from, to) in [
            ("privet", "привет"),
            ("Shchuka i yozh", "Щука и ёж"),
            ("SHCHUKA", "ЩУКА"),
            ("novyy siniy chay", "новый синий чай"),
            ("Yulya, ty gde?", "Юля, ты где?"),
            ("den'", "день"),
            ("'moy' 'dom', den' i noch'", "'мой' 'дом', день и ночь"),
            ("5 + 5\n", "5 + 5\n"),
            ("TAXI, MAX, Xenia", "ТАКСИ, МАКС, Ксениа"),
            ("vyekhal i vyuchil", "выехал и выучил"),
            ("schet", "счет"),
            ("lyublyu dyadyu", "люблю дядю"),
        ] {
            assert_eq!(transliterate(from), to, "{from}");
        }
    }

    #[test]
    fn turned_twice_a_text_is_as_it_was() {
        let mut t = Transliterator::default();
        for text in [
            "День, подъезд, район и моё счастье",
            "ВЫЕХАЛ",
            "Google и Яндекс",
            "privet",
            "Max's taxi",
        ] {
            let turned = t.turn(text).unwrap();
            assert_ne!(turned, text);
            assert_eq!(t.turn(&turned).as_deref(), Some(text));
            // And on again.
            assert_eq!(t.turn(text), Some(turned));
        }
        assert_eq!(t.turn("123"), None);
        // Only the last one is kept.
        t.turn("день");
        t.turn("мир");
        assert_eq!(t.turn("den").as_deref(), Some("ден"));
    }
}
