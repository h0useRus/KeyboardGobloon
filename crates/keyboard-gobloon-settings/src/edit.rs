//! `KeyboardGobloonSettings.exe --edit`: a popup at the text cursor that offers the selected text
//! with its mistakes fixed or in other words, as phone keyboards do, made by the model on this
//! computer. Enter puts the result in place of the selection, Ctrl+C copies it, Esc leaves
//! everything as it was. Nothing is replaced unseen.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Vec2, text::LayoutJob};
use gob_i18n::I18n;
use gob_ui::{Reveal, RevealFrom, icon as glyph};
use kbg_platform::{Pasted, ScreenRect};
use kbg_settings::Settings;

use crate::model::{Answer, Model, State};

/// The command line flag.
pub const FLAG: &str = "--edit";
/// Not the panel's title, by which the app finds the panel.
const TITLE: &str = "Keyboard Gobloon: text";
const RULES: &str = include_str!("edit.toml");
const SIZE: Vec2 = Vec2::new(540.0, 280.0);
/// Between the popup and the line of the text cursor, in points.
const GAP: f32 = 8.0;
/// The model takes the text and its result together (model.rs, CONTEXT).
const MAX_CHARS: usize = 6000;
/// More words than this are not compared for the marks on what changed.
const MAX_COMPARED: usize = 1500;
/// How long the program gets to come back to the front before the result is pasted.
const RETURN_WAIT: Duration = Duration::from_secs(1);
/// VK_RETURN
const ENTER: u16 = 0x0D;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Style {
    Fix,
    Rephrase,
    Professional,
    Friendly,
    Shorter,
}

impl Style {
    const ALL: [Style; 5] = [
        Style::Fix,
        Style::Rephrase,
        Style::Professional,
        Style::Friendly,
        Style::Shorter,
    ];

    /// Its rule in edit.toml; its name is `edit-<id>` in the translations.
    fn id(self) -> &'static str {
        match self {
            Style::Fix => "fix",
            Style::Rephrase => "rephrase",
            Style::Professional => "professional",
            Style::Friendly => "friendly",
            Style::Shorter => "shorter",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Style::Fix => glyph::CHECK_CIRCLE,
            Style::Rephrase => glyph::ARROWS_CLOCKWISE,
            Style::Professional => glyph::BRIEFCASE,
            Style::Friendly => glyph::SMILEY,
            Style::Shorter => glyph::SCISSORS,
        }
    }
}

/// Cyrillic letters, none of them only in Ukrainian or Belarusian.
fn russian(text: &str) -> bool {
    let cyrillic = |c: char| ('\u{400}'..='\u{4ff}').contains(&c);
    text.chars().any(cyrillic) && !text.to_lowercase().contains(['і', 'ї', 'є', 'ґ', 'ў'])
}

