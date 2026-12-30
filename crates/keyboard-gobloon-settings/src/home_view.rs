//! The Home tab, cards as Monitor Gobloon's screen cards: Keyboard Gobloon itself (on/off, what it
//! fixes), one card per keyboard layout with its language pack (get, update, delete), then the
//! language model for the selected text.

use eframe::egui::{self, RichText, Vec2};
use gob_ui::icon as glyph;
use kbg_core::{LayoutId, Layouts};
use kbg_settings::{Action, AiService};

use crate::download::State;
use crate::{App, model_view};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if app.app.enabled.is_none() {
        card(ui, true, |ui| not_running(app, ui));
        ui.add_space(gob_ui::SPACE_S);
    }
    card(ui, app.app.enabled == Some(true), |ui| main_card(app, ui));
    let installed = kbg_platform::SystemLayouts.installed();
    if installed.is_empty() {
        ui.add_space(gob_ui::SPACE_S);
        ui.label(RichText::new(app.i18n.tr("home-no-layouts")).weak());
    }
    for layout in installed {
        ui.add_space(gob_ui::SPACE_S);
        card(ui, true, |ui| layout_card(app, ui, layout));
    }
    ui.add_space(gob_ui::SPACE_S);
    card(ui, true, |ui| model_card(app, ui));
    ui.add_space(gob_ui::SPACE_S);
    card(ui, true, |ui| voice_card(app, ui));
}

/// Voice typing: its keys and the speech models of the installed layouts' languages.
fn voice_card(app: &mut App, ui: &mut egui::Ui) {
    let i18n = &app.i18n;
    let sub = match app.settings.hotkeys.get(Action::VoiceInput) {
        Some(keys) if keys.hold => {
            let time = crate::hotkeys::seconds(i18n, app.settings.long_press_ms);
            let keys = keys.held(false).to_string();
            i18n.trf(
                "voice-sub-hold",
                &[("keys", keys.into()), ("time", time.into())],
            )
        }
        Some(keys) => i18n.trf("voice-sub", &[("keys", keys.to_string().into())]),
        None => i18n.tr("model-sub-no-keys"),
    };
    let languages = app.voice.languages();
    let megabytes = |bytes: u64| format!("{:.0}", bytes as f64 / 1e6);
    let progress = app.voice.progress();
    let (mut get, mut delete) = (false, false);
    head(ui, glyph::MICROPHONE, &i18n.tr("voice-title"), &sub, |ui| {
        if progress.is_some() {
            ui.spinner();
            return;
        }
        if !languages.models.is_empty() {
            let size = megabytes(languages.models.iter().map(|m| m.bytes).sum());
            let text = i18n.trf("voice-get", &[("size", size.into())]);
            get = big_button(ui, !app.demo, glyph::DOWNLOAD_SIMPLE, &text)
                .on_hover_text(i18n.tr("voice-get-tip"))
                .clicked();
        }
        if !languages.ready.is_empty() {
            let tip = i18n.tr("voice-delete");
            delete = gob_ui::icon_button(ui, !app.demo, glyph::TRASH, &tip).clicked();
        }
    });
    let weak = ui.visuals().weak_text_color();
    let list = |key: &str, names: &[String]| {
        (!names.is_empty()).then(|| i18n.trf(key, &[("languages", names.join(", ").into())]))
    };
    if let Some(text) = list("voice-ready", &languages.ready) {
        status(ui, glyph::CHECK_CIRCLE, &text, gob_ui::accent(ui));
    }
    if let Some(text) = list("voice-missing", &languages.missing) {
        status(ui, glyph::MINUS_CIRCLE, &text, weak);
    }
    if let Some(text) = list("voice-none", &languages.none) {
        status(ui, glyph::MINUS_CIRCLE, &text, weak);
    }
    if let Some((have, size)) = progress {
        let sizes = [
            ("have", megabytes(have).into()),
            ("size", megabytes(size).into()),
        ];
        let text = i18n.trf("voice-downloading", &sizes);
        ui.label(RichText::new(text).small().weak());
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(200));
    }
    if !languages.ready.is_empty() || app.demo {
        microphone(app, ui);
    } else {
        // Its switch is gone (the models were deleted): so is the test.
        app.voice.stop_test();
    }
    if get {
        let ctx = ui.ctx().clone();
        app.voice.get(languages.models, &ctx);
    }
    if delete {
        let note = match app.voice.delete() {
            Ok(()) => app.i18n.tr("voice-deleted"),
            Err(e) => e.to_string(),
        };
        app.set_note(note);
    }
}

