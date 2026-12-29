//! Arabic and Persian text in the order it is read. egui joins the letters of a word but puts the
//! words of a line from left to right: here each line is broken and turned around for the eye.
//! Only for showing: what is copied or pasted is the text itself.

use crate::translate::language_of;

/// Whether this line is read from right to left.
pub fn is_rtl(line: &str) -> bool {
    matches!(language_of(line), Some("ar" | "fa"))
}

/// Whether `word` has letters that run from right to left.
fn runs_left(word: &str) -> bool {
    word.contains(|c: char| ('\u{590}'..='\u{8ff}').contains(&c) && c.is_alphabetic())
}

/// A word and whether it is marked as new.
pub type Word<T> = (T, bool);

/// `words` broken into lines of at most `width` (by `measure`), each in the order the words stand
/// on the screen from the left.
pub fn lines(
    words: &[Word<&str>],
    width: f32,
    measure: impl Fn(&str) -> f32,
) -> Vec<Vec<Word<String>>> {
    let space = measure(" ");
    let mut out = Vec::new();
    let mut line: Vec<Word<&str>> = Vec::new();
    let mut used = 0.0;
    for &word in words {
        let wide = measure(word.0);
        if !line.is_empty() && used + space + wide > width {
            out.push(turned(&line));
            line.clear();
            used = 0.0;
        }
        used += wide + if line.is_empty() { 0.0 } else { space };
        line.push(word);
    }
    out.push(turned(&line));
    out
}

fn turned(words: &[Word<&str>]) -> Vec<Word<String>> {
    let mut out = Vec::with_capacity(words.len());
    let mut rest = words;
    while let Some(first) = rest.first() {
        // Words of another language next to each other keep their own order: `Windows 11`.
        let run = if runs_left(first.0) {
            1
        } else {
            rest.iter().take_while(|w| !runs_left(w.0)).count()
        };
        let text: Vec<&str> = rest[..run].iter().map(|w| w.0).collect();
        let new = rest[..run].iter().any(|w| w.1);
        out.push((marks_turned(&text.join(" ")), new));
        rest = &rest[run..];
    }
    out.reverse();
    out
}

/// The marks around a word belong to the line around it: `204.` ends with its full stop on the
/// left. Arabic marks next to an Arabic word are turned together with its letters already.
fn marks_turned(text: &str) -> String {
    let own = |c: char| "،؛؟".contains(c);
    let mark = |c: char| own(c) || ".,:;!?()[]«»\"".contains(c);
    let mut end = text.trim_end_matches(mark).len();
    let start = text.len() - text.trim_start_matches(mark).len();
    if start >= end {
        return text.into();
    }
    while let Some(next) = text[end..].chars().next() {
        let opener = match next {
            ')' => '(',
            ']' => '[',
            '»' => '«',
            _ => ' ',
        };
        // A bracket opened inside a foreign word closes there: `Windows (x64)`.
        let pair = !runs_left(text) && opener != ' ' && text[start..end].contains(opener);
        if !(pair || runs_left(text) && own(next)) {
            break;
        }
        end += next.len_utf8();
    }
    let turn = |marks: &str| -> String {
        let mirrored = |c| match c {
            '(' => ')',
            ')' => '(',
            '[' => ']',
            ']' => '[',
            '«' => '»',
            '»' => '«',
            c => c,
        };
        marks.chars().rev().map(mirrored).collect()
    };
    format!(
        "{}{}{}",
        turn(&text[end..]),
        &text[start..end],
        turn(&text[..start])
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_stand_from_right_to_left() {
        let chars = |t: &str| t.chars().count() as f32;
        let lines = |line: &str, width| -> Vec<String> {
            let words: Vec<Word<&str>> = line.split_whitespace().map(|w| (w, false)).collect();
            super::lines(&words, width, chars)
                .iter()
                .map(|l| l.iter().map(|w| w.0.as_str()).collect::<Vec<_>>().join(" "))
                .collect()
        };
        assert!(is_rtl("تبدأ الساعة 10:30"));
        assert!(!is_rtl("Task: x") && !is_rtl("10:30"));
        assert_eq!(lines("في الغرفة 204.", 100.0), [".204 الغرفة في"]);
        assert_eq!(
            lines("مع Windows 11 (x64) هنا", 100.0),
            ["هنا Windows 11 (x64) مع"]
        );
        // An Arabic mark stays with its word, others go to its left.
        assert_eq!(lines("(شكرا) لك!", 100.0), ["!لك (شكرا)"]);
        assert_eq!(lines("شكرا؟", 100.0), ["شكرا؟"]);
        // Broken first, then turned: the first words are in the first line.
        assert_eq!(lines("في الغرفة هنا", 10.0), ["الغرفة في", "هنا"]);
        assert_eq!(lines("", 10.0), [""]);
    }

    #[test]
    fn new_words_keep_their_mark() {
        let words = [("في", false), ("الغرفة", true), ("204.", false)];
        let line = lines(&words, 100.0, |t| t.len() as f32).remove(0);
        let new: Vec<bool> = line.iter().map(|w| w.1).collect();
        assert_eq!(new, [false, true, false]);
        assert_eq!(line[1].0, "الغرفة");
    }
}
