//! The panel's one screen: a row of tabs and the open tab's content under it.

use eframe::egui;
use gob_ui::icon as glyph;

use crate::{App, View};

const TABS: [(View, &str, &str); 6] = [
    (View::Home, glyph::HOUSE, "tab-home"),
    (View::Hotkeys, glyph::KEYBOARD, "tab-hotkeys"),
    (View::Words, glyph::BOOK_OPEN, "tab-words"),
    (View::Apps, glyph::APP_WINDOW, "tab-apps"),
    (View::General, glyph::SLIDERS_HORIZONTAL, "tab-general"),
    (View::About, glyph::INFO, "tab-about"),
];

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    row(app, ui);
    ui.add_space(gob_ui::SPACE_S);
    let out = egui::ScrollArea::vertical()
        // Each tab scrolls on its own.
        .id_salt(app.view as u8)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if app.view != View::Home {
                // Its switch is not seen here.
                app.voice.stop_test();
            }
            match app.view {
                View::Home => crate::home_view::show(app, ui),
                View::Hotkeys => {
                    if let Some(note) = app.recorder.show(ui, &app.i18n, &mut app.settings) {
                        app.save();
                        if let Some(note) = note {
                            app.set_note(note);
                        }
                    }
                }
                View::Words => crate::words_view::show(app, ui),
                View::Apps => crate::apps_view::show(app, ui),
                View::General => crate::general_view::show(app, ui),
                View::About => crate::about_view::show(app, ui),
            }
            ui.add_space(gob_ui::SPACE_S);
        });
    app.fit = Some((out.inner_rect.height(), out.content_size.y));
}

fn row(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        // Six named tabs fit the panel's width in the longer languages too.
        ui.spacing_mut().item_spacing.x = gob_ui::SPACE_XS;
        ui.spacing_mut().button_padding.x = gob_ui::SPACE_S;
        // The open tab's name in plain white (dark in the light theme): the accent is only its
        // background, a dark accent on itself is hard to read.
        ui.visuals_mut().selection.stroke.color = ui.visuals().strong_text_color();
        for (view, g, key) in TABS {
            let selected = app.view == view;
            if gob_ui::tab(ui, selected, g, &app.i18n.tr(key)).clicked() && !selected {
                app.recorder.stop();
                app.view = view;
            }
        }
    });
}