/// The microphone's volume and its test, as Joystick Gobloon's.
fn microphone(app: &mut App, ui: &mut egui::Ui) {
    ui.add_space(gob_ui::SPACE_XS);
    let volume = &mut app.settings.voice_volume;
    let r = ui
        .horizontal(|ui| {
            let r = gob_ui::slider(ui, volume, 0..=kbg_audio::MAX_VOLUME, 5.0, " %");
            ui.label(app.i18n.tr("voice-volume"));
            r
        })
        .inner
        .on_hover_text(app.i18n.tr("voice-volume-tip"));
    // The level follows the drag; the setting is saved when it is let go.
    if r.changed() && !r.dragged() || r.drag_stopped() {
        app.save();
    }
    ui.add_enabled(
        !app.demo,
        gob_ui::switch(&mut app.voice.testing, app.i18n.tr("voice-test")),
    )
    .on_hover_text(app.i18n.tr("voice-test-tip"));
    let level = match app.voice.test(app.settings.voice_volume, ui.ctx()) {
        Ok(level) => level.or(app.demo.then_some(0.45)),
        Err(e) => {
            let note = app
                .i18n
                .trf("voice-no-microphone", &[("problem", e.into())]);
            app.set_note(note);
            None
        }
    };
    let Some(level) = level else { return };
    let loud = level >= 1.0;
    let text = if loud {
        app.i18n.tr("voice-too-loud")
    } else {
        format!("{:.0} %", level * 100.0)
    };
    let mut bar = egui::ProgressBar::new(level)
        .desired_width(320.0)
        .text(text);
    if loud {
        bar = bar.fill(ui.visuals().warn_fg_color);
    }
    ui.add(bar);
    ui.label(RichText::new(app.i18n.tr("voice-test-hint")).small().weak());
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

/// On/off and what is fixed while typing.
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
    if ui
        .add(gob_ui::switch(
            &mut app.settings.fix_case,
            app.i18n.tr("general-fix-case"),
        ))
        .on_hover_text(app.i18n.tr("general-fix-case-tip"))
        .changed()
    {
        app.save();
    }
    if ui
        .add(gob_ui::switch(
            &mut app.settings.capitals,
            app.i18n.tr("general-capitals"),
        ))
        .on_hover_text(app.i18n.tr("general-capitals-tip"))
        .changed()
    {
        app.save();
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

/// The language model of an online service, and what is still here of the one on this computer.
fn online_card(app: &mut App, ui: &mut egui::Ui, service: AiService, sub: &str) {
    let local = app.download.as_mut().map(|d| d.state());
    let running = matches!(local, Some(State::Running { .. }));
    let here = matches!(local, Some(State::Ready | State::Missing { have: 1.., .. }));
    let (mut change, mut pause, mut delete) = (false, false, false);
    head(ui, glyph::SPARKLE, &app.i18n.tr("model-title"), sub, |ui| {
        if running {
            let tip = app.i18n.tr("model-pause");
            pause = gob_ui::icon_button(ui, !app.demo, glyph::PAUSE, &tip).clicked();
        }
        if here {
            let tip = app.i18n.tr("model-delete-local");
            delete = gob_ui::icon_button(ui, !app.demo, glyph::TRASH, &tip).clicked();
        }
        change = big_button(
            ui,
            !app.demo,
            glyph::SLIDERS_HORIZONTAL,
            &app.i18n.tr("model-change"),
        )
        .clicked();
    });
    let name = match service.name() {
        Some(name) => name.to_string(),
        None => app.settings.ai_address.clone(),
    };
    let text = app.i18n.trf(
        "model-online",
        &[
            ("service", name.into()),
            ("model", app.settings.ai_model.clone().into()),
        ],
    );
    let weak = ui.visuals().weak_text_color();
    status(ui, crate::setup::service_glyph(service), &text, weak);
    if let Some(state) = &local {
        model_view::progress(ui, &app.i18n, state);
        if running || *state == State::Checking {
            ui.ctx()
                .request_repaint_after(crate::download::Download::EVERY);
        }
    }
    if pause && let Some(download) = &mut app.download {
        download.pause();
    }
    if delete {
        delete_model(app);
    }
    if change {
        open_setup(app);
    }
}

fn delete_model(app: &mut App) {
    let Some(download) = &mut app.download else {
        return;
    };
    let note = match download.delete() {
        Ok(()) => app.i18n.tr("model-deleted"),
        Err(e) => e.to_string(),
    };
    app.set_note(note);
}

fn open_setup(app: &mut App) {
    if let Err(e) = crate::setup::open() {
        app.set_note(e.to_string());
    }
}

/// The language model that fixes and rewords the selected text: choose, get, pause, delete.
fn model_card(app: &mut App, ui: &mut egui::Ui) {
    let sub = match app.settings.hotkeys.get(Action::EditText) {
        Some(keys) => app
            .i18n
            .trf("model-sub", &[("keys", keys.to_string().into())]),
        None => app.i18n.tr("model-sub-no-keys"),
    };
    if let Some(service) = app.settings.ai_service.filter(|s| *s != AiService::Local) {
        online_card(app, ui, service, &sub);
        return;
    }
    let Some(download) = &mut app.download else {
        return;
    };
    let state = download.state();
    let unset =
        app.settings.ai_service.is_none() && matches!(state, State::Missing { have: 0, .. });
    let runtime = kbg_platform::cpp_runtime();
    let (mut press, mut delete, mut choose) = (false, false, false);
    head(
        ui,
        glyph::SPARKLE,
        &app.i18n.tr("model-title"),
        &sub,
        |ui| {
            if unset {
                let text = app.i18n.tr("model-choose");
                choose = big_button(ui, !app.demo, glyph::SPARKLE, &text).clicked();
                return;
            }
            if let Some((g, text)) = model_view::button(&app.i18n, &state) {
                press = big_button(ui, runtime && !app.demo, g, &text)
                    .on_hover_text(app.i18n.tr("model-get-tip"))
                    .clicked();
            }
            if matches!(state, State::Ready | State::Missing { have: 1.., .. }) {
                delete =
                    gob_ui::icon_button(ui, !app.demo, glyph::TRASH, &app.i18n.tr("model-delete"))
                        .clicked();
            }
            let tip = app.i18n.tr("model-change");
            choose = gob_ui::icon_button(ui, !app.demo, glyph::SLIDERS_HORIZONTAL, &tip).clicked();
        },
    );
    if unset {
        ui.label(RichText::new(app.i18n.tr("model-unset")).small().weak());
    } else if state == State::Ready {
        status(
            ui,
            glyph::CHECK_CIRCLE,
            &app.i18n.tr("model-ready"),
            gob_ui::accent(ui),
        );
    } else if runtime {
        model_view::progress(ui, &app.i18n, &state);
    } else {
        model_view::no_runtime(ui, &app.i18n);
    }
    if matches!(state, State::Running { .. } | State::Checking) {
        ui.ctx()
            .request_repaint_after(crate::download::Download::EVERY);
    }
    if press {
        if matches!(state, State::Running { .. }) {
            download.pause();
        } else {
            download.start();
        }
    }
    if delete {
        delete_model(app);
    } else if state == State::Ready {
        model_options(app, ui);
    }
    if choose {
        open_setup(app);
    }
}

/// Where the language model runs and how long it stays loaded.
fn model_options(app: &mut App, ui: &mut egui::Ui) {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui
            .add(gob_ui::switch(
                &mut app.settings.ai_gpu,
                app.i18n.tr("model-gpu"),
            ))
            .on_hover_text(app.i18n.tr("model-gpu-tip"))
            .changed();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let name = |minutes: u32| match minutes {
                0 => app.i18n.tr("model-keep-no"),
                _ => app
                    .i18n
                    .trf("model-keep-minutes", &[("minutes", minutes.into())]),
            };
            let tip = app.i18n.tr("model-keep-tip");
            let keep = &mut app.settings.ai_keep;
            let before = *keep;
            egui::ComboBox::from_id_salt("model-keep")
                .selected_text(name(before))
                .show_ui(ui, |ui| {
                    for minutes in [0, 5, 30] {
                        ui.selectable_value(keep, minutes, name(minutes));
                    }
                })
                .response
                .on_hover_text(&tip);
            changed |= *keep != before;
            ui.label(app.i18n.tr("model-keep")).on_hover_text(tip);
        });
    });
    if changed {
        app.save();
        // One that is loaded still has the old settings.
        if let Some(dir) = app.dir.as_deref().filter(|_| !app.demo) {
            crate::host::release(dir);
        }
    }
}