/// What the model is told for `text`.
fn rule(style: Style, text: &str) -> String {
    let rules: HashMap<String, String> = toml::from_str(RULES).unwrap_or_default();
    let get = |name: &str| rules.get(name).map(|r| r.trim().to_string());
    let own = russian(text).then(|| get(&format!("{}_ru", style.id())));
    let language = russian(text).then(|| get("language_ru")).flatten();
    [
        get("common"),
        get(style.id()),
        own.flatten(),
        language.or_else(|| get("language")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

/// The model's `result` with the spaces around and the line ends of the selected `source`.
fn as_in_source(source: &str, result: &str) -> String {
    let result = result.trim();
    let result = result.strip_prefix("<text>").unwrap_or(result);
    let result = result.strip_suffix("</text>").unwrap_or(result).trim();
    let body = source.trim();
    let start = source.len() - source.trim_start().len();
    let result = result.replace("\r\n", "\n");
    let result = if source.contains("\r\n") {
        result.replace('\n', "\r\n")
    } else {
        result
    };
    format!(
        "{}{result}{}",
        &source[..start],
        &source[start + body.len()..]
    )
}

/// `after` in pieces, each with whether it is new against `before` (words, with their spaces).
fn changes<'a>(before: &str, after: &'a str) -> Vec<(&'a str, bool)> {
    let old: Vec<&str> = before.split_whitespace().collect();
    let new: Vec<&str> = after.split_inclusive(char::is_whitespace).collect();
    if old.len() > MAX_COMPARED || new.len() > MAX_COMPARED {
        return vec![(after, false)];
    }
    // common[i][j]: how many words old[i..] and new[j..] share in order.
    let width = new.len() + 1;
    let mut common = vec![0u16; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i * width + j] = if old[i] == new[j].trim() {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::with_capacity(new.len());
    while j < new.len() {
        if new[j].trim().is_empty() {
            out.push((new[j], false));
            j += 1;
        } else if i < old.len() && old[i] == new[j].trim() {
            out.push((new[j], false));
            i += 1;
            j += 1;
        } else if i < old.len() && common[(i + 1) * width + j] >= common[i * width + j + 1] {
            i += 1;
        } else {
            out.push((new[j], true));
            j += 1;
        }
    }
    out
}

/// Why there is nothing to show.
#[derive(Clone, Copy)]
enum Problem {
    NothingSelected,
    TooLong,
    NoModel,
}

struct Popup {
    i18n: I18n,
    source: String,
    problem: Option<Problem>,
    model: Option<Model>,
    style: Style,
    /// Finished answers stay for a switch back; an unfinished one ends with a switch away.
    answers: HashMap<Style, Answer>,
    /// The window to give the result to.
    target: isize,
    /// Enter was pressed: replaced when the key is up, or its repeats would reach the program.
    replacing: bool,
    /// What to paste once this window is gone.
    result: Arc<Mutex<Option<String>>>,
    focused_once: bool,
    reveal: Reveal,
    window: Option<isize>,
    frames: u32,
}

impl Popup {
    /// The current style's result, when it is whole.
    fn finished(&self) -> Option<String> {
        self.answers
            .get(&self.style)
            .filter(|a| a.state() == State::Done)
            .map(|a| as_in_source(&self.source, &a.text()))
            .filter(|t| !t.trim().is_empty())
    }

    fn choose(&mut self, style: Style, ctx: &egui::Context) {
        self.style = style;
        self.answers
            .retain(|s, a| *s == style || a.state() == State::Done);
        if self
            .answers
            .get(&style)
            .is_none_or(|a| a.state() == State::Failed)
            && let Some(model) = &self.model
        {
            let text = self.source.trim().replace("\r\n", "\n");
            let answer = model.ask(&rule(style, &text), &text, ctx);
            self.answers.insert(style, answer);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let (left, right, enter, copy, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Enter),
                i.events.contains(&egui::Event::Copy),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if esc {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.problem.is_none() && left != right {
            let at = Style::ALL.iter().position(|&s| s == self.style);
            let step = if right { 1 } else { Style::ALL.len() - 1 };
            let next = (at.unwrap_or(0) + step) % Style::ALL.len();
            self.choose(Style::ALL[next], ctx);
        }
        if copy {
            self.copy(ctx);
        }
        if enter && self.finished().is_some() {
            self.replacing = true;
        }
    }

    fn copy(&self, ctx: &egui::Context) {
        if let Some(text) = self.finished() {
            kbg_platform::copy_text(&text);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Hands the result over and closes, once Enter is up.
    fn replace_when_ready(&mut self, ctx: &egui::Context) {
        if !self.replacing {
            return;
        }
        if kbg_platform::held_keys().contains(&ENTER) {
            ctx.request_repaint_after(Duration::from_millis(10));
            return;
        }
        self.replacing = false;
        *self.result.lock().unwrap_or_else(PoisonError::into_inner) = self.finished();
        // While this window is in front, Windows lets it choose the next one.
        kbg_platform::activate(self.target);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn styles(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // As the panel's tabs: the accent is only the background of the open one.
            ui.visuals_mut().selection.stroke.color = ui.visuals().strong_text_color();
            for style in Style::ALL {
                let name = self.i18n.tr(&format!("edit-{}", style.id()));
                if gob_ui::tab(ui, self.style == style, style.glyph(), &name).clicked() {
                    self.choose(style, ui.ctx());
                }
            }
        });
    }

    /// The result, or how far it is.
    fn body(&self, ui: &mut egui::Ui) {
        let weak = |ui: &mut egui::Ui, key: &str| {
            ui.label(RichText::new(self.i18n.tr(key)).weak());
        };
        if let Some(problem) = self.problem {
            weak(
                ui,
                match problem {
                    Problem::NothingSelected => "edit-nothing-selected",
                    Problem::TooLong => "edit-too-long",
                    Problem::NoModel => "edit-no-model",
                },
            );
            return;
        }
        let Some(answer) = self.answers.get(&self.style) else {
            return;
        };
        let state = answer.state();
        match state {
            State::Waiting => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    weak(ui, "edit-working");
                });
                return;
            }
            State::Failed => {
                weak(ui, "edit-failed");
                return;
            }
            State::Writing | State::Done => {}
        }
        let text = as_in_source(self.source.trim(), &answer.text());
        let font = egui::TextStyle::Body.resolve(ui.style());
        let plain = ui.visuals().text_color();
        let accent = gob_ui::accent(ui);
        let mut job = LayoutJob::default();
        let compared = if state == State::Done && self.style == Style::Fix {
            changes(&self.source, &text)
        } else {
            vec![(text.as_str(), false)]
        };
        for (piece, new) in &compared {
            let color = if *new { accent } else { plain };
            job.append(piece, 0.0, egui::TextFormat::simple(font.clone(), color));
        }
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add(egui::Label::new(job).wrap());
                if state == State::Done && self.style == Style::Fix && text == self.source.trim() {
                    ui.add_space(gob_ui::SPACE_S);
                    weak(ui, "edit-no-mistakes");
                }
            });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let ready = self.finished().is_some();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{}  {}",
                    glyph::LOCK_SIMPLE,
                    self.i18n.tr("edit-private")
                ))
                .small()
                .weak(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = |ui: &mut egui::Ui, g: &str, key: &str, tip: &str| {
                    let text = format!("{g}  {}", self.i18n.tr(key));
                    ui.add_enabled(ready, egui::Button::new(text).corner_radius(gob_ui::RADIUS))
                        .on_hover_text(tip)
                        .clicked()
                };
                let replace = button(ui, glyph::CHECK, "edit-replace", "Enter");
                let copy = button(ui, glyph::COPY, "edit-copy", "Ctrl+C");
                if replace {
                    self.replacing = true;
                } else if copy {
                    self.copy(ui.ctx());
                }
            });
        });
    }
}

