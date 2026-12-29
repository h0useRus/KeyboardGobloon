//! The About tab, as Monitor Gobloon's: logo, version, updates with their channel, support
//! (PayPal) and links. The panel checks and installs updates itself (update.rs).

use eframe::egui::{self, RichText, Vec2};
use gob_ui::icon as glyph;
use kbg_settings::UpdateChannel;

use crate::update::UpdateState;
use crate::{APP_NAME, App, VERSION};

pub const REPO_URL: &str = "https://github.com/h0useRus/KeyboardGobloon";
const SITE_URL: &str = "https://h0userus.github.io/keyboard-gobloon/";
pub const DONATE_URL: &str = "https://www.paypal.com/paypalme/h0userus";
/// The author's name is not translated.
const AUTHOR: &str = "Denis Ibragimov";

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let accent = gob_ui::accent(ui);
    ui.add_space(gob_ui::SPACE_S);
    ui.vertical_centered(|ui| {
        ui.add(egui::Image::new(&app.logo).fit_to_exact_size(Vec2::splat(64.0)));
        ui.add_space(gob_ui::SPACE_S);
        ui.label(RichText::new(APP_NAME).size(22.0).strong());
        // Version chip; alpha builds (x.y.z-alpha.n) are marked.
        let alpha = VERSION.contains('-');
        let text = if alpha {
            format!("v{VERSION}  ·  {}", app.i18n.tr("about-alpha"))
        } else {
            format!("v{VERSION}")
        };
        let fill = if alpha {
            ui.visuals().warn_fg_color.gamma_multiply(0.18)
        } else {
            accent.gamma_multiply(0.18)
        };
        ui.add(
            egui::Button::new(RichText::new(text).small().strong())
                .fill(fill)
                .stroke(egui::Stroke::NONE)
                .corner_radius(10)
                .sense(egui::Sense::hover()),
        );
        ui.add_space(gob_ui::SPACE_S);
        updates(app, ui);

        ui.add_space(gob_ui::SPACE_M);
        ui.label(RichText::new(app.i18n.tr("about-text")).size(14.0));
        ui.add_space(gob_ui::SPACE_XS);
        ui.label(RichText::new(app.i18n.trf("about-created", &[("name", AUTHOR.into())])).weak());

        ui.add_space(gob_ui::SPACE_M);
        // Support: the one accented call to action.
        let support = egui::Button::new(
            RichText::new(format!(
                "{}  {}",
                glyph::HEART,
                app.i18n.tr("about-support")
            ))
            .size(15.0)
            .color(ui.visuals().strong_text_color()),
        )
        .fill(accent.gamma_multiply(0.45))
        .stroke(egui::Stroke::new(1.0_f32, accent))
        .corner_radius(gob_ui::RADIUS)
        .min_size(Vec2::new(220.0, 36.0));
        if ui
            .add(support)
            .on_hover_text(app.i18n.tr("about-support-tip"))
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(DONATE_URL));
        }
        ui.add_space(gob_ui::SPACE_M);
        links(app, ui, accent);

        ui.add_space(gob_ui::SPACE_M);
        ui.separator();
        ui.add_space(gob_ui::SPACE_XS);
        ui.label(RichText::new(app.i18n.tr("about-license")).small().weak());
    });
}

