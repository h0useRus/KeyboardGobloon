//! `KeyboardGobloonSettings.exe --edit`: a popup at the text cursor that offers the selected text
//! with its mistakes fixed or in other words, as phone keyboards do, or as a prompt made ready for
//! an AI assistant (prompt.rs), made by the language model the user chose (setup.rs). Enter puts the result in place of the selection, Ctrl+C copies it, Esc leaves
//! everything as it was. Nothing is replaced unseen.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Vec2, text::LayoutJob};
use gob_i18n::I18n;
use gob_ui::{Reveal, RevealFrom, icon as glyph};
use kbg_platform::{Pasted, ScreenRect};
use kbg_settings::{AiService, Language, Settings};

use crate::download::{self, Download};
use crate::model::{Answer, Model, State};
use crate::model_view;
use crate::online::Service;
use crate::prompt::{self, Parts, Target};
use crate::rtl;
use crate::translate;

/// The command line flag.
pub const FLAG: &str = "--edit";
/// After [`FLAG`]: open with the prompt for an AI assistant.
const PROMPT: &str = "prompt";
/// After [`FLAG`]: open with the translation.
const TRANSLATE: &str = "translate";
/// Not the panel's title, by which the app finds the panel.
const TITLE: &str = "Keyboard Gobloon: text";
const RULES: &str = include_str!("edit.toml");
const SIZE: Vec2 = Vec2::new(760.0, 360.0);
/// Between the popup and the line of the text cursor, in points.
const GAP: f32 = 8.0;
/// The model takes the text and its result together (model.rs, CONTEXT).
const MAX_CHARS: usize = 6000;
/// More words than this are not compared for the marks on what changed.
const MAX_COMPARED: usize = 1500;
/// How long the program gets to come back to the front before the result is pasted.
const RETURN_WAIT: Duration = Duration::from_secs(1);
/// After a language was picked, before the text is sent.
const PICK_WAIT: Duration = Duration::from_millis(400);
/// VK_RETURN
const ENTER: u16 = 0x0D;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Style {
    Fix,
    Rephrase,
    Professional,
    Friendly,
    Shorter,
    /// Not a style either: the text in another language (translate.rs).
    Translate,
    /// Not a style: the text is a rough prompt, made ready for an AI assistant.
    Prompt,
}

impl Style {
    const ALL: [Style; 7] = [
        Style::Fix,
        Style::Rephrase,
        Style::Professional,
        Style::Friendly,
        Style::Shorter,
        Style::Translate,
        Style::Prompt,
    ];

    /// Its rule in edit.toml (the prompt has prompt.toml); its name is `edit-<id>` in the translations.
    fn id(self) -> &'static str {
        match self {
            Style::Fix => "fix",
            Style::Rephrase => "rephrase",
            Style::Professional => "professional",
            Style::Friendly => "friendly",
            Style::Shorter => "shorter",
            Style::Translate => TRANSLATE,
            Style::Prompt => PROMPT,
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Style::Fix => glyph::CHECK_CIRCLE,
            Style::Rephrase => glyph::ARROWS_CLOCKWISE,
            Style::Professional => glyph::BRIEFCASE,
            Style::Friendly => glyph::SMILEY,
            Style::Shorter => glyph::SCISSORS,
            Style::Translate => glyph::TRANSLATE,
            Style::Prompt => glyph::ROBOT,
        }
    }
}

/// How each assistant likes its prompt: tags, headings, a list.
fn target_glyph(target: Target) -> &'static str {
    match target {
        Target::Claude => glyph::CODE,
        Target::ChatGpt => glyph::HASH,
        Target::Gemini => glyph::LIST_BULLETS,
    }
}