impl eframe::App for Popup {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        match ctx.input(|i| i.viewport().focused) {
            Some(true) => self.focused_once = true,
            // A click elsewhere closes it, as the panel.
            Some(false) if self.focused_once => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
        self.keys(&ctx);
        let frame = egui::Frame::central_panel(root.style())
            .inner_margin(egui::Margin::same(gob_ui::SPACE_M as i8));
        self.reveal.frame(&ctx).show(root, |root| {
            egui::CentralPanel::default().frame(frame).show(root, |ui| {
                self.styles(ui);
                ui.add_space(gob_ui::SPACE_S);
                egui::Panel::bottom("footer")
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        ui.add_space(gob_ui::SPACE_S);
                        self.footer(ui);
                    });
                self.body(ui);
            });
        });
        self.replace_when_ready(&ctx);
        // Seen from its second frame on: the first has no sizes yet.
        self.frames += 1;
        if self.frames < 2 {
            ctx.request_repaint();
        } else if !self.reveal.started() {
            self.reveal.start(&ctx);
            if let Some(w) = self.window {
                kbg_platform::cloak(w, false);
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Reveal::CLEAR
    }
}

/// The selected text of the program in front.
fn selection() -> Option<String> {
    let mut selected = None;
    kbg_platform::transform_selection(|text| {
        selected = Some(text.to_string());
        None
    });
    selected.filter(|t| !t.trim().is_empty())
}

/// Where the popup goes for a text cursor at `caret` (physical pixels): under it, or above it
/// near the bottom of the screen.
fn place(caret: ScreenRect, work: ScreenRect, scale: f32) -> (f32, f32) {
    let px = |points: f32| (points * scale) as i32;
    let (w, h, gap) = (px(SIZE.x), px(SIZE.y), px(GAP));
    let x = caret.x.min(work.x + work.w - w - gap).max(work.x + gap);
    let under = caret.y + caret.h + gap;
    let y = if under + h <= work.y + work.h {
        under
    } else {
        (caret.y - gap - h).max(work.y)
    };
    (x as f32 / scale, y as f32 / scale)
}