/// The channel, where the check stands and its button, centered.
fn updates(app: &mut App, ui: &mut egui::Ui) {
    let choices = [
        (UpdateChannel::Release, "update-channel-release"),
        (UpdateChannel::Alpha, "update-channel-alpha"),
    ];
    let current = choices
        .iter()
        .find(|(c, _)| *c == app.settings.update_channel)
        .map_or_else(String::new, |(_, key)| app.i18n.tr(key));
    let mut picked = app.settings.update_channel;
    egui::ComboBox::from_id_salt("update-channel")
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (choice, key) in choices {
                ui.selectable_value(&mut picked, choice, app.i18n.tr(key))
                    .on_hover_text(app.i18n.tr(&format!("{key}-tip")));
            }
        })
        .response
        .on_hover_text(app.i18n.tr("update-channel-tip"));
    if picked != app.settings.update_channel {
        // What the last check found was for the other channel.
        app.settings.update_channel = picked;
        app.updater.forget();
        app.save();
    }

    let state = app.updater.state();
    ui.add_space(gob_ui::SPACE_XS);
    let weak = |t: String| RichText::new(t).weak();
    let line = match &state {
        UpdateState::Idle => None,
        UpdateState::Checking => Some(weak(format!(
            "{}  {}",
            glyph::HOURGLASS,
            app.i18n.tr("update-checking")
        ))),
        UpdateState::Downloading { version } => Some(weak(format!(
            "{}  {}",
            glyph::HOURGLASS,
            app.i18n
                .trf("update-downloading", &[("version", version.clone().into())])
        ))),
        UpdateState::UpToDate => Some(
            RichText::new(format!(
                "{}  {}",
                glyph::CHECK_CIRCLE,
                app.i18n.tr("update-latest")
            ))
            .color(gob_ui::accent(ui)),
        ),
        UpdateState::Available { version } => Some(
            RichText::new(format!(
                "{}  {}",
                glyph::GIFT,
                app.i18n
                    .trf("update-available", &[("version", version.clone().into())])
            ))
            .strong(),
        ),
        UpdateState::Failed { .. } => Some(
            RichText::new(format!(
                "{}  {}",
                glyph::WARNING,
                app.i18n.tr("update-error")
            ))
            .color(ui.visuals().warn_fg_color),
        ),
        UpdateState::InstallFailed { error } => Some(
            RichText::new(format!(
                "{}  {}",
                glyph::WARNING,
                app.i18n
                    .trf("update-install-error", &[("error", error.clone().into())])
            ))
            .color(ui.visuals().warn_fg_color),
        ),
    };
    if let Some(text) = line {
        let r = ui.label(text);
        if let UpdateState::Failed { error } = &state {
            r.on_hover_text(error);
        }
    }
    if matches!(
        state,
        UpdateState::Checking | UpdateState::Downloading { .. }
    ) {
        return;
    }
    ui.add_space(gob_ui::SPACE_XS);
    if matches!(state, UpdateState::Available { .. }) {
        let install = ui
            .add_enabled(
                !cfg!(debug_assertions),
                egui::Button::new(format!(
                    "{}  {}",
                    glyph::DOWNLOAD_SIMPLE,
                    app.i18n.tr("update-install")
                ))
                .corner_radius(gob_ui::RADIUS),
            )
            .on_disabled_hover_text(app.i18n.tr("update-debug"));
        if install.clicked() {
            app.updater.download();
        }
    } else if ui
        .add(
            egui::Button::new(format!(
                "{}  {}",
                glyph::ARROWS_CLOCKWISE,
                app.i18n.tr("update-check")
            ))
            .corner_radius(gob_ui::RADIUS),
        )
        .clicked()
    {
        let channel = app.settings.update_channel;
        app.updater.check(false, channel);
    }
}

/// Website, source, issues and releases: one centered row when it fits, else two.
fn links(app: &App, ui: &mut egui::Ui, accent: egui::Color32) {
    let links = [
        (glyph::GLOBE, "about-website", SITE_URL.to_string()),
        (glyph::GITHUB_LOGO, "about-source", REPO_URL.to_string()),
        (glyph::BUG, "about-issues", format!("{REPO_URL}/issues")),
        (
            glyph::DOWNLOAD_SIMPLE,
            "about-releases",
            format!("{REPO_URL}/releases"),
        ),
    ];
    let gap = gob_ui::SPACE_M;
    let width = |items: &[(&str, &str, String)], ui: &egui::Ui| -> f32 {
        items
            .iter()
            .map(|(g, k, _)| {
                let text = format!("{g}  {}", app.i18n.tr(k));
                ui.fonts_mut(|f| {
                    f.layout_no_wrap(text, egui::TextStyle::Body.resolve(ui.style()), accent)
                        .size()
                        .x
                }) + gap
            })
            .sum::<f32>()
            - gap
    };
    let rows: Vec<&[(&str, &str, String)]> = if width(&links, ui) <= ui.available_width() {
        vec![&links[..]]
    } else {
        vec![&links[..2], &links[2..]]
    };
    for row in rows {
        let w = width(row, ui);
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
            for (glyph, key, url) in row {
                ui.hyperlink_to(format!("{glyph}  {}", app.i18n.tr(key)), url);
                ui.add_space(gap - ui.spacing().item_spacing.x);
            }
        });
    }
}