/// Cyrillic letters, none of them only in Ukrainian or Belarusian.
pub fn russian(text: &str) -> bool {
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

/// The model's answer without the tags it was given the text in.
fn untagged(answer: &str) -> &str {
    let answer = answer.trim();
    let answer = answer.strip_prefix("<text>").unwrap_or(answer);
    answer.strip_suffix("</text>").unwrap_or(answer).trim()
}

/// The `result` with the spaces around and the line ends of the selected `source`.
fn as_in_source(source: &str, result: &str) -> String {
    let result = result.trim();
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum Problem {
    NothingSelected,
    TooLong,
    /// Windows lacks a library the engine needs.
    NoRuntime,
    /// Not downloaded yet: offered here.
    NoModel,
    CannotStart,
}

struct Popup {
    i18n: I18n,
    source: String,
    problem: Option<Problem>,
    dir: Option<PathBuf>,
    download: Option<Download>,
    model: Option<Model>,
    /// The online service the text goes to, by name; none = it stays on this computer.
    service: Option<String>,
    style: Style,
    /// Whom the prompt is for.
    target_ai: Target,
    /// The language of the translation.
    language: Language,
    /// Picked just now: translated and kept from then on.
    language_due: Option<Instant>,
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
            .filter(|a| self.style != Style::Prompt || self.parts(a).has_task())
            .map(|a| as_in_source(&self.source, &self.result_of(a)))
            .filter(|t| !t.trim().is_empty())
    }

    /// The source as the model gets it.
    fn text(&self) -> String {
        self.source.trim().replace("\r\n", "\n")
    }

    /// The sorted prompt in `answer`, as far as it is.
    fn parts(&self, answer: &Answer) -> Parts {
        let lines = answer.text();
        if answer.state() == State::Done {
            Parts::finished(&self.text(), &lines)
        } else {
            Parts::read(&self.text(), &lines)
        }
    }

    /// What `answer` to the current style gives.
    fn result_of(&self, answer: &Answer) -> String {
        if self.style == Style::Prompt {
            self.parts(answer)
                .build(self.target_ai, russian(&self.source))
        } else {
            untagged(&answer.text()).into()
        }
    }

    /// The same answer serves every assistant; the pick is kept for the next time.
    fn pick_target(&mut self, target: Target) {
        if self.target_ai == target {
            return;
        }
        self.target_ai = target;
        if let Some(dir) = &self.dir {
            let mut settings = Settings::load(dir);
            settings.prompt_target = target;
            let _ = settings.save(dir);
        }
    }

    /// Translates into `language` instead; the pick is kept for the next text like this one.
    /// Asked and saved a moment later, so stepping through the list with the keys sends only the last one.
    fn pick_language(&mut self, language: Language, ctx: &egui::Context) {
        if self.language == language {
            return;
        }
        self.language = language;
        self.answers.remove(&Style::Translate);
        self.language_due = Some(Instant::now() + PICK_WAIT);
        ctx.request_repaint_after(PICK_WAIT);
    }

    /// Goes on with the picked language once no other followed.
    fn translate_when_picked(&mut self, ctx: &egui::Context) {
        let Some(due) = self.language_due else {
            return;
        };
        let left = due.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
            return;
        }
        self.language_due = None;
        if let Some(dir) = &self.dir {
            let mut settings = Settings::load(dir);
            translate::remember(&mut settings, &self.source, self.language);
            let _ = settings.save(dir);
        }
        if self.style == Style::Translate {
            self.choose(Style::Translate, ctx);
        }
    }

    /// Loads the model and starts with the picked style.
    fn begin(&mut self, ctx: &egui::Context) {
        let load = |dir: &Path| Model::start(dir, &Settings::load(dir));
        self.model = self.dir.as_deref().and_then(load);
        self.problem = self.model.is_none().then_some(Problem::CannotStart);
        self.choose(self.style, ctx);
    }

    /// The model's download: the offer, then how far it is.
    fn offer(&mut self, ui: &mut egui::Ui) {
        let Some(download) = &mut self.download else {
            return;
        };
        let state = download.state();
        if state == download::State::Ready {
            self.begin(ui.ctx());
            return;
        }
        ui.ctx().request_repaint_after(Download::EVERY);
        let size = download::gigabytes(download::TOTAL);
        ui.label(self.i18n.trf("edit-offer", &[("size", size.into())]));
        ui.label(RichText::new(self.i18n.tr("model-get-tip")).small().weak());
        ui.add_space(gob_ui::SPACE_S);
        model_view::progress(ui, &self.i18n, &state);
        let running = matches!(state, download::State::Running { .. });
        if running || state == download::State::Checking {
            let text = RichText::new(self.i18n.tr("edit-offer-closing"));
            ui.label(text.small().weak());
        }
        ui.add_space(gob_ui::SPACE_S);
        if let Some((g, text)) = model_view::button(&self.i18n, &state)
            && ui
                .add(egui::Button::new(format!("{g}  {text}")).corner_radius(gob_ui::RADIUS))
                .clicked()
        {
            if running {
                download.pause();
            } else {
                download.start();
            }
        }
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
            let text = self.text();
            let answer = if style == Style::Prompt {
                model.ask_messages(prompt::messages(&text, russian(&text)), &text, ctx)
            } else if style == Style::Translate {
                model.ask(&translate::rule(RULES, self.language), &text, ctx)
            } else {
                model.ask(&rule(style, &text), &text, ctx)
            };
            self.answers.insert(style, answer);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let (up, down, left, right, enter, copy, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Enter),
                i.events.contains(&egui::Event::Copy),
                i.key_pressed(egui::Key::Escape),
            )
        });
        // With the list of languages open, Esc closes only that.
        if esc && !egui::Popup::is_any_open(ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.problem.is_none() && left != right {
            let at = Style::ALL.iter().position(|&s| s == self.style);
            let step = if right { 1 } else { Style::ALL.len() - 1 };
            let next = (at.unwrap_or(0) + step) % Style::ALL.len();
            self.choose(Style::ALL[next], ctx);
        }
        if self.style == Style::Prompt && up != down {
            let at = Target::ALL.iter().position(|&t| t == self.target_ai);
            let step = if down { 1 } else { Target::ALL.len() - 1 };
            self.pick_target(Target::ALL[(at.unwrap_or(0) + step) % Target::ALL.len()]);
        }
        if self.style == Style::Translate && self.problem.is_none() && up != down {
            let at = Language::ALL.iter().position(|&l| l == self.language);
            let step = if down { 1 } else { Language::ALL.len() - 1 };
            let next = (at.unwrap_or(0) + step) % Language::ALL.len();
            self.pick_language(Language::ALL[next], ctx);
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
            // Busy: the window stays, to try again.
            if kbg_platform::copy_text(&text) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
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
        if self.style == Style::Prompt && self.problem.is_none() {
            ui.add_space(gob_ui::SPACE_XS);
            ui.horizontal(|ui| {
                ui.visuals_mut().selection.stroke.color = ui.visuals().strong_text_color();
                ui.set_min_height(gob_ui::TOOLBAR_BUTTON);
                ui.label(RichText::new(self.i18n.tr("edit-prompt-for")).weak());
                for target in Target::ALL {
                    let open = self.target_ai == target;
                    if gob_ui::tab(ui, open, target_glyph(target), target.name()).clicked() {
                        self.pick_target(target);
                    }
                }
            });
        }
        if self.style == Style::Translate && self.problem.is_none() {
            self.languages(ui);
        }
    }

    /// The language of the translation.
    fn languages(&mut self, ui: &mut egui::Ui) {
        let name = |l: Language| self.i18n.tr(&format!("language-{}", l.id()));
        let mut picked = self.language;
        ui.add_space(gob_ui::SPACE_XS);
        ui.horizontal(|ui| {
            ui.set_min_height(gob_ui::TOOLBAR_BUTTON);
            ui.label(RichText::new(self.i18n.tr("edit-translate-into")).weak());
            egui::ComboBox::from_id_salt("translate-into")
                .selected_text(name(picked))
                .show_ui(ui, |ui| {
                    for language in Language::ALL {
                        ui.selectable_value(&mut picked, language, name(language));
                    }
                });
        });
        self.pick_language(picked, ui.ctx());
    }

    /// The result, or how far it is.
    fn body(&mut self, ui: &mut egui::Ui) {
        if self.problem == Some(Problem::NoModel) {
            self.offer(ui);
            return;
        }
        let weak = |ui: &mut egui::Ui, key: &str| {
            ui.label(RichText::new(self.i18n.tr(key)).weak());
        };
        if let Some(problem) = self.problem {
            match problem {
                Problem::NothingSelected => weak(ui, "edit-nothing-selected"),
                Problem::TooLong => weak(ui, "edit-too-long"),
                Problem::CannotStart => weak(ui, "edit-cannot-start"),
                Problem::NoRuntime => model_view::no_runtime(ui, &self.i18n),
                Problem::NoModel => {}
            }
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
                match answer.problem() {
                    Some(problem) => {
                        ui.label(RichText::new(problem.text(&self.i18n)).weak());
                    }
                    None => weak(ui, "edit-failed"),
                }
                return;
            }
            State::Writing | State::Done => {}
        }
        let prompt = self.style == Style::Prompt;
        if prompt && !self.parts(answer).has_task() {
            weak(
                ui,
                if state == State::Done {
                    "edit-failed"
                } else {
                    "edit-working"
                },
            );
            return;
        }
        let text = as_in_source(self.source.trim(), &self.result_of(answer));
        let doubtful = match self.style {
            _ if state != State::Done => Vec::new(),
            Style::Prompt => prompt::doubtful(&self.source, &text),
            Style::Translate => translate::doubtful(&self.source, &text),
            _ => Vec::new(),
        };
        let font = egui::TextStyle::Body.resolve(ui.style());
        let plain = ui.visuals().text_color();
        let accent = gob_ui::accent(ui);
        let compared = if state == State::Done && self.style == Style::Fix {
            changes(&self.source, &text)
        } else {
            vec![(text.as_str(), false)]
        };
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if text.lines().any(rtl::is_rtl) {
                    for line in by_line(&compared) {
                        right_to_left(ui, &line, &font, [plain, accent]);
                    }
                } else {
                    ui.add(egui::Label::new(marked(&compared, &font, [plain, accent])).wrap());
                }
                if state == State::Done && self.style == Style::Fix && text == self.source.trim() {
                    ui.add_space(gob_ui::SPACE_S);
                    weak(ui, "edit-no-mistakes");
                }
                if !doubtful.is_empty() {
                    ui.add_space(gob_ui::SPACE_S);
                    let words = [("words", doubtful.join(", ").into())];
                    let text = self.i18n.trf(
                        if prompt {
                            "edit-prompt-check"
                        } else {
                            "edit-translate-check"
                        },
                        &words,
                    );
                    ui.label(
                        RichText::new(format!("{}  {text}", glyph::WARNING))
                            .small()
                            .color(ui.visuals().warn_fg_color),
                    );
                }
            });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let ready = self.finished().is_some();
        ui.horizontal(|ui| {
            let (g, text) = match &self.service {
                Some(name) => {
                    let name = [("service", name.clone().into())];
                    (glyph::CLOUD, self.i18n.trf("edit-online", &name))
                }
                None => (glyph::LOCK_SIMPLE, self.i18n.tr("edit-private")),
            };
            ui.label(RichText::new(format!("{g}  {text}")).small().weak());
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
        self.translate_when_picked(&ctx);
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

/// `pieces` in the first colour, the new ones in the second.
fn marked<T: AsRef<str>>(
    pieces: &[rtl::Word<T>],
    font: &egui::FontId,
    [plain, accent]: [egui::Color32; 2],
) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (piece, new) in pieces {
        let color = if *new { accent } else { plain };
        let format = egui::TextFormat::simple(font.clone(), color);
        job.append(piece.as_ref(), 0.0, format);
    }
    job
}

/// `pieces` split where the lines end, without the line ends.
fn by_line<'a>(pieces: &[rtl::Word<&'a str>]) -> Vec<Vec<rtl::Word<&'a str>>> {
    let mut lines = vec![Vec::new()];
    for (piece, new) in pieces {
        for (i, part) in piece.split('\n').enumerate() {
            if i > 0 {
                lines.push(Vec::new());
            }
            if let Some(line) = lines.last_mut() {
                line.push((part.trim_end_matches('\r'), *new));
            }
        }
    }
    lines
}

