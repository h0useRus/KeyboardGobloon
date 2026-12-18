//! The first view: the main switches, the keyboard layouts with their language packs, and the
//! hotkeys at a glance. Changing them happens in the settings (the gear).

use eframe::egui::{self, RichText, Vec2};
use gob_ui::icon as glyph;
use kbg_core::Layouts;
use kbg_settings::Action;

use crate::hotkeys::{action_key, chip};
use crate::{App, View};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let out = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if app.app.enabled.is_none() {
                not_running(app, ui);
                ui.add_space(gob_ui::SPACE_S);
            }
            card(ui, |ui| switches(app, ui));
            ui.add_space(gob_ui::SPACE_S);
            card(ui, |ui| layouts(app, ui));
            ui.add_space(gob_ui::SPACE_S);
            card(ui, |ui| hotkeys(app, ui));
            ui.add_space(gob_ui::SPACE_S);
        });
    app.fit = Some((out.inner_rect.height(), out.content_size.y));
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(gob_ui::RADIUS)
        .inner_margin(egui::Margin::same(gob_ui::SPACE_M as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// A card's title, with a button to its page in the settings on the right.
fn title(app: &mut App, ui: &mut egui::Ui, g: &str, key: &str, page: View) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(g).color(gob_ui::accent(ui)));
        ui.label(RichText::new(app.i18n.tr(key)).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if gob_ui::icon_button(ui, true, glyph::PENCIL_SIMPLE, &app.i18n.tr("home-edit"))
                .clicked()
            {
                app.view = page;
            }
        });
    });
    ui.add_space(gob_ui::SPACE_XS);
}

fn not_running(app: &mut App, ui: &mut egui::Ui) {
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(glyph::WARNING).color(ui.visuals().warn_fg_color));
            ui.label(app.i18n.tr("panel-no-app"));
        });
        ui.add_space(gob_ui::SPACE_S);
        let start = egui::Button::new(format!("{}  {}", glyph::PLAY, app.i18n.tr("panel-start")))
            .corner_radius(gob_ui::RADIUS)
            .min_size(Vec2::new(0.0, 30.0));
        if ui.add(start).clicked()
            && let Some(exe) = crate::app_exe()
        {
            match std::process::Command::new(&exe).spawn() {
                Ok(_) => app.set_note(app.i18n.tr("panel-starting")),
                Err(e) => app.set_note(e.to_string()),
            }
        }
    });
}

fn switches(app: &mut App, ui: &mut egui::Ui) {
    let mut on = app.app.enabled.unwrap_or(false);
    let mut tip = app.i18n.tr("home-enabled-tip");
    if let Some(keys) = app.settings.hotkeys.get(Action::ToggleEnabled) {
        tip = format!("{tip} · {keys}");
    }
    let changed = ui
        .add_enabled(
            app.app.enabled.is_some(),
            gob_ui::switch(&mut on, app.i18n.tr("home-enabled")),
        )
        .on_hover_text(tip)
        .changed();
    if changed {
        app.set_enabled(on);
    }
    ui.add_space(gob_ui::SPACE_XS);
    if ui
        .add(gob_ui::switch(
            &mut app.settings.auto_switch,
            app.i18n.tr("general-auto-switch"),
        ))
        .on_hover_text(app.i18n.tr("general-auto-switch-tip"))
        .changed()
    {
        app.save();
    }
}

fn layouts(app: &mut App, ui: &mut egui::Ui) {
    title(app, ui, glyph::TRANSLATE, "home-layouts", View::Languages);
    let installed = kbg_platform::SystemLayouts.installed();
    if installed.is_empty() {
        ui.label(RichText::new(app.i18n.tr("home-no-layouts")).weak());
    }
    let mut open_languages = false;
    for layout in installed {
        ui.horizontal(|ui| {
            let letters = kbg_platform::language_letters(layout);
            chip(
                ui,
                RichText::new(letters)
                    .strong()
                    .monospace()
                    .color(gob_ui::accent(ui)),
            );
            let name = kbg_platform::language_name(layout);
            ui.add(egui::Label::new(name.clone()).truncate())
                .on_hover_text(name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if app.languages.serves(layout) {
                    let (text, tip) = if app.settings.auto_switch {
                        ("home-pack-ready", "home-pack-ready-tip")
                    } else {
                        ("home-pack-off", "home-pack-off-tip")
                    };
                    let color = if app.settings.auto_switch {
                        gob_ui::accent(ui)
                    } else {
                        ui.visuals().weak_text_color()
                    };
                    ui.label(
                        RichText::new(format!("{}  {}", glyph::CHECK_CIRCLE, app.i18n.tr(text)))
                            .small()
                            .color(color),
                    )
                    .on_hover_text(app.i18n.tr(tip));
                } else {
                    let get = egui::Button::new(
                        RichText::new(format!(
                            "{}  {}",
                            glyph::DOWNLOAD_SIMPLE,
                            app.i18n.tr("home-pack-get")
                        ))
                        .small(),
                    )
                    .corner_radius(gob_ui::RADIUS);
                    if ui
                        .add(get)
                        .on_hover_text(app.i18n.tr("home-pack-get-tip"))
                        .clicked()
                    {
                        open_languages = true;
                    }
                }
            });
        });
    }
    if open_languages {
        app.view = View::Languages;
    }
}

fn hotkeys(app: &mut App, ui: &mut egui::Ui) {
    title(app, ui, glyph::KEYBOARD, "home-hotkeys", View::Hotkeys);
    egui::Grid::new("home-hotkeys")
        .num_columns(2)
        .spacing([gob_ui::SPACE_M, gob_ui::SPACE_XS])
        .show(ui, |ui| {
            for action in Action::ALL {
                let keys = match app.settings.hotkeys.get(action) {
                    Some(hotkey) => hotkey.to_string(),
                    // Unbound, the Windows hotkey switches and the app follows.
                    None if action == Action::SwitchLayout => {
                        kbg_platform::system_switch_keys().join(", ")
                    }
                    None => continue,
                };
                ui.label(app.i18n.tr(action_key(action)));
                chip(ui, RichText::new(keys).small());
                ui.end_row();
            }
        });
}
