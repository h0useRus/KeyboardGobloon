//! `KeyboardGobloonSettings.exe --setup`: the user chooses the language model for selected text, on
//! this computer (one download) or an online service with their own key. A normal window, unlike the
//! panel and the popup: it stays open while the user gets a key in the browser.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui::{self, RichText, Vec2};
use gob_i18n::I18n;
use gob_ui::icon as glyph;
use kbg_settings::{Action, AiService, Settings};

use crate::download::{self, Download};
use crate::model_view;
use crate::online::{self, Problem, Service};

/// The command line flag.
pub const FLAG: &str = "--setup";
/// Not the panel's title, by which the app finds the panel.
pub const TITLE: &str = "Keyboard Gobloon: language model";
const SIZE: Vec2 = Vec2::new(560.0, 440.0);
const FIELD: f32 = 330.0;
const LABEL: f32 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Where,
    Local,
    Online,
    Done,
}

/// What a request in the background gave.
enum News {
    Checked(Result<(), Problem>),
    Models(Result<Vec<String>, Problem>),
}

struct Setup {
    i18n: I18n,
    settings: Settings,
    dir: PathBuf,
    download: Download,
    page: Page,
    kind: AiService,
    address: String,
    model: String,
    key: String,
    /// There is a key from before for this service.
    stored: bool,
    models: Vec<String>,
    job: Option<Receiver<News>>,
    problem: Option<String>,
}

impl Setup {
    /// Turns to another service, with what is known of it.
    fn pick(&mut self, kind: AiService) {
        self.kind = kind;
        self.key.clear();
        self.models.clear();
        self.problem = None;
        // An answer that is still to come was about the other one.
        self.job = None;
        self.model = if self.settings.ai_service == Some(kind) {
            self.settings.ai_model.clone()
        } else {
            online::suggested(kind).into()
        };
        self.look_for_key();
    }

    fn look_for_key(&mut self) {
        let name = online::secret_name(self.kind, &self.address);
        self.stored = !name.is_empty() && kbg_platform::load_secret(&name).is_some();
    }

    /// The service as it is filled in.
    fn service(&self) -> Service {
        let key = if self.key.trim().is_empty() {
            let name = online::secret_name(self.kind, &self.address);
            kbg_platform::load_secret(&name).unwrap_or_default()
        } else {
            self.key.clone()
        };
        Service::new(self.kind, &self.address, &self.model, &key)
    }

