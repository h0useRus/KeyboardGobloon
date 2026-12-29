//! `KeyboardGobloonSettings.exe --screen-text`: the user draws a box anywhere on the screen, and
//! the text in it goes to the clipboard, read by Windows' own text recognition. The app starts
//! this for its hotkey; the picture is only in memory and nothing leaves the computer.

use std::path::Path;

use kbg_settings::Settings;

/// The command line flag.
pub const FLAG: &str = "--screen-text";
/// The notice shows this much of the text.
const SHOWN: usize = 60;

pub fn run() {
    let settings = kbg_settings::data_dir(kbg_platform::default_data_dir)
        .map(Path::to_path_buf)
        .map(|dir| Settings::load(&dir))
        .unwrap_or_default();
    let i18n = crate::load_i18n(&settings);
    let Some(part) = kbg_platform::pick_screen_part(&i18n.tr("screen-text-hint")) else {
        return;
    };
    let (w, h) = (part.place.w as u32, part.place.h as u32);
    let notice = match kbg_platform::recognize_text(w, h, &part.bgra) {
        Ok(text) if !text.trim().is_empty() => {
            if kbg_platform::copy_text(&text.replace('\n', "\r\n")) {
                i18n.trf("screen-text-copied", &[("text", start(&text).into())])
            } else {
                i18n.tr("screen-text-busy")
            }
        }
        Ok(_) => i18n.tr("screen-text-none"),
        // Windows has no language for it, or the box is too large.
        Err(problem) => i18n.trf("screen-text-failed", &[("problem", problem.into())]),
    };
    kbg_platform::show_notice(&notice, part.place);
}

/// The first words of `text`, on one line.
fn start(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= SHOWN {
        return line;
    }
    let cut: String = line.chars().take(SHOWN).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_shows_the_start() {
        assert_eq!(start("One\r\ntwo  three"), "One two three");
        let long = start(&"слово ".repeat(30));
        assert_eq!(long.chars().count(), SHOWN);
        assert!(long.ends_with('…'));
    }
}
