//! The first view, cards as Monitor Gobloon's screen cards: Keyboard Gobloon itself (on/off,
//! auto-switch, the hotkeys at a glance), then one card per keyboard layout with its language
//! pack (get, update, delete). Changing the hotkeys happens in the settings (the gear).

use eframe::egui::{self, RichText, Vec2};
use gob_ui::icon as glyph;
use kbg_core::{LayoutId, Layouts};
use kbg_settings::Action;

use crate::App;
use crate::hotkeys::{action_key, keys_text};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let out = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if app.app.enabled.is_none() {
                card(ui, true, |ui| not_running(app, ui));
                ui.add_space(gob_ui::SPACE_S);
            }
            card(ui, app.app.enabled == Some(true), |ui| main_card(app, ui));
            ui.add_space(gob_ui::SPACE_S);
            let installed = kbg_platform::SystemLayouts.installed();
            if installed.is_empty() {
                ui.label(RichText::new(app.i18n.tr("home-no-layouts")).weak());
            }
            for layout in installed {
                card(ui, true, |ui| layout_card(app, ui, layout));
                ui.add_space(gob_ui::SPACE_S);
            }
        });
    app.fit = Some((out.inner_rect.height(), out.content_size.y));
}

/// A card; a resting one (off) on the panel's own colour, as Monitor's sleeping screens.
fn card(ui: &mut egui::Ui, active: bool, add: impl FnOnce(&mut egui::Ui)) {
    let fill = if active {
        ui.visuals().window_fill
    } else {
        ui.visuals().panel_fill
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(gob_ui::RADIUS)
        .inner_margin(egui::Margin::same(gob_ui::SPACE_M as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// A card's head: the accent mark, a title with a small line under it, and `right` (a button).
fn head(ui: &mut egui::Ui, mark: &str, title: &str, sub: &str, right: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(mark).size(15.0).color(gob_ui::accent(ui)));
        ui.vertical(|ui| {
            ui.label(RichText::new(title).strong());
            ui.label(RichText::new(sub).small().weak());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
}

/// A button as Monitor's Sleep / Wake.
fn big_button(ui: &mut egui::Ui, enabled: bool, g: &str, text: &str) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(format!("{g}  {text}"))
            .corner_radius(gob_ui::RADIUS)
            .min_size(Vec2::new(0.0, 30.0)),
    )
}

/// A small line under a card's head: a mark and a text, in `color`.
fn status(ui: &mut egui::Ui, g: &str, text: &str, color: egui::Color32) {
    ui.label(RichText::new(format!("{g} {text}")).small().color(color));
}

fn not_running(app: &mut App, ui: &mut egui::Ui) {
    let mut start = false;
    head(
        ui,
        glyph::WARNING,
        &app.i18n.tr("panel-not-running"),
        &app.i18n.tr("panel-not-running-sub"),
        |ui| start = big_button(ui, true, glyph::PLAY, &app.i18n.tr("panel-start")).clicked(),
    );
    if start && let Some(exe) = crate::app_exe() {
        match std::process::Command::new(&exe).spawn() {
            Ok(_) => app.set_note(app.i18n.tr("panel-starting")),
            Err(e) => app.set_note(e.to_string()),
        }
    }
}

/// On/off, auto-switch and the hotkeys at a glance.
fn main_card(app: &mut App, ui: &mut egui::Ui) {
    let on = app.app.enabled;
    let sub = match on {
        Some(true) => app.i18n.tr("home-on"),
        Some(false) => app.i18n.tr("home-off"),
        None => app.i18n.tr("home-stopped"),
    };
    let mut toggle = false;
    head(ui, glyph::KEYBOARD, crate::APP_NAME, &sub, |ui| {
        let Some(on) = on else { return };
        let key = if on { "home-turn-off" } else { "home-turn-on" };
        let mut tip = app.i18n.tr("home-enabled-tip");
        if let Some(keys) = app.settings.hotkeys.get(Action::ToggleEnabled) {
            tip = format!("{tip} · {keys}");
        }
        toggle = big_button(ui, true, glyph::POWER, &app.i18n.tr(key))
            .on_hover_text(tip)
            .clicked();
    });
    if toggle && let Some(on) = on {
        app.set_enabled(!on);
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
    if ui
        .add(gob_ui::switch(
            &mut app.settings.fix_typos,
            app.i18n.tr("general-fix-typos"),
        ))
        .on_hover_text(app.i18n.tr("general-fix-typos-tip"))
        .changed()
    {
        app.save();
    }
    ui.separator();
    // The hotkeys, as Monitor's sleep hotkey under each screen: small, keys on the right.
    // Rows as tall as their small text, not as a button.
    ui.spacing_mut().interact_size.y = 0.0;
    ui.spacing_mut().item_spacing.y = gob_ui::SPACE_S;
    for action in Action::ALL {
        if app.settings.hotkeys.get(action).is_none() && action != Action::SwitchLayout {
            continue;
        }
        let keys = keys_text(&app.settings.hotkeys, action);
        ui.horizontal(|ui| {
            ui.label(RichText::new(app.i18n.tr(action_key(action))).small());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(keys).small().weak());
            });
        });
    }
}

/// A keyboard layout: its language and the language pack that auto-switching uses for it.
fn layout_card(app: &mut App, ui: &mut egui::Ui, layout: LayoutId) {
    let letters = kbg_platform::language_letters(layout);
    let code = letters.to_lowercase();
    let name = kbg_platform::language_name(layout);
    // The pack's version, whether it was downloaded, whether the catalog has a newer one.
    let pack = app.languages.pack(layout).map(|p| {
        (
            p.manifest.version,
            app.languages.downloaded(p),
            app.languages.update(p).is_some(),
        )
    });
    let sub = match pack {
        Some((version, true, _)) => app
            .i18n
            .trf("home-pack-downloaded", &[("version", version.into())]),
        Some((version, false, _)) => app
            .i18n
            .trf("home-pack-included", &[("version", version.into())]),
        None => app.i18n.tr("home-pack-none"),
    };
    let (mut get, mut update, mut delete) = (false, false, false);
    head(ui, &letters, &name, &sub, |ui| {
        if app.languages.busy(&code) {
            ui.spinner();
            return;
        }
        match pack {
            None => {
                get = big_button(
                    ui,
                    app.languages.can_download(),
                    glyph::DOWNLOAD_SIMPLE,
                    &app.i18n.tr("home-pack-get"),
                )
                .on_hover_text(app.i18n.tr("home-pack-get-tip"))
                .clicked();
            }
            Some((_, downloaded, newer)) => {
                if downloaded {
                    delete = gob_ui::icon_button(
                        ui,
                        true,
                        glyph::TRASH,
                        &app.i18n.tr("home-pack-delete"),
                    )
                    .clicked();
                }
                if newer {
                    update = big_button(
                        ui,
                        true,
                        glyph::ARROWS_CLOCKWISE,
                        &app.i18n.tr("home-pack-update"),
                    )
                    .clicked();
                }
            }
        }
    });
    // What auto-switching does for this language.
    let weak = ui.visuals().weak_text_color();
    match (pack, app.settings.auto_switch) {
        (Some(_), true) => status(
            ui,
            glyph::CHECK_CIRCLE,
            &app.i18n.tr("home-fixed"),
            gob_ui::accent(ui),
        ),
        (Some(_), false) => status(
            ui,
            glyph::PAUSE_CIRCLE,
            &app.i18n.tr("home-fixed-off"),
            weak,
        ),
        (None, _) => status(
            ui,
            glyph::MINUS_CIRCLE,
            &app.i18n.tr("home-not-fixed"),
            weak,
        ),
    }

    let ctx = ui.ctx().clone();
    if get && let Some(note) = app.languages.get(&code, &name, &app.i18n, &ctx) {
        app.set_note(note);
    }
    if update {
        app.languages.update_pack(layout, &ctx);
    }
    if delete && let Some(note) = app.languages.delete(layout, &app.i18n) {
        app.set_note(note);
    }
}