    fn ask(&mut self, ctx: &egui::Context, work: impl FnOnce(Service) -> News + Send + 'static) {
        let (send, receive) = channel();
        let (service, ctx) = (self.service(), ctx.clone());
        self.problem = None;
        self.job = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(work(service));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        let news = match job.try_recv() {
            Ok(news) => news,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                return;
            }
        };
        self.job = None;
        match news {
            News::Checked(Ok(())) => self.keep_online(),
            News::Models(Ok(models)) => {
                if models.is_empty() {
                    self.problem = Some(self.i18n.tr("setup-no-models"));
                }
                self.models = models;
            }
            News::Checked(Err(p)) | News::Models(Err(p)) => {
                self.problem = Some(p.text(&self.i18n));
            }
        }
    }

    /// Changes settings.gob as it is now: the panel may have written it since.
    fn save(&mut self, change: impl FnOnce(&mut Settings)) -> bool {
        let mut settings = Settings::load(&self.dir);
        change(&mut settings);
        match settings.save(&self.dir) {
            Ok(()) => {
                self.settings = settings;
                true
            }
            Err(e) => {
                self.problem = Some(e.to_string());
                false
            }
        }
    }

    /// The service works: it is the one from now on.
    fn keep_online(&mut self) {
        if !self.key.trim().is_empty() {
            let name = online::secret_name(self.kind, &self.address);
            if let Err(e) = kbg_platform::save_secret(&name, self.key.trim()) {
                self.problem = Some(e);
                return;
            }
            self.key.clear();
        }
        let (kind, model) = (self.kind, self.model.trim().to_string());
        let address = online::tidy_address(&self.address);
        if self.save(|s| {
            s.ai_service = Some(kind);
            s.ai_model = model;
            s.ai_address = address;
        }) {
            // A local model kept in memory is not needed any more.
            crate::host::release(&self.dir);
            self.page = Page::Done;
        }
    }

    fn keep_local(&mut self) -> bool {
        self.settings.ai_service == Some(AiService::Local)
            || self.save(|s| s.ai_service = Some(AiService::Local))
    }

    fn remove_key(&mut self) {
        kbg_platform::delete_secret(&online::secret_name(self.kind, &self.address));
        self.look_for_key();
        // Another custom address has a key of its own: the one in use stays.
        let used = self.settings.ai_service == Some(self.kind)
            && (self.kind != AiService::Custom
                || online::tidy_address(&self.address) == self.settings.ai_address);
        if used {
            self.save(|s| s.ai_service = None);
        }
    }

    fn show_problem(&self, ui: &mut egui::Ui) {
        if let Some(problem) = &self.problem {
            let color = ui.visuals().warn_fg_color;
            let text = format!("{} {problem}", glyph::WARNING);
            ui.label(RichText::new(text).color(color));
        }
    }

    fn title(&self, ui: &mut egui::Ui, g: &str, key: &str) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(g)
                    .size(gob_ui::LARGE_ICON_SIZE)
                    .color(gob_ui::accent(ui)),
            );
            ui.label(RichText::new(self.i18n.tr(key)).size(16.0).strong());
        });
        ui.add_space(gob_ui::SPACE_M);
    }

    fn where_page(&mut self, ui: &mut egui::Ui) {
        self.title(ui, glyph::SPARKLE, "setup-where");
        let size = download::gigabytes(download::TOTAL);
        let local = self.i18n.trf("setup-local-text", &[("size", size.into())]);
        if choice(ui, glyph::DESKTOP, &self.i18n.tr("setup-local"), &local) {
            self.page = Page::Local;
        }
        ui.add_space(gob_ui::SPACE_S);
        let online = self.i18n.tr("setup-online-text");
        if choice(ui, glyph::CLOUD, &self.i18n.tr("setup-online"), &online) {
            self.page = Page::Online;
        }
    }

    fn local_page(&mut self, ui: &mut egui::Ui) {
        self.title(ui, glyph::DESKTOP, "setup-local");
        if !kbg_platform::cpp_runtime() {
            model_view::no_runtime(ui, &self.i18n);
            return;
        }
        let state = self.download.state();
        if state == download::State::Ready {
            // Once: Back clears the problem, and the choice tries again.
            if self.problem.is_none() && self.keep_local() {
                self.page = Page::Done;
            }
            self.show_problem(ui);
            return;
        }
        ui.ctx().request_repaint_after(Download::EVERY);
        let size = download::gigabytes(download::TOTAL);
        ui.label(self.i18n.trf("edit-offer", &[("size", size.into())]));
        ui.label(RichText::new(self.i18n.tr("model-get-tip")).small().weak());
        ui.add_space(gob_ui::SPACE_M);
        model_view::progress(ui, &self.i18n, &state);
        let running = matches!(state, download::State::Running { .. });
        if running || state == download::State::Checking {
            let text = RichText::new(self.i18n.tr("edit-offer-closing"));
            ui.label(text.small().weak());
        }
        ui.add_space(gob_ui::SPACE_S);
        if let Some((g, text)) = model_view::button(&self.i18n, &state)
            && button(ui, true, g, &text)
        {
            self.problem = None;
            if running {
                self.download.pause();
            } else if self.keep_local() {
                self.download.start();
            }
        }
        self.show_problem(ui);
    }

    fn online_page(&mut self, ui: &mut egui::Ui) {
        self.title(ui, glyph::CLOUD, "setup-online");
        let busy = self.job.is_some();
        ui.horizontal(|ui| {
            // As the panel's tabs: the accent is only the background of the open one.
            ui.visuals_mut().selection.stroke.color = ui.visuals().strong_text_color();
            for kind in AiService::ONLINE {
                let name = self.name(kind);
                if gob_ui::tab(ui, self.kind == kind, service_glyph(kind), &name).clicked()
                    && self.kind != kind
                {
                    self.pick(kind);
                }
            }
        });
        ui.add_space(gob_ui::SPACE_S);
        let note = match self.kind {
            AiService::OpenAi => "setup-note-openai",
            AiService::Claude => "setup-note-claude",
            AiService::Gemini => "setup-note-gemini",
            AiService::Local | AiService::Custom => "setup-note-custom",
        };
        ui.label(RichText::new(self.i18n.tr(note)).weak());
        ui.add_space(gob_ui::SPACE_S);

        let label = |ui: &mut egui::Ui, key: &str| {
            let size = Vec2::new(LABEL, gob_ui::TAB_HEIGHT);
            let left = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(size, left, |ui| {
                ui.set_min_width(LABEL);
                ui.label(self.i18n.tr(key));
            });
        };
        let (mut address_changed, mut list, mut remove) = (false, false, false);
        ui.add_enabled_ui(!busy, |ui| {
            if self.kind == AiService::Custom {
                ui.horizontal(|ui| {
                    label(ui, "setup-address");
                    address_changed = ui
                        .add(
                            gob_ui::text_field(&mut self.address)
                                .hint_text("http://localhost:11434/v1")
                                .desired_width(FIELD),
                        )
                        .changed();
                });
            }
            ui.horizontal(|ui| {
                label(ui, "setup-key");
                let hint = match (self.stored, self.kind) {
                    (true, _) => self.i18n.tr("setup-key-stored"),
                    (false, AiService::Custom) => self.i18n.tr("setup-key-optional"),
                    _ => String::new(),
                };
                ui.add(
                    gob_ui::text_field(&mut self.key)
                        .password(true)
                        .hint_text(hint)
                        .desired_width(FIELD),
                );
                if self.stored {
                    let tip = self.i18n.tr("setup-key-remove");
                    remove = gob_ui::icon_button(ui, true, glyph::TRASH, &tip).clicked();
                }
            });
            if let Some(page) = online::key_page(self.kind) {
                ui.horizontal(|ui| {
                    ui.add_space(LABEL + ui.spacing().item_spacing.x);
                    let text = self.i18n.tr("setup-key-get");
                    ui.hyperlink_to(format!("{}  {text}", glyph::KEY), page);
                });
            }
            ui.horizontal(|ui| {
                label(ui, "setup-model");
                ui.add(gob_ui::text_field(&mut self.model).desired_width(FIELD));
                if self.models.is_empty() {
                    let tip = self.i18n.tr("setup-models");
                    list = gob_ui::icon_button(ui, true, glyph::LIST, &tip).clicked();
                } else {
                    egui::ComboBox::from_id_salt("setup-models")
                        .selected_text("")
                        .width(gob_ui::TOOLBAR_BUTTON)
                        .show_ui(ui, |ui| {
                            for model in &self.models {
                                ui.selectable_value(&mut self.model, model.clone(), model);
                            }
                        });
                }
            });
        });
        if address_changed {
            // A key belongs to its address.
            self.models.clear();
            self.look_for_key();
        }
        if remove {
            self.remove_key();
        }
        if list {
            self.ask(ui.ctx(), |s| News::Models(s.models()));
        }
        ui.add_space(gob_ui::SPACE_S);
        ui.horizontal(|ui| {
            let ready = !busy
                && !self.model.trim().is_empty()
                && match self.kind {
                    AiService::Custom => !self.address.trim().is_empty(),
                    _ => self.stored || !self.key.trim().is_empty(),
                };
            if button(ui, ready, glyph::CHECK, &self.i18n.tr("setup-check")) {
                self.ask(ui.ctx(), |s| News::Checked(s.check()));
            }
            if busy {
                ui.spinner();
            }
        });
        self.show_problem(ui);
    }

    fn name(&self, kind: AiService) -> String {
        match kind.name() {
            Some(name) => name.into(),
            None => self.i18n.tr("setup-custom"),
        }
    }

    fn done_page(&mut self, ui: &mut egui::Ui) {
        self.title(ui, glyph::CHECK_CIRCLE, "setup-done");
        let text = match self.settings.ai_service.filter(|s| *s != AiService::Local) {
            Some(kind) => {
                let name = match kind.name() {
                    Some(name) => name.to_string(),
                    None => self.settings.ai_address.clone(),
                };
                self.i18n
                    .trf("setup-done-online", &[("service", name.into())])
            }
            None => self.i18n.tr("setup-done-local"),
        };
        ui.label(text);
        ui.add_space(gob_ui::SPACE_S);
        ui.label(match self.settings.hotkeys.get(Action::EditText) {
            Some(keys) => {
                let keys = [("keys", keys.to_string().into())];
                self.i18n.trf("setup-done-keys", &keys)
            }
            None => self.i18n.tr("model-sub-no-keys"),
        });
        ui.add_space(gob_ui::SPACE_M);
        if button(ui, true, glyph::CHECK, &self.i18n.tr("setup-close")) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

pub fn service_glyph(kind: AiService) -> &'static str {
    match kind {
        AiService::Local => glyph::DESKTOP,
        AiService::Custom => glyph::LINK,
        _ => glyph::CLOUD,
    }
}

