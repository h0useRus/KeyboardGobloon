//! Keyboard Gobloon's panel: one small window next to the tray icon with everything on tabs:
//! the main switches with the layouts and their language packs, the hotkeys, the excluded
//! programs, the general settings, About. A process of its own, started from the tray and gone when closed (a
//! click elsewhere, Esc, or the tray icon again): the app in the background never loads a UI
//! library. Every change is saved to settings.gob at once and the app is told to read it again.

// Release builds run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about_view;
mod apps_view;
mod download;
mod edit;
mod engine;
mod general_view;
mod home_view;
mod host;
mod hotkeys;
mod languages;
mod model;
mod model_view;
mod online;
mod paste;
mod prompt;
mod rtl;
mod screen_text;
mod setup;
mod tabs;
mod translate;
mod tray_icons;
mod update;
mod voice;
mod words_view;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Vec2};
use gob_i18n::I18n;
use gob_ui::{Palette, Palettes, Reveal, RevealFrom, icon as glyph};
use kbg_settings::{Settings, Theme};

/// The window title: the app finds the open panel by it (keyboard-gobloon main.rs).
pub const APP_NAME: &str = "Keyboard Gobloon";
pub const VERSION: &str = env!("KEYBOARD_GOBLOON_VERSION");
pub const APP_EXE: &str = "KeyboardGobloon.exe";
const LOGO_PNG: &[u8] = include_bytes!("../../../assets/icon/KeyboardGobloon-256.png");

/// The same languages as the app.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("en", include_str!("../../../lang/en.ftl")),
    ("ru", include_str!("../../../lang/ru.ftl")),
];

/// Goblin green, as the other Gobloon apps.
const PALETTES: Palettes = Palettes {
    dark: Palette {
        accent: Color32::from_rgb(0x8c, 0xc8, 0x2c),
        panel: Color32::from_rgb(0x1b, 0x1d, 0x22),
        window: Color32::from_rgb(0x23, 0x26, 0x2c),
        faint: Color32::from_rgb(0x2a, 0x2d, 0x34),
    },
    light: Palette {
        accent: Color32::from_rgb(0x6f, 0x9e, 0x1e),
        panel: Color32::from_rgb(0xf4, 0xf5, 0xf7),
        window: Color32::from_rgb(0xff, 0xff, 0xff),
        faint: Color32::from_rgb(0xe8, 0xea, 0xee),
    },
};

/// The Gobloon green, as `[r, g, b]` (the dark theme's accent).
pub const DEFAULT_ACCENT: [u8; 3] = [0x8c, 0xc8, 0x2c];

/// How much darker the light theme's accent is than the dark one's (on white it needs more
/// contrast), as the green has.
const LIGHT_SHADE: f32 = 0.8;

/// The panel's width in points.
const WIDTH: f32 = 560.0;
/// Its height in points, the same on every view (the tallest, About with an update line, fits): switching views
/// never resizes it. Content taller than that (many layouts, a longer translation) makes it
/// grow, never shrink back while open, and never past the screen.
const HEIGHT: f32 = 650.0;
/// How often the app's on/off state and use are read while the panel is open.
const POLL: Duration = Duration::from_secs(1);
/// How long a note (a pack downloaded, an error) stays in the footer.
const NOTE_FOR: Duration = Duration::from_secs(6);
/// The entrance starts by then even if the window did not fit its content yet.
const REVEAL_WAIT: f64 = 1.0;

/// The palettes with the accent the user picked, as the other Gobloon apps do.
pub fn palettes(accent: Option<[u8; 3]>) -> Palettes {
    let mut p = PALETTES;
    if let Some([r, g, b]) = accent {
        p.dark.accent = Color32::from_rgb(r, g, b);
        let darker = |c: u8| (f32::from(c) * LIGHT_SHADE).round() as u8;
        p.light.accent = Color32::from_rgb(darker(r), darker(g), darker(b));
        // It is a text colour too: Windows' darkest accents would vanish on the dark cards, the
        // lightest on the white ones.
        p.dark.accent = readable(p.dark.accent, p.dark.window, Color32::WHITE);
        p.light.accent = readable(p.light.accent, p.light.window, Color32::BLACK);
    }
    p
}

