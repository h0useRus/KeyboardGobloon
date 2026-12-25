//! The Words tab: the user's own words, which are never fixed, and replacements typed for them as
//! a word ends. Both are added in fields above their list and removed on it.

use eframe::egui::{self, RichText};
use gob_ui::icon as glyph;
use kbg_settings::Words;

use crate::App;

/// What the fields hold until it is added.
#[derive(Default)]
pub struct Drafts {
    word: String,
    from: String,
    to: String,
}

const FROM_WIDTH: f32 = 110.0;
/// The button at the end of the replacement's field that opens the symbols.
const SYMBOLS_BUTTON: f32 = 48.0;
/// The symbols to pick from: no key types them, and Alt codes (Alt+0169) do not reach the panel's
/// fields.
const SYMBOLS: &str = "©®™§¶†‡•·…–—«»„“”‘’‹›¿¡№\
    €£¥¢₽₴₸₹₿°‰ªº¹²³½¼¾±×÷≠≈≤≥∞√∑∏∫∂∆µπΩ\
    ←↑→↓↔⇐⇒⇔✓✗★☆♥♦♣♠☎✉αβγδελσφω";
const SYMBOL_COLUMNS: usize = 12;
const SYMBOL_SIZE: f32 = 28.0;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if app.demo && app.settings.words == Words::default() {
        app.settings.words = Words {
            own: ["Gobloon", "Гоблун", "kubectl"].map(String::from).to_vec(),
            replace: [("(c)", "©"), ("omw", "on my way")]
                .map(|(a, b)| (a.into(), b.into()))
                .to_vec(),
        };
    }
    let changed = own_words(app, ui);
    ui.add_space(gob_ui::SPACE_M);
    if replacements(app, ui) | changed {
        app.save();
    }
}

fn title(app: &App, ui: &mut egui::Ui, title: &str, intro: &str) {
    ui.label(RichText::new(app.i18n.tr(title)).strong());
    ui.label(RichText::new(app.i18n.tr(intro)).small().weak());
    ui.add_space(gob_ui::SPACE_XS);
}

fn field<'a>(text: &'a mut String, hint: String, width: f32) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text)
        .hint_text(hint)
        .desired_width(width)
        .margin(egui::vec2(gob_ui::SPACE_S, gob_ui::SPACE_XS))
}

/// Enter in a field adds what it holds.
fn entered(ui: &egui::Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

fn own_words(app: &mut App, ui: &mut egui::Ui) -> bool {
    title(app, ui, "words-own", "words-own-intro");
    let mut changed = false;
    ui.horizontal(|ui| {
        let ready = Words::word(&app.drafts.word).is_some();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add = gob_ui::icon_button(ui, ready, glyph::PLUS, &app.i18n.tr("words-add"));
            let hint = app.i18n.tr("words-own-hint");
            let width = ui.available_width();
            let edit = ui.add(field(&mut app.drafts.word, hint, width));
            if (add.clicked() || entered(ui, &edit)) && ready {
                changed = app.settings.words.add(&app.drafts.word);
                app.drafts.word.clear();
                edit.request_focus();
            }
        });
    });
    ui.add_space(gob_ui::SPACE_XS);
    let own = &mut app.settings.words.own;
    if own.is_empty() {
        ui.label(RichText::new(app.i18n.tr("words-own-none")).weak());
        return changed;
    }
    let tip = app.i18n.tr("words-remove");
    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(gob_ui::SPACE_XS);
        for (i, word) in own.iter().enumerate() {
            let chip = egui::Button::new(format!("{word}  {}", glyph::X))
                .corner_radius(gob_ui::RADIUS)
                .truncate();
            if ui.add(chip).on_hover_text(&tip).clicked() {
                remove = Some(i);
            }
        }
    });
    if let Some(i) = remove {
        own.remove(i);
        changed = true;
    }
    changed
}