fn button(ui: &mut egui::Ui, enabled: bool, g: &str, text: &str) -> bool {
    let button = egui::Button::new(format!("{g}  {text}"))
        .corner_radius(gob_ui::RADIUS)
        .min_size(Vec2::new(0.0, 30.0));
    ui.add_enabled(enabled, button).clicked()
}

/// One of the two ways: a card that is a button.
fn choice(ui: &mut egui::Ui, g: &str, title: &str, text: &str) -> bool {
    let fill = ui.visuals().window_fill;
    let hovered = ui.visuals().widgets.hovered.bg_fill;
    let accent = gob_ui::accent(ui);
    let mut card = egui::Frame::new()
        .fill(fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(gob_ui::RADIUS)
        .inner_margin(egui::Margin::same(gob_ui::SPACE_M as i8))
        .begin(ui);
    card.content_ui.horizontal(|ui| {
        // The card takes the clicks.
        ui.style_mut().interaction.selectable_labels = false;
        ui.label(RichText::new(g).size(gob_ui::LARGE_ICON_SIZE).color(accent));
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong());
            ui.label(RichText::new(text).weak());
        });
    });
    let response = card
        .allocate_space(ui)
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    if response.hovered() || response.has_focus() {
        card.frame.fill = hovered;
        card.frame.stroke.color = accent;
    }
    card.paint(ui);
    response.clicked()
}