/// `color`, moved towards `to` until it stands out enough on `background`.
fn readable(color: Color32, background: Color32, to: Color32) -> Color32 {
    const STEPS: u8 = 20;
    (0..=STEPS)
        .map(|i| color.lerp_to_gamma(to, f32::from(i) / f32::from(STEPS)))
        .find(|c| contrast(*c, background) >= 3.0)
        .unwrap_or(to)
}

/// The contrast of two colours, 1..21.
fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c| egui::Rgba::from(c).intensity() + 0.05;
    let (a, b): (f32, f32) = (light(a), light(b));
    a.max(b) / a.min(b)
}

fn theme_preference(theme: Theme) -> egui::ThemePreference {
    match theme {
        Theme::System => egui::ThemePreference::System,
        Theme::Light => egui::ThemePreference::Light,
        Theme::Dark => egui::ThemePreference::Dark,
    }
}

/// Colours and theme from the settings.
pub fn apply_style(ctx: &egui::Context, settings: &Settings) {
    gob_ui::apply(
        ctx,
        &palettes(settings.accent),
        theme_preference(settings.theme),
    );
}

pub fn set_language(i18n: &mut I18n, code: &str) {
    let code = Some(code.to_string())
        .filter(|c| !c.is_empty())
        .or_else(kbg_platform::user_language)
        .unwrap_or_else(|| gob_i18n::DEFAULT_LANG.into());
    i18n.set_language(&code);
}

/// The translations, in the language of the settings.
fn load_i18n(settings: &Settings) -> I18n {
    let lang_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("lang")));
    let mut i18n = I18n::new(LANGUAGES, lang_dir.as_deref());
    set_language(&mut i18n, &settings.language);
    i18n
}

/// The icons, and Windows' fonts for the symbols egui's own lack.
fn set_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    gob_ui::add_icon_font(&mut fonts);
    // After egui's own: arrows, ✓, ₽ and other characters those lack.
    for (i, font) in kbg_platform::symbol_fonts().into_iter().enumerate() {
        let name = format!("windows-{i}");
        let data = egui::FontData::from_owned(font);
        fonts.font_data.insert(name.clone(), data.into());
        if let Some(names) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            names.push(name);
        }
    }
    ctx.set_fonts(fonts);
}

fn admin_on() -> bool {
    kbg_settings::home_dir()
        .is_some_and(|home| kbg_platform::admin_copy(home) == kbg_platform::AdminCopy::Current)
}

/// KeyboardGobloon.exe, next to this exe.
pub fn app_exe() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(APP_EXE)))
}

/// Where the panel sits (logical pixels): it grows from the edge next to the taskbar.
#[derive(Clone, Copy)]
struct Place {
    x: f32,
    /// The work area's top and bottom, less a margin.
    top: f32,
    bottom: f32,
    /// The taskbar is at the top: the panel hangs from `top`.
    from_top: bool,
    /// False: a normal window (the demo), only its size changes.
    positioned: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Hotkeys,
    Words,
    Apps,
    General,
    About,
}

/// The running app as last read.
#[derive(Clone, Copy, Default)]
pub struct AppState {
    /// `None`: the app does not run.
    pub enabled: Option<bool>,
    /// Private bytes.
    pub memory: u64,
    /// CPU over the last interval, in tenths of a percent of the whole machine.
    pub cpu_tenths: u32,
}

/// The last reading of the app's CPU time, for the next interval.
struct Sample {
    at: Instant,
    cpu_time: u64,
}

pub struct App {
    pub i18n: I18n,
    pub settings: Settings,
    pub dir: Option<PathBuf>,
    pub view: View,
    pub logo: egui::TextureHandle,
    pub tray_icons: tray_icons::Previews,
    pub autostart: bool,
    /// The app runs with administrator rights: its protected copy is there and current.
    pub admin: bool,
    /// The user can switch that on.
    pub admin_possible: bool,
    pub recorder: hotkeys::Recorder,
    pub languages: languages::Languages,
    /// `None`: no data folder.
    pub download: Option<download::Download>,
    pub updater: update::Updater,
    pub voice: voice::Voice,
    pub app: AppState,
    /// Made-up state, no app and nothing saved (KEYBOARD_GOBLOON_DEMO=1, for screenshots).
    pub demo: bool,
    /// What is being typed on the Words tab.
    pub drafts: words_view::Drafts,
    /// The accent changed while the picker is being dragged: saved once the mouse is let go.
    pub accent_unsaved: bool,
    /// This frame's scroll area: its visible height and its content's height.
    pub fit: Option<(f32, f32)>,
    note: Option<(String, Instant)>,
    sample: Option<Sample>,
    polled: Option<Instant>,
    /// The panel had the focus once: losing it now closes the panel.
    focused_once: bool,
    place: Place,
    /// The inner height last asked for.
    height: f32,
    /// The panel stays see-through until its content is laid out and fitted, then slides in
    /// from the taskbar: starting up and the first resize are not seen.
    reveal: Reveal,
    /// The box asking for a star on GitHub.
    star: gob_ui::StarPrompt,
    /// The window, hidden from view (cloaked) until the entrance starts.
    window: Option<isize>,
}