/// The button at the end of the replacement's field `edit`, which opens the symbols like Windows'
/// character map. A picked one goes where the cursor is.
fn symbols(app: &mut App, ui: &mut egui::Ui, edit: &egui::Response) {
    let mut rect = edit.rect;
    rect.min.x = rect.max.x - SYMBOLS_BUTTON;
    let button = egui::Button::new(format!("Ω {}", glyph::CARET_DOWN))
        .frame_when_inactive(false)
        .wrap_mode(egui::TextWrapMode::Extend);
    let button = ui
        .put(rect, button)
        .on_hover_text(app.i18n.tr("words-symbols"));
    egui::Popup::menu(&button)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            let font = egui::TextStyle::Heading.resolve(ui.style());
            // Without Windows' fonts a few are missing.
            let known = |c: &char| ui.fonts_mut(|f| f.has_glyphs(&font, &c.to_string()));
            let symbols: Vec<char> = SYMBOLS.chars().filter(known).collect();
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.spacing_mut().button_padding = egui::Vec2::ZERO;
            for row in symbols.chunks(SYMBOL_COLUMNS) {
                ui.horizontal(|ui| {
                    for symbol in row {
                        let text = RichText::new(*symbol).font(font.clone());
                        let cell = egui::Button::new(text).frame_when_inactive(false);
                        if ui.add_sized([SYMBOL_SIZE; 2], cell).clicked() {
                            insert(ui.ctx(), edit.id, &mut app.drafts.to, *symbol);
                        }
                    }
                });
            }
        });
}

/// Puts `symbol` in the field `id` over its selection and leaves the cursor after it.
fn insert(ctx: &egui::Context, id: egui::Id, text: &mut String, symbol: char) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let end = text.chars().count();
    let (from, to) = state.cursor.char_range().map_or((end, end), |r| {
        let (a, b) = (r.primary.index.0.min(end), r.secondary.index.0.min(end));
        (a.min(b), a.max(b))
    });
    *text = (text.chars().take(from))
        .chain([symbol])
        .chain(text.chars().skip(to))
        .collect();
    let after = egui::text::CCursor::new(from + 1);
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(after)));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

fn replacements(app: &mut App, ui: &mut egui::Ui) -> bool {
    title(app, ui, "words-replace", "words-replace-intro");
    let mut changed = false;
    ui.horizontal(|ui| {
        let ready =
            Words::word(&app.drafts.from).is_some() && Words::replacement(&app.drafts.to).is_some();
        let from = ui.add(field(
            &mut app.drafts.from,
            app.i18n.tr("words-from-hint"),
            FROM_WIDTH,
        ));
        ui.label(RichText::new(glyph::ARROW_RIGHT).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add = gob_ui::icon_button(ui, ready, glyph::PLUS, &app.i18n.tr("words-add"));
            let hint = app.i18n.tr("words-to-hint");
            let width = ui.available_width();
            // The text ends before the symbols' button.
            let margin = egui::Margin {
                right: SYMBOLS_BUTTON as i8,
                ..egui::Margin::symmetric(gob_ui::SPACE_S as i8, gob_ui::SPACE_XS as i8)
            };
            let to = ui.add(field(&mut app.drafts.to, hint, width).margin(margin));
            symbols(app, ui, &to);
            if (add.clicked() || entered(ui, &to)) && ready {
                changed = app
                    .settings
                    .words
                    .add_replacement(&app.drafts.from, &app.drafts.to);
                app.drafts.from.clear();
                app.drafts.to.clear();
                from.request_focus();
            }
        });
    });
    ui.add_space(gob_ui::SPACE_XS);
    let list = &mut app.settings.words.replace;
    if list.is_empty() {
        ui.label(RichText::new(app.i18n.tr("words-replace-none")).weak());
        return changed;
    }
    let tip = app.i18n.tr("words-remove");
    let mut remove = None;
    for (i, (from, to)) in list.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(FROM_WIDTH, ui.available_height()),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(from).strong()).truncate());
                },
            );
            ui.label(RichText::new(glyph::ARROW_RIGHT).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if gob_ui::icon_button(ui, true, glyph::TRASH, &tip).clicked() {
                    remove = Some(i);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(to).truncate());
                });
            });
        });
    }
    if let Some(i) = remove {
        list.remove(i);
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_go_where_the_cursor_is() {
        let (ctx, id) = (egui::Context::default(), egui::Id::unique("to"));
        let mut text = String::new();
        insert(&ctx, id, &mut text, '©');
        insert(&ctx, id, &mut text, '→');
        assert_eq!(text, "©→");
        // The text got shorter than the cursor's place.
        text = "а".into();
        insert(&ctx, id, &mut text, '™');
        assert_eq!(text, "а™");
        // Over a selection.
        let mut state = egui::TextEdit::load_state(&ctx, id).unwrap();
        let at = egui::text::CCursor::new;
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(at(0), at(1))));
        state.store(&ctx, id);
        insert(&ctx, id, &mut text, '№');
        assert_eq!(text, "№™");
    }
}
