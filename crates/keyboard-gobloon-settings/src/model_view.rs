//! The language model's download, as the popup and the Home tab show it.

use eframe::egui::{self, RichText};
use gob_i18n::I18n;
use gob_ui::icon as glyph;

use crate::download::{self, Problem, State, TOTAL};

/// Microsoft's own download of the runtime the engine needs.
const RUNTIME_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";

/// The button that fits the state: get, go on or pause. `None` while the files are checked, and
/// when all is here.
pub fn button(i18n: &I18n, state: &State) -> Option<(&'static str, String)> {
    match state {
        State::Missing { have: 0, .. } => Some((
            glyph::DOWNLOAD_SIMPLE,
            i18n.trf("model-get", &[("size", download::gigabytes(TOTAL).into())]),
        )),
        State::Missing { .. } => Some((glyph::PLAY, i18n.tr("model-continue"))),
        State::Running { .. } => Some((glyph::PAUSE, i18n.tr("model-pause"))),
        State::Checking | State::Ready => None,
    }
}

/// How far the download is, and what stopped it.
pub fn progress(ui: &mut egui::Ui, i18n: &I18n, state: &State) {
    let bar = |ui: &mut egui::Ui, have: u64, key: &str| {
        ui.add(
            egui::ProgressBar::new((have as f64 / TOTAL as f64) as f32)
                .desired_height(6.0)
                .fill(gob_ui::accent(ui))
                .corner_radius(3),
        );
        let sizes = [
            ("have", download::gigabytes(have).into()),
            ("size", download::gigabytes(TOTAL).into()),
        ];
        ui.label(RichText::new(i18n.trf(key, &sizes)).small().weak());
    };
    match state {
        State::Missing { have, problem } => {
            if *have > 0 {
                bar(ui, *have, "model-paused");
            }
            let text = match problem {
                None => return,
                Some(Problem::NoSpace) => i18n.trf(
                    "model-no-space",
                    &[("size", download::gigabytes(TOTAL - have).into())],
                ),
                Some(Problem::Other(e)) => i18n.trf("model-failed", &[("error", e.clone().into())]),
            };
            let color = ui.visuals().warn_fg_color;
            ui.label(
                RichText::new(format!("{} {text}", glyph::WARNING))
                    .small()
                    .color(color),
            );
        }
        State::Running { have } => bar(ui, *have, "model-running"),
        State::Checking => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(i18n.tr("model-checking")).small().weak());
            });
        }
        State::Ready => {}
    }
}

/// Windows lacks the runtime the engine needs: where to get it.
pub fn no_runtime(ui: &mut egui::Ui, i18n: &I18n) {
    ui.label(RichText::new(i18n.tr("model-no-runtime")).weak());
    ui.hyperlink_to(
        format!(
            "{}  {}",
            glyph::DOWNLOAD_SIMPLE,
            i18n.tr("model-runtime-get")
        ),
        RUNTIME_URL,
    );
}