/// The first tab: Home. Debug builds open the
/// view named in `KEYBOARD_GOBLOON_VIEW` (home | hotkeys | general | apps | about), to check
/// a view by screenshot without clicking.
fn start_view() -> View {
    let wanted = cfg!(debug_assertions)
        .then(|| std::env::var("KEYBOARD_GOBLOON_VIEW").ok())
        .flatten();
    match wanted.as_deref() {
        Some("hotkeys") => View::Hotkeys,
        Some("general") => View::General,
        Some("words") => View::Words,
        Some("apps") => View::Apps,
        Some("about") => View::About,
        _ => View::Home,
    }
}

/// Asks for a star on GitHub. The demo never does, except for a screenshot: debug builds show the
/// box at once with `KEYBOARD_GOBLOON_VIEW=star`.
fn star_prompt(demo: bool, dir: Option<PathBuf>) -> gob_ui::StarPrompt {
    if !demo {
        return gob_ui::StarPrompt::new(dir);
    }
    if cfg!(debug_assertions) && std::env::var("KEYBOARD_GOBLOON_VIEW").is_ok_and(|v| v == "star") {
        return gob_ui::StarPrompt::preview();
    }
    gob_ui::StarPrompt::new(None)
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, demo: bool, place: Place) -> Self {
        let dir = kbg_settings::data_dir(kbg_platform::default_data_dir).map(Path::to_path_buf);
        let settings = dir.as_deref().map(Settings::load).unwrap_or_default();
        let i18n = load_i18n(&settings);
        set_fonts(&cc.egui_ctx);
        apply_style(&cc.egui_ctx, &settings);
        let logo = eframe::icon_data::from_png_bytes(LOGO_PNG).expect("embedded logo is a PNG");
        let logo = cc.egui_ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [logo.width as usize, logo.height as usize],
                &logo.rgba,
            ),
            egui::TextureOptions::LINEAR,
        );
        let window = window_id(cc);
        if let Some(w) = window {
            kbg_platform::cloak(w, true);
        }
        let languages = languages::Languages::new(dir.clone());
        let download = dir.clone().map(download::Download::new);
        let star = star_prompt(demo, dir.clone());
        let voice = voice::Voice::new(dir.clone());
        let mut app = Self {
            star,
            voice,
            i18n,
            settings,
            dir,
            view: start_view(),
            logo,
            tray_icons: tray_icons::Previews::default(),
            autostart: kbg_platform::autostart(),
            admin: admin_on(),
            admin_possible: demo || kbg_platform::admin_possible(),
            recorder: hotkeys::Recorder::default(),
            languages,
            download,
            updater: update::Updater::new(cc.egui_ctx.clone()),
            app: AppState::default(),
            demo,
            accent_unsaved: false,
            fit: None,
            note: None,
            drafts: words_view::Drafts::default(),
            sample: None,
            polled: None,
            focused_once: false,
            place,
            height: HEIGHT.min(place.bottom - place.top),
            reveal: Reveal::new(
                if place.from_top {
                    RevealFrom::Above
                } else {
                    RevealFrom::Below
                },
                kbg_platform::animations(),
            ),
            window,
        };
        app.poll_app();
        app
    }

    /// Writes settings.gob and tells the running app.
    pub fn save(&mut self) {
        if self.demo {
            return;
        }
        let Some(dir) = &self.dir else { return };
        self.settings.take_model(dir);
        if let Err(e) = self.settings.save(dir) {
            self.set_note(e.to_string());
            return;
        }
        kbg_platform::notify_app();
    }

    /// Windows asks for administrator rights; with them the app's exe makes or removes its protected
    /// copy and starts again.
    pub fn set_admin(&mut self, on: bool) {
        if self.demo {
            self.admin = on;
            return;
        }
        let step = if on {
            kbg_platform::AdminStep::On
        } else {
            kbg_platform::AdminStep::Off
        };
        let done = app_exe().is_some_and(|exe| kbg_platform::request_admin(&exe, step, true));
        self.admin = admin_on();
        if !done {
            self.set_note(self.i18n.tr("status-admin-failed"));
        }
    }

    /// A short note in the footer (a pack downloaded, something that failed).
    pub fn set_note(&mut self, text: String) {
        self.note = Some((text, Instant::now()));
    }

    /// Turns the running app on or off.
    pub fn set_enabled(&mut self, on: bool) {
        if self.demo {
            self.app.enabled = Some(on);
        } else {
            self.app.enabled = kbg_platform::set_app_enabled(on);
        }
    }

    /// Reads the app's on/off state and what it uses.
    fn poll_app(&mut self) {
        let now = Instant::now();
        self.polled = Some(now);
        if self.demo {
            self.app = AppState {
                enabled: Some(self.app.enabled.unwrap_or(true)),
                memory: 2_200_000,
                cpu_tenths: 0,
            };
            return;
        }
        // The wizard may be open next to a panel that waits for a download.
        if let Some(dir) = &self.dir {
            self.settings.take_model(dir);
        }
        self.app.enabled = kbg_platform::app_enabled();
        let Some(usage) = kbg_platform::app_usage() else {
            self.sample = None;
            return;
        };
        self.app.memory = usage.memory;
        if let Some(last) = &self.sample {
            let wall = now.duration_since(last.at).as_nanos() as u64 / 100;
            let cpus = std::thread::available_parallelism().map_or(1, |n| n.get()) as u64;
            let used = usage.cpu_time.saturating_sub(last.cpu_time);
            self.app.cpu_tenths = (used * 1000 / (wall * cpus).max(1)) as u32;
        }
        self.sample = Some(Sample {
            at: now,
            cpu_time: usage.cpu_time,
        });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.set_min_height(gob_ui::TOOLBAR_BUTTON);
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(24.0)));
            ui.label(RichText::new(APP_NAME).size(15.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Support development (PayPal), as on the About page.
                let tip = format!(
                    "{} · {}",
                    self.i18n.tr("about-support"),
                    self.i18n.tr("about-support-tip")
                );
                if gob_ui::icon_button(ui, true, glyph::HEART, &tip).clicked() {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(about_view::DONATE_URL));
                }
                // The Home tab says it on a card.
                if self.app.enabled.is_none() && self.view != View::Home {
                    gob_ui::warn_mark(ui, glyph::WARNING, &self.i18n.tr("panel-no-app"));
                }
            });
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        if self
            .note
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > NOTE_FOR)
        {
            self.note = None;
        }
        ui.horizontal(|ui| {
            if let Some((text, _)) = &self.note {
                ui.add(egui::Label::new(RichText::new(text).small()).truncate())
                    .on_hover_text(text);
            } else if self.app.enabled.is_some() {
                let a = self.app;
                let text = self.i18n.trf(
                    "panel-usage",
                    &[
                        (
                            "mem",
                            format!("{:.1}", a.memory as f64 / 1_048_576.0).into(),
                        ),
                        (
                            "cpu",
                            format!("{}.{}", a.cpu_tenths / 10, a.cpu_tenths % 10).into(),
                        ),
                    ],
                );
                let own = kbg_platform::own_usage().memory;
                let tip = self.i18n.trf(
                    "panel-usage-tip",
                    &[("panel", format!("{:.0}", own as f64 / 1_048_576.0).into())],
                );
                ui.label(RichText::new(text).small().weak())
                    .on_hover_text(tip);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("v{VERSION}")).small().weak());
            });
        });
    }

    /// Tall enough for everything, so nothing scrolls, up to the height of the screen; then the
    /// view scrolls inside. Grows away from the taskbar. True when the window already has the
    /// size this frame was laid out for.
    fn fit_content(&mut self, ctx: &egui::Context) -> bool {
        let Some((visible, content)) = self.fit.take() else {
            return false;
        };
        let max = (self.place.bottom - self.place.top).floor();
        // From the window's real height: a resize asked for may not have landed yet.
        let now = ctx.viewport_rect().height();
        let wanted = (now - visible + content)
            .ceil()
            .max(HEIGHT)
            .max(self.height)
            .min(max);
        if (wanted - self.height).abs() < 1.0 {
            return (now - self.height).abs() < 1.0;
        }
        self.height = wanted;
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(WIDTH, wanted)));
        if self.place.positioned {
            let y = if self.place.from_top {
                self.place.top
            } else {
                self.place.bottom - wanted
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                self.place.x,
                y,
            )));
        }
        false
    }

    /// Starts the entrance once the window fits its content (or after a moment anyway).
    fn reveal_when_ready(&mut self, ctx: &egui::Context, fitted: bool) {
        if self.reveal.started() {
            return;
        }
        let time = ctx.input(|i| i.time);
        if fitted || time > REVEAL_WAIT {
            self.reveal.start(ctx);
            if let Some(w) = self.window {
                kbg_platform::cloak(w, false);
            }
        } else {
            // A resize repaints by itself; this only catches the timeout and a resize that
            // landed without one.
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// Once the entrance is over: asks for a star on GitHub, a week after the first use.
    fn ask_for_star(&mut self, ctx: &egui::Context) {
        let texts = gob_ui::StarTexts {
            title: &self.i18n.tr("star-title"),
            text: &self.i18n.tr("star-text"),
            star: &self.i18n.tr("star-open"),
            later: &self.i18n.tr("star-later"),
        };
        // Above the footer.
        self.star.show(ctx, 28.0, about_view::REPO_URL, &texts);
    }

    /// Closes the panel. On losing the focus, the tray is told first: the click on its icon
    /// that took the focus must find the panel closing, or the tray opens it again.
    fn close(&mut self, ctx: &egui::Context, focus_lost: bool) {
        if focus_lost && !self.demo {
            kbg_platform::notify_panel_closed();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        if self.polled.is_none_or(|at| at.elapsed() >= POLL) {
            self.poll_app();
        }
        ctx.request_repaint_after(POLL);
        if let (_, Some(prepared)) = self.updater.poll() {
            match update::apply(&prepared) {
                // The installer or the new app takes over.
                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.updater.failed(e),
            }
        }
        if let Some(note) = self.languages.poll(&self.i18n, &ctx) {
            self.set_note(note);
        }
        if let Some(note) = self.voice.poll(&self.i18n) {
            self.set_note(note);
        }
        // A click elsewhere closes the panel, as the system's flyouts do.
        match ctx.input(|i| i.viewport().focused) {
            Some(true) => self.focused_once = true,
            // Not while an update, a language pack or a speech model downloads: closing would drop it.
            Some(false)
                if self.focused_once
                    && self.place.positioned
                    && !self.languages.downloading()
                    && !self.voice.downloading()
                    && !matches!(
                        self.updater.state(),
                        update::UpdateState::Downloading { .. }
                    ) =>
            {
                self.focused_once = false;
                self.close(&ctx, true);
            }
            _ => {}
        }
        if !self.recorder.recording()
            // Esc closes an open menu first.
            && !egui::Popup::is_any_open(&ctx)
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.close(&ctx, false);
        }

        let frame = egui::Frame::central_panel(root.style())
            .inner_margin(egui::Margin::same(gob_ui::SPACE_M as i8));
        let entrance = self.reveal.frame(&ctx);
        entrance.show(root, |root| {
            egui::CentralPanel::default().frame(frame).show(root, |ui| {
                self.header(ui);
                ui.add_space(gob_ui::SPACE_XS);
                egui::Panel::bottom("footer")
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        ui.separator();
                        self.footer(ui);
                    });
                tabs::show(self, ui);
            });
        });
        let fitted = self.fit_content(&ctx);
        self.reveal_when_ready(&ctx, fitted);
        if entrance.progress() >= 1.0 {
            self.ask_for_star(&ctx);
        }
    }

    /// See-through until the content paints itself (see `reveal`).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Reveal::CLEAR
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // The app's hotkeys come back even when the panel closes mid-recording.
        self.recorder.stop();
    }
}

