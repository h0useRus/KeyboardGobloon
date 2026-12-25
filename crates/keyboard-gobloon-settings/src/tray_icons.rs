//! The tray icon's choices on the General tab: a button per kind, each showing the icon as the
//! tray would, with one of the user's own layouts.

use eframe::egui::{self, Vec2};
use gob_i18n::I18n;
use kbg_settings::TrayIcon;

/// The pictures' size in points.
const SIZE: f32 = 24.0;
const BUTTON: f32 = 36.0;

/// The pictures, drawn again when the theme, the accent colour or the screen's scale changes.
#[derive(Default)]
pub struct Previews {
    /// Size in pixels, dark theme, accent.
    drawn_for: (i32, bool, Option<[u8; 3]>),
    icons: Vec<(TrayIcon, egui::TextureHandle)>,
}

impl Previews {
    fn draw(&mut self, ctx: &egui::Context, dark: bool, accent: Option<[u8; 3]>) {
        let size = (SIZE * ctx.pixels_per_point()).round() as i32;
        if self.drawn_for == (size, dark, accent) {
            return;
        }
        self.drawn_for = (size, dark, accent);
        self.icons = TrayIcon::ALL
            .into_iter()
            .filter_map(|icon| {
                let rgba = kbg_platform::tray_preview(icon, accent, size, !dark)?;
                let side = size as usize;
                let image = egui::ColorImage::from_rgba_premultiplied([side, side], &rgba);
                let name = format!("tray-{}", icon.id());
                let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
                Some((icon, texture))
            })
            .collect();
    }

    /// The row of buttons; true when another kind was picked.
    pub fn pick(
        &mut self,
        ui: &mut egui::Ui,
        i18n: &I18n,
        accent: Option<[u8; 3]>,
        picked: &mut TrayIcon,
    ) -> bool {
        self.draw(ui.ctx(), ui.visuals().dark_mode, accent);
        let before = *picked;
        // The row's full height from the start: a grid cell places it by that.
        let row = Vec2::new(ui.available_width(), BUTTON);
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(row, layout, |ui| {
            ui.spacing_mut().button_padding = Vec2::splat((BUTTON - SIZE) / 2.0);
            for (icon, texture) in &self.icons {
                let selected = *picked == *icon;
                let image = egui::Image::new(texture).fit_to_exact_size(Vec2::splat(SIZE));
                let button = egui::Button::image(image)
                    .selected(selected)
                    .corner_radius(gob_ui::RADIUS);
                let response = ui
                    .add_sized(Vec2::splat(BUTTON), button)
                    .on_hover_text(i18n.tr(&format!("tray-icon-{}", icon.id())));
                if selected {
                    // Painted over the button: a stroke of its own would make it larger.
                    ui.painter().rect_stroke(
                        response.rect,
                        gob_ui::RADIUS,
                        egui::Stroke::new(1.5, gob_ui::accent(ui)),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.clicked() {
                    *picked = *icon;
                }
            }
        });
        *picked != before
    }
}
