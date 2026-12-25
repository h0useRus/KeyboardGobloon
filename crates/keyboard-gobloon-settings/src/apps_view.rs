//! The Apps tab: where words are not fixed by themselves. Two switches (full-screen programs,
//! remote desktops) and the user's own list, filled from the programs that are open now.

use eframe::egui::{self, RichText};
use gob_ui::icon as glyph;

use crate::App;

/// Made-up open programs for the demo's screenshots.
const DEMO_OPEN: [&str; 3] = ["Code.exe", "WindowsTerminal.exe", "Telegram.exe"];

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let mut changed = false;
    ui.label(RichText::new(app.i18n.tr("apps-intro")).small().weak());
    ui.add_space(gob_ui::SPACE_S);
    changed |= ui
        .add(gob_ui::switch(
            &mut app.settings.exclusions.full_screen,
            app.i18n.tr("apps-full-screen"),
        ))
        .on_hover_text(app.i18n.tr("apps-full-screen-tip"))
        .changed();
    ui.add_space(gob_ui::SPACE_XS);
    changed |= ui
        .add(gob_ui::switch(
            &mut app.settings.exclusions.remote,
            app.i18n.tr("apps-remote"),
        ))
        .on_hover_text(app.i18n.tr("apps-remote-tip"))
        .changed();
    ui.add_space(gob_ui::SPACE_M);
    ui.label(RichText::new(app.i18n.tr("apps-list")).strong());
    ui.add_space(gob_ui::SPACE_XS);
    let apps = &mut app.settings.exclusions.apps;
    if apps.is_empty() {
        ui.label(RichText::new(app.i18n.tr("apps-none")).weak());
    }
    let mut remove = None;
    for (i, exe) in apps.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if gob_ui::icon_button(ui, true, glyph::TRASH, &app.i18n.tr("apps-remove"))
                    .clicked()
                {
                    remove = Some(i);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(exe).truncate());
                });
            });
        });
    }
    if let Some(i) = remove {
        apps.remove(i);
        changed = true;
    }
    ui.add_space(gob_ui::SPACE_S);
    let mut picked = None;
    egui::ComboBox::from_id_salt("add-app")
        .selected_text(format!("{}  {}", glyph::PLUS, app.i18n.tr("apps-add")))
        .width(200.0)
        .show_ui(ui, |ui| {
            // Read when the list opens, not on every frame.
            let id = egui::Id::unique("open-apps");
            let pass = ui.ctx().cumulative_pass_nr();
            let known: Option<(u64, Vec<String>)> = ui.data(|d| d.get_temp(id));
            let open = match known {
                Some((last, open)) if pass.saturating_sub(last) <= 2 => open,
                _ if app.demo => DEMO_OPEN.map(String::from).to_vec(),
                _ => kbg_platform::open_apps(),
            };
            let mut any = false;
            for exe in &open {
                if !app.settings.exclusions.lists(exe) {
                    any = true;
                    if ui.selectable_label(false, exe).clicked() {
                        picked = Some(exe.clone());
                    }
                }
            }
            if !any {
                ui.label(RichText::new(app.i18n.tr("apps-add-none")).weak());
            }
            ui.data_mut(|d| d.insert_temp(id, (pass, open)));
        })
        .response
        .on_hover_text(app.i18n.tr("apps-add-tip"));
    if let Some(exe) = picked {
        app.settings.exclusions.apps.push(exe);
        changed = true;
    }
    if changed {
        app.save();
    }
}