/// The native window's id, for kbg-platform.
fn window_id(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// `--at x,y`: where the tray icon was clicked (physical pixels).
fn anchor() -> Option<(i32, i32)> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == "--at")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.split_once(','))
        .and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)))
}

fn main() -> eframe::Result {
    // Started by the app for a paste hotkey: convert the clipboard and paste, without a window.
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == paste::FLAG) {
        if let Some(how) = args.get(i + 1) {
            paste::run(how);
        }
        return Ok(());
    }
    // Started by the app for its hotkey: copy the text in a box drawn on the screen.
    if args.iter().any(|a| a == screen_text::FLAG) {
        screen_text::run();
        return Ok(());
    }
    // Started by the app for the text hotkey: the popup with the selected text edited.
    if args.iter().any(|a| a == edit::FLAG) {
        return edit::run();
    }
    // Started by the panel: choose the language model.
    if args.iter().any(|a| a == setup::FLAG) {
        return setup::run();
    }
    // Started by the popup or the panel: download the language model, without a window.
    if args.iter().any(|a| a == download::FLAG) {
        download::run();
        return Ok(());
    }
    // Started by the popup: keep the language model loaded for a while, without a window.
    if let Some(i) = args.iter().position(|a| a == host::FLAG) {
        host::run(&args[i + 1..]);
        return Ok(());
    }
    // Started by the app on start: look for a new version and install it, without a window.
    if std::env::args().any(|a| a == update::HEADLESS) {
        update::headless();
        return Ok(());
    }
    update::cleanup();
    let demo = std::env::var("KEYBOARD_GOBLOON_DEMO").is_ok_and(|v| v == "1");
    // One panel: a second start brings the first to the front.
    if !demo && kbg_platform::focus_window(APP_NAME) {
        return Ok(());
    }
    if !demo {
        kbg_platform::mark_panel();
    }
    // Next to the tray icon (or the pointer: "Settings…" in the menu), inside the work area of
    // its screen. The demo opens as a normal window unless placed like the real panel.
    let at = anchor();
    let (ax, ay) = at.unwrap_or_else(kbg_platform::cursor);
    let (work, scale) = kbg_platform::work_area_at(ax, ay);
    let w = (WIDTH * scale) as i32;
    let margin = (12.0 * scale) as i32;
    let left = work.x + margin;
    let x = (ax - w / 2).clamp(left, (work.x + work.w - w - margin).max(left));
    let place = Place {
        x: x as f32 / scale,
        top: (work.y + margin) as f32 / scale,
        bottom: (work.y + work.h - margin) as f32 / scale,
        // The taskbar at the top puts the panel below it.
        from_top: ay < work.y + work.h / 2,
        positioned: !demo || at.is_some(),
    };
    let height = HEIGHT.min(place.bottom - place.top);
    let y = if place.from_top {
        place.top
    } else {
        place.bottom - height
    };

    let icon = eframe::icon_data::from_png_bytes(LOGO_PNG).expect("embedded logo is a PNG");
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size([WIDTH, height])
        .with_resizable(false)
        // The entrance: see-through until the content is ready (App::reveal).
        .with_transparent(true)
        .with_icon(icon);
    if place.positioned {
        viewport = viewport
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_position([place.x, y]);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, demo, place)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_key() {
        assert_eq!(gob_i18n::check_complete(LANGUAGES), Ok(()));
    }

    #[test]
    fn default_accent_is_the_green() {
        let [r, g, b] = DEFAULT_ACCENT;
        assert_eq!(PALETTES.dark.accent, Color32::from_rgb(r, g, b));
        assert_eq!(palettes(None), PALETTES);
    }

    #[test]
    fn any_accent_is_readable_in_both_themes() {
        // Dark grey, dark blue, black, yellow, white.
        for accent in [
            [0x4c, 0x4a, 0x48],
            [0, 0x63, 0xb1],
            [0; 3],
            [255, 220, 0],
            [255; 3],
        ] {
            let p = palettes(Some(accent));
            for t in [p.dark, p.light] {
                assert!(contrast(t.accent, t.window) >= 3.0, "{accent:?}: {t:?}");
            }
        }
        // One that is readable already stays as picked.
        let blue = palettes(Some([0x2f, 0x8c, 0xcc])).dark.accent;
        assert_eq!(blue, Color32::from_rgb(0x2f, 0x8c, 0xcc));
    }

    #[test]
    fn picked_accent_is_darker_in_the_light_theme() {
        let p = palettes(Some([200, 100, 50]));
        assert_eq!(p.dark.accent, Color32::from_rgb(200, 100, 50));
        assert_eq!(p.light.accent, Color32::from_rgb(160, 80, 40));
        assert_eq!(p.dark.panel, PALETTES.dark.panel);
    }
}