impl eframe::App for Setup {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let frame = egui::Frame::central_panel(root.style())
            .inner_margin(egui::Margin::same(gob_ui::SPACE_L as i8));
        egui::CentralPanel::default().frame(frame).show(root, |ui| {
            if matches!(self.page, Page::Local | Page::Online) {
                egui::Panel::bottom("setup-back")
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        let text = self.i18n.tr("setup-back");
                        if button(ui, true, glyph::ARROW_LEFT, &text) {
                            self.page = Page::Where;
                            self.problem = None;
                            self.job = None;
                        }
                    });
            }
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| match self.page {
                    Page::Where => self.where_page(ui),
                    Page::Local => self.local_page(ui),
                    Page::Online => self.online_page(ui),
                    Page::Done => self.done_page(ui),
                });
        });
    }
}

/// Opens the wizard in a process of its own.
pub fn open() -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .arg(FLAG)
        .spawn()
        .map(drop)
}

/// Debug builds open the page in `KEYBOARD_GOBLOON_VIEW` (where | local | done, or a service), to
/// check it by screenshot without clicking.
fn start_page() -> (Page, Option<AiService>) {
    let wanted = cfg!(debug_assertions)
        .then(|| std::env::var("KEYBOARD_GOBLOON_VIEW").ok())
        .flatten();
    match wanted.as_deref() {
        Some("local") => (Page::Local, None),
        Some("done") => (Page::Done, None),
        Some("openai") => (Page::Online, Some(AiService::OpenAi)),
        Some("claude") => (Page::Online, Some(AiService::Claude)),
        Some("gemini") => (Page::Online, Some(AiService::Gemini)),
        Some("custom") => (Page::Online, Some(AiService::Custom)),
        _ => (Page::Where, None),
    }
}

pub fn run() -> eframe::Result {
    if kbg_platform::focus_window(TITLE) {
        return Ok(());
    }
    let Some(dir) = kbg_settings::data_dir(kbg_platform::default_data_dir) else {
        return Ok(());
    };
    // The installer waits for this window as for the panel: it is the same exe.
    kbg_platform::mark_panel();
    let settings = Settings::load(dir);
    let (x, y) = crate::anchor().unwrap_or_else(kbg_platform::cursor);
    let (work, scale) = kbg_platform::work_area_at(x, y);
    // In the middle of that screen.
    let middle = |from: i32, length: i32, own: f32| {
        (from as f32 + (length as f32 - own * scale).max(0.0) / 2.0) / scale
    };
    let place = [
        middle(work.x, work.w, SIZE.x),
        middle(work.y, work.h, SIZE.y),
    ];
    let icon = eframe::icon_data::from_png_bytes(crate::LOGO_PNG).expect("embedded logo is a PNG");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size(SIZE)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(icon)
            .with_position(place),
        ..Default::default()
    };
    let dir = dir.to_path_buf();
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            crate::set_fonts(&cc.egui_ctx);
            crate::apply_style(&cc.egui_ctx, &settings);
            let (page, wanted) = start_page();
            let online = settings.ai_service.filter(|s| *s != AiService::Local);
            let mut setup = Setup {
                i18n: crate::load_i18n(&settings),
                address: settings.ai_address.clone(),
                download: Download::new(dir.clone()),
                settings,
                dir,
                page,
                kind: AiService::OpenAi,
                model: String::new(),
                key: String::new(),
                stored: false,
                models: Vec::new(),
                job: None,
                problem: None,
            };
            setup.pick(wanted.or(online).unwrap_or(AiService::OpenAi));
            Ok(Box::new(setup))
        }),
    )
}