pub fn run() -> eframe::Result {
    // Pressed again while it is open.
    if kbg_platform::focus_window(TITLE) {
        return Ok(());
    }
    // Debug builds: a text to look at the popup with, no other program touched.
    let sample = cfg!(debug_assertions)
        .then(|| std::env::var("KEYBOARD_GOBLOON_TEXT").ok())
        .flatten();
    let target = kbg_platform::front_window();
    let caret = std::thread::spawn(kbg_platform::text_cursor);
    let dir = kbg_settings::data_dir(kbg_platform::default_data_dir).map(Path::to_path_buf);
    let settings = dir.as_deref().map(Settings::load).unwrap_or_default();
    let source = sample.clone().or_else(selection).unwrap_or_default();
    let (model, problem) = if source.is_empty() {
        (None, Some(Problem::NothingSelected))
    } else if source.chars().count() > MAX_CHARS {
        (None, Some(Problem::TooLong))
    } else {
        // Loading while the window opens.
        match Model::start(dir.as_deref()) {
            Some(model) => (Some(model), None),
            None => (None, Some(Problem::NoModel)),
        }
    };
    let caret = caret.join().ok().flatten();
    let at = crate::anchor().or_else(|| caret.is_none().then(kbg_platform::cursor));
    let caret = match (at, caret) {
        (Some((x, y)), _) => ScreenRect { x, y, w: 0, h: 0 },
        (None, caret) => caret.unwrap_or_default(),
    };
    let (work, scale) = kbg_platform::work_area_at(caret.x, caret.y);
    let (x, y) = place(caret, work, scale);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size(SIZE)
            .with_resizable(false)
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_position([x, y]),
        ..Default::default()
    };
    let result = Arc::new(Mutex::new(None));
    let handed = result.clone();
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            let i18n = crate::load_i18n(&settings);
            crate::set_fonts(&cc.egui_ctx);
            crate::apply_style(&cc.egui_ctx, &settings);
            let window = crate::window_id(cc);
            if let Some(w) = window {
                kbg_platform::cloak(w, true);
            }
            let mut popup = Popup {
                i18n,
                source,
                problem,
                model,
                style: Style::Fix,
                answers: HashMap::new(),
                target,
                replacing: false,
                result: handed,
                focused_once: false,
                reveal: Reveal::new(RevealFrom::Above, kbg_platform::animations()),
                window,
                frames: 0,
            };
            popup.choose(Style::Fix, &cc.egui_ctx);
            Ok(Box::new(popup))
        }),
    )?;
    let text = result.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(text) = text.filter(|_| sample.is_none()) {
        put_back(target, text);
    }
    Ok(())
}

/// Pastes `text` over the selection of `target`; when that window does not come back to the front,
/// the text waits on the clipboard instead of landing in another program.
fn put_back(target: isize, text: String) {
    let start = Instant::now();
    while kbg_platform::front_window() != target {
        if start.elapsed() > RETURN_WAIT {
            kbg_platform::copy_text(&text);
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    kbg_platform::paste(move || Some(Pasted::Text(text)), true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_has_a_rule_and_its_language() {
        for style in Style::ALL {
            let ru = rule(style, "Привет, как дела");
            assert!(ru.ends_with("Russian too."), "{ru}");
            let en = rule(style, "Hello there");
            assert!(en.ends_with("same language as the text."), "{en}");
            assert!(!en.contains("вы"));
        }
        assert!(rule(Style::Professional, "скинь счёт").contains("«вы»"));
        // Ukrainian is not Russian.
        assert!(!rule(Style::Fix, "Привіт, як справи").contains("Russian"));
    }

    #[test]
    fn the_result_fits_where_the_selection_was() {
        assert_eq!(as_in_source("  teh cat \r\n", "the cat"), "  the cat \r\n");
        assert_eq!(as_in_source("a\r\nb", "A\nB"), "A\r\nB");
        assert_eq!(as_in_source("a", "<text>\nA\n</text>"), "A");
        // A tag of the text itself stays.
        assert_eq!(as_in_source("<b>a</b>", "<b>A</b>"), "<b>A</b>");
    }

    #[test]
    fn changed_words_are_marked() {
        let new = |a: &str, b: &'static str| -> Vec<&str> {
            changes(a, b)
                .into_iter()
                .filter(|c| c.1)
                .map(|c| c.0.trim())
                .collect()
        };
        assert_eq!(
            new("He dont know it", "He doesn't know it"),
            vec!["doesn't"]
        );
        assert_eq!(new("a b c", "a b c"), Vec::<&str>::new());
        assert_eq!(new("one two", "one and two."), vec!["and", "two."]);
        let whole: String = changes("a  b", "x\n\nb c").iter().map(|c| c.0).collect();
        assert_eq!(whole, "x\n\nb c");
    }

    #[test]
    fn the_popup_stays_on_the_screen() {
        let work = ScreenRect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let caret = |x, y| ScreenRect { x, y, w: 1, h: 20 };
        assert_eq!(place(caret(100, 100), work, 1.0), (100.0, 128.0));
        // Above near the bottom, moved left at the right edge.
        assert_eq!(place(caret(1900, 1000), work, 1.0), (1372.0, 712.0));
    }
}
