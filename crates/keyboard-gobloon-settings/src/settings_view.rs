//! The settings behind the gear: the Hotkeys tab (hotkeys.rs), the Languages tab
//! (languages.rs), the General tab and the About tab (about_view.rs).

use eframe::egui;
use gob_ui::icon as glyph;
use kbg_settings::{Corner, Theme};

use crate::{App, View};

const TABS: [(View, &str, &str); 4] = [
    (View::Hotkeys, glyph::KEYBOARD, "tab-hotkeys"),
    (View::Languages, glyph::TRANSLATE, "tab-languages"),
    (View::General, glyph::SLIDERS_HORIZONTAL, "tab-general"),
    (View::About, glyph::INFO, "tab-about"),
];

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    tabs(app, ui);
    ui.add_space(gob_ui::SPACE_S);
    let out = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            match app.view {
                View::Hotkeys => {
                    if let Some(note) = app.recorder.show(ui, &app.i18n, &mut app.settings.hotkeys)
                    {
                        app.save();
                        if let Some(note) = note {
                            app.set_note(note);
                        }
                    }
                }
                View::Languages => {
                    if let Some(note) = app.languages.show(ui, &app.i18n) {
                        app.set_note(note);
                    }
                }
                View::About => crate::about_view::show(app, ui),
                _ => general(app, ui),
            }
            ui.add_space(gob_ui::SPACE_S);
        });
    app.fit = Some((out.inner_rect.height(), out.content_size.y));
}

/// The tabs in one row: with their names when they fit, else only the open one named.
fn tabs(app: &mut App, ui: &mut egui::Ui) {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let color = ui.visuals().text_color();
    let padding = 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
    let full: f32 = TABS
        .iter()
        .map(|(_, g, key)| {
            let text = format!("{g}  {}", app.i18n.tr(key));
            ui.fonts_mut(|f| f.layout_no_wrap(text, font.clone(), color).size().x) + padding
        })
        .sum();
    let named = full <= ui.available_width();
    ui.horizontal(|ui| {
        for (view, g, key) in TABS {
            let selected = app.view == view;
            let caption = app.i18n.tr(key);
            let clicked = if named || selected {
                gob_ui::tab(ui, selected, g, &caption).clicked()
            } else {
                ui.add(
                    egui::Button::new(g)
                        .corner_radius(gob_ui::RADIUS)
                        .min_size(egui::vec2(gob_ui::TOOLBAR_BUTTON, 0.0)),
                )
                .on_hover_text(caption)
                .clicked()
            };
            if clicked && !selected {
                app.recorder.stop();
                app.view = view;
            }
        }
    });
}

fn general(app: &mut App, ui: &mut egui::Ui) {
    let mut changed = false;
    let mut autostart = app.autostart;
    if ui
        .add(gob_ui::switch(
            &mut autostart,
            app.i18n.tr("general-autostart"),
        ))
        .changed()
    {
        let done = !app.demo
            && crate::app_exe().is_some_and(|exe| kbg_platform::set_autostart(&exe, autostart));
        if done {
            app.autostart = autostart;
        } else {
            app.set_note(app.i18n.tr("status-autostart-failed"));
        }
    }
    ui.add_space(gob_ui::SPACE_XS);
    changed |= ui
        .add(gob_ui::switch(
            &mut app.settings.auto_switch,
            app.i18n.tr("general-auto-switch"),
        ))
        .on_hover_text(app.i18n.tr("general-auto-switch-tip"))
        .changed();
    ui.add_space(gob_ui::SPACE_XS);
    changed |= ui
        .add(gob_ui::switch(
            &mut app.settings.lock_overlay,
            app.i18n.tr("general-lock-overlay"),
        ))
        .on_hover_text(app.i18n.tr("general-lock-overlay-tip"))
        .changed();
    ui.add_space(gob_ui::SPACE_M);
    egui::Grid::new("general")
        .num_columns(2)
        .spacing([gob_ui::SPACE_M, gob_ui::SPACE_S])
        .show(ui, |ui| {
            ui.label(app.i18n.tr("general-theme"));
            ui.horizontal(|ui| {
                for (t, g, key) in [
                    (Theme::System, glyph::DESKTOP, "theme-system"),
                    (Theme::Light, glyph::SUN, "theme-light"),
                    (Theme::Dark, glyph::MOON, "theme-dark"),
                ] {
                    let tip = if t == Theme::System {
                        app.i18n.tr("theme-system-tip")
                    } else {
                        app.i18n.tr(key)
                    };
                    if gob_ui::icon_toggle(ui, app.settings.theme == t, g, &tip).clicked()
                        && app.settings.theme != t
                    {
                        app.settings.theme = t;
                        crate::apply_style(ui.ctx(), &app.settings);
                        changed = true;
                    }
                }
            });
            ui.end_row();

            ui.label(app.i18n.tr("general-accent"));
            ui.horizontal(|ui| {
                let mut rgb = app.settings.accent.unwrap_or(crate::DEFAULT_ACCENT);
                if gob_ui::color_button(ui, &mut rgb, &app.i18n.tr("general-accent")).changed() {
                    app.settings.accent = (rgb != crate::DEFAULT_ACCENT).then_some(rgb);
                    crate::apply_style(ui.ctx(), &app.settings);
                    app.accent_unsaved = true;
                }
                if gob_ui::icon_button(
                    ui,
                    app.settings.accent.is_some(),
                    glyph::ARROW_COUNTER_CLOCKWISE,
                    &app.i18n.tr("general-accent-reset"),
                )
                .clicked()
                {
                    app.settings.accent = None;
                    crate::apply_style(ui.ctx(), &app.settings);
                    changed = true;
                }
            });
            ui.end_row();

            ui.label(app.i18n.tr("general-lock-corner"));
            let corner_name = |c: Corner| app.i18n.tr(&format!("corner-{}", c.id()));
            let mut corner = app.settings.lock_overlay_corner;
            ui.add_enabled_ui(app.settings.lock_overlay, |ui| {
                egui::ComboBox::from_id_salt("lock-corner")
                    .selected_text(corner_name(corner))
                    .show_ui(ui, |ui| {
                        for c in Corner::ALL {
                            ui.selectable_value(&mut corner, c, corner_name(c));
                        }
                    });
            });
            if corner != app.settings.lock_overlay_corner {
                app.settings.lock_overlay_corner = corner;
                // Saved first, so the app shows the sample where it now goes.
                app.save();
                if !app.demo {
                    kbg_platform::preview_lock_overlay();
                }
            }
            ui.end_row();

            ui.label(app.i18n.tr("general-language"));
            let system = app.i18n.tr("general-language-system");
            let languages = app.i18n.languages();
            let current = languages
                .iter()
                .find(|(code, _)| *code == app.settings.language)
                .map_or(system.clone(), |(_, name)| name.clone());
            let mut picked = app.settings.language.clone();
            egui::ComboBox::from_id_salt("language")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut picked, String::new(), system);
                    for (code, name) in languages {
                        ui.selectable_value(&mut picked, code, name);
                    }
                });
            if picked != app.settings.language {
                app.settings.language = picked;
                crate::set_language(&mut app.i18n, &app.settings.language);
                changed = true;
            }
            ui.end_row();
        });
    // The picker changes the colour on every frame of a drag: saved once it is let go.
    if app.accent_unsaved && !ui.input(|i| i.pointer.any_down()) {
        app.accent_unsaved = false;
        changed = true;
    }
    if changed {
        app.save();
    }
}