/// One line of a text with Arabic or Persian in it, as it is read. Not to be selected with the
/// mouse: its words stand in another order than in the text.
fn right_to_left(
    ui: &mut egui::Ui,
    line: &[rtl::Word<&str>],
    font: &egui::FontId,
    colors: [egui::Color32; 2],
) {
    let whole: String = line.iter().map(|p| p.0).collect();
    if !rtl::is_rtl(&whole) {
        ui.add(egui::Label::new(marked(line, font, colors)).wrap());
        return;
    }
    let measure = |t: &str| {
        let galley = ui
            .painter()
            .layout_no_wrap(t.into(), font.clone(), colors[0]);
        galley.size().x
    };
    let words: Vec<rtl::Word<&str>> = line
        .iter()
        .flat_map(|(piece, new)| piece.split_whitespace().map(|w| (w, *new)))
        .collect();
    let shown = rtl::lines(&words, ui.available_width(), measure);
    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
        for mut part in shown {
            let last = part.len().saturating_sub(1);
            part.iter_mut().take(last).for_each(|w| w.0.push(' '));
            let job = marked(&part, font, colors);
            ui.add(egui::Label::new(job).extend().selectable(false));
        }
    });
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
    let dir = kbg_settings::data_dir(kbg_platform::default_data_dir).map(Path::to_path_buf);
    let settings = dir.as_deref().map(Settings::load).unwrap_or_default();
    let mut download = dir.clone().map(Download::new);
    let state = download.as_mut().map(Download::state);
    let online = settings.ai_service.filter(|s| *s != AiService::Local);
    let service = Service::of(&settings);
    // Nothing chosen yet, or the service's key is gone: the wizard instead. Who has the model on
    // this computer, or a part of it, from before there was a choice goes on with it.
    let nothing = matches!(state, Some(download::State::Missing { have: 0, .. }));
    if online.is_some() && service.is_none() || settings.ai_service.is_none() && nothing {
        return crate::setup::run();
    }
    let target = kbg_platform::front_window();
    let caret = std::thread::spawn(kbg_platform::text_cursor);
    let source = sample.clone().or_else(selection).unwrap_or_default();
    let style = if std::env::args().any(|a| a == PROMPT) {
        Style::Prompt
    } else if std::env::args().any(|a| a == TRANSLATE) {
        Style::Translate
    } else {
        Style::Fix
    };
    let ready = state == Some(download::State::Ready);
    let (model, problem) = if source.is_empty() {
        (None, Some(Problem::NothingSelected))
    } else if source.chars().count() > MAX_CHARS {
        (None, Some(Problem::TooLong))
    } else if let Some(service) = service {
        (Some(Model::Online(service)), None)
    } else if !kbg_platform::cpp_runtime() {
        (None, Some(Problem::NoRuntime))
    } else if !ready {
        (None, Some(Problem::NoModel))
    } else {
        // Loading while the window opens.
        let model = dir.as_deref().and_then(|d| Model::start(d, &settings));
        let problem = model.is_none().then_some(Problem::CannotStart);
        (model, problem)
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
            let service = online.map(|s| match s.name() {
                Some(name) => name.to_string(),
                None => settings.ai_address.clone(),
            });
            let language = translate::target(&settings, &source);
            let mut popup = Popup {
                i18n,
                source,
                problem,
                dir,
                download,
                model,
                service,
                style,
                target_ai: settings.prompt_target,
                language,
                language_due: None,
                answers: HashMap::new(),
                target,
                replacing: false,
                result: handed,
                focused_once: false,
                reveal: Reveal::new(RevealFrom::Above, kbg_platform::animations()),
                window,
                frames: 0,
            };
            popup.choose(style, &cc.egui_ctx);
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
        for style in Style::ALL
            .into_iter()
            .filter(|s| !matches!(s, Style::Prompt | Style::Translate))
        {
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
        assert_eq!(untagged("<text>\nA\n</text>"), "A");
        // A tag of the text itself stays.
        assert_eq!(untagged("<b>A</b>"), "<b>A</b>");
    }

    #[test]
    fn marked_pieces_are_split_at_the_line_ends() {
        let lines = by_line(&changes("a b\nc", "a x\r\nc d"));
        let text = |l: &[(&str, bool)]| l.iter().map(|p| p.0).collect::<String>();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            (text(&lines[0]), text(&lines[1])),
            ("a x".into(), "c d".into())
        );
        assert!(lines[0].contains(&("x", true)) && lines[1].contains(&("d", true)));
        assert_eq!(by_line(&[("a\n\nb", false)]).len(), 3);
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
        assert_eq!(place(caret(1900, 1000), work, 1.0), (1152.0, 632.0));
    }
}
