//! Keyboard Gobloon's settings: TOML text in `settings.gob`, read by the app (again whenever the
//! settings window saves) and written by the settings window. Unknown or broken values fall
//! back to their defaults, so an old or hand-edited file never stops the app.

mod exclusions;
mod hotkey;
pub mod speech;
mod words;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub use exclusions::Exclusions;
pub use hotkey::{Hotkey, is_modifier, key_code, key_name};
pub use words::Words;

pub const FILE: &str = "settings.gob";
/// A copy of a settings file that could not be read, made before it is replaced.
pub const BROKEN_FILE: &str = "settings.broken.gob";

/// Every action a hotkey can start. All of them can be bound in the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Switch to the next layout. Unbound: the Windows hotkey switches, the app only follows.
    SwitchLayout,
    /// Retype the last word in the next layout.
    ConvertLast,
    /// Retype the selected text in the next layout.
    ConvertSelection,
    /// Cycle the selected text through lower, UPPER and Title case.
    ChangeCase,
    /// Give the selected text in the other alphabet (`привет` as `privet`).
    Transliterate,
    /// Fix the mistakes in the selected text or reword it, with the model on this computer.
    EditText,
    /// Make the selected rough prompt ready for an AI assistant, with the same model.
    OptimizePrompt,
    /// Translate the selected text, with the same model.
    Translate,
    /// Copy the text in a box drawn on the screen (Windows' own text recognition).
    ScreenText,
    /// Record speech and type what was said (a program of its own, on this computer).
    VoiceInput,
    /// Fix the typo in the last word, or put back the word a fix changed.
    FixTypo,
    /// Pause or resume Keyboard Gobloon (the hotkey itself keeps working).
    ToggleEnabled,
    /// Paste the clipboard as something else: plain text, Markdown, a file...
    Paste(PasteAs),
}

/// What a paste action makes of the clipboard (as PowerToys' Advanced Paste, all local).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PasteAs {
    /// The text only: no font, colours or other formatting.
    Plain,
    /// Formatted text (HTML) as Markdown.
    Markdown,
    /// JSON, XML or CSV/TSV as JSON.
    Json,
    /// The text as a .txt file (into a folder).
    TextFile,
    /// The formatted text as an .html file.
    HtmlFile,
    /// The picture as a .png file.
    PngFile,
    /// The text in a picture (Windows' own text recognition).
    ImageText,
}

impl PasteAs {
    pub const ALL: [PasteAs; 7] = [
        PasteAs::Plain,
        PasteAs::Markdown,
        PasteAs::Json,
        PasteAs::TextFile,
        PasteAs::HtmlFile,
        PasteAs::PngFile,
        PasteAs::ImageText,
    ];

    /// How it is named on the command line (`--paste markdown`) and in the translations.
    pub fn id(self) -> &'static str {
        match self {
            PasteAs::Plain => "plain",
            PasteAs::Markdown => "markdown",
            PasteAs::Json => "json",
            PasteAs::TextFile => "txt-file",
            PasteAs::HtmlFile => "html-file",
            PasteAs::PngFile => "png-file",
            PasteAs::ImageText => "image-text",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }
}

impl Action {
    pub const ALL: [Action; 19] = [
        Action::SwitchLayout,
        Action::ConvertLast,
        Action::ConvertSelection,
        Action::ChangeCase,
        Action::Transliterate,
        Action::EditText,
        Action::OptimizePrompt,
        Action::Translate,
        Action::ScreenText,
        Action::VoiceInput,
        Action::FixTypo,
        Action::Paste(PasteAs::Plain),
        Action::Paste(PasteAs::Markdown),
        Action::Paste(PasteAs::Json),
        Action::Paste(PasteAs::TextFile),
        Action::Paste(PasteAs::HtmlFile),
        Action::Paste(PasteAs::PngFile),
        Action::Paste(PasteAs::ImageText),
        Action::ToggleEnabled,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    #[serde(with = "hotkey::text")]
    pub switch_layout: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub convert_last: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub convert_selection: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub change_case: Option<Hotkey>,
    /// No keys until the user gives it some.
    #[serde(with = "hotkey::text")]
    pub transliterate: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub edit_text: Option<Hotkey>,
    /// No keys until the user gives it some: the window of `edit_text` has it on a tab.
    #[serde(with = "hotkey::text")]
    pub optimize_prompt: Option<Hotkey>,
    /// No keys until the user gives it some: a tab of the same window.
    #[serde(with = "hotkey::text")]
    pub translate: Option<Hotkey>,
    /// No keys until the user gives it some.
    #[serde(with = "hotkey::text")]
    pub screen_text: Option<Hotkey>,
    /// The voice hotkey: by default a long press of the key that converts the last word.
    #[serde(with = "hotkey::text")]
    pub voice_input: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub toggle_enabled: Option<Hotkey>,
    /// No keys until the user gives it some: typos are fixed as words end.
    #[serde(with = "hotkey::text")]
    pub fix_typo: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub paste_plain: Option<Hotkey>,
    // The other ways to paste have no keys until the user gives them some.
    #[serde(with = "hotkey::text")]
    pub paste_markdown: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub paste_json: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub paste_txt_file: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub paste_html_file: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub paste_png_file: Option<Hotkey>,
    #[serde(with = "hotkey::text")]
    pub paste_image_text: Option<Hotkey>,
}

/// VK_PAUSE
const PAUSE: u16 = 0x13;
/// The long presses offered in the settings window, in milliseconds.
pub const LONG_PRESSES: [u32; 7] = [500, 750, 1000, 1500, 2000, 3000, 5000];
/// The V key.
const V: u16 = 0x56;
/// The P key.
const P: u16 = 0x50;

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            switch_layout: None,
            convert_last: Some(Hotkey::key(PAUSE)),
            convert_selection: Some(Hotkey::key(PAUSE).shift()),
            change_case: Some(Hotkey::key(PAUSE).alt()),
            edit_text: Some(Hotkey::key(P).ctrl().alt()),
            voice_input: Some(Hotkey::key(PAUSE).held(true)),
            toggle_enabled: None,
            paste_plain: Some(Hotkey::key(V).ctrl().alt()),
            ..Self::NONE
        }
    }
}

impl Hotkeys {
    /// No hotkeys at all (while the settings record one).
    pub const NONE: Hotkeys = Hotkeys {
        switch_layout: None,
        convert_last: None,
        convert_selection: None,
        change_case: None,
        transliterate: None,
        edit_text: None,
        optimize_prompt: None,
        translate: None,
        screen_text: None,
        voice_input: None,
        toggle_enabled: None,
        fix_typo: None,
        paste_plain: None,
        paste_markdown: None,
        paste_json: None,
        paste_txt_file: None,
        paste_html_file: None,
        paste_png_file: None,
        paste_image_text: None,
    };

    pub fn get(&self, action: Action) -> Option<Hotkey> {
        match action {
            Action::SwitchLayout => self.switch_layout,
            Action::ConvertLast => self.convert_last,
            Action::ConvertSelection => self.convert_selection,
            Action::ChangeCase => self.change_case,
            Action::Transliterate => self.transliterate,
            Action::EditText => self.edit_text,
            Action::OptimizePrompt => self.optimize_prompt,
            Action::Translate => self.translate,
            Action::ScreenText => self.screen_text,
            Action::VoiceInput => self.voice_input,
            Action::ToggleEnabled => self.toggle_enabled,
            Action::FixTypo => self.fix_typo,
            Action::Paste(PasteAs::Plain) => self.paste_plain,
            Action::Paste(PasteAs::Markdown) => self.paste_markdown,
            Action::Paste(PasteAs::Json) => self.paste_json,
            Action::Paste(PasteAs::TextFile) => self.paste_txt_file,
            Action::Paste(PasteAs::HtmlFile) => self.paste_html_file,
            Action::Paste(PasteAs::PngFile) => self.paste_png_file,
            Action::Paste(PasteAs::ImageText) => self.paste_image_text,
        }
    }

    pub fn set(&mut self, action: Action, hotkey: Option<Hotkey>) {
        *match action {
            Action::SwitchLayout => &mut self.switch_layout,
            Action::ConvertLast => &mut self.convert_last,
            Action::ConvertSelection => &mut self.convert_selection,
            Action::ChangeCase => &mut self.change_case,
            Action::Transliterate => &mut self.transliterate,
            Action::EditText => &mut self.edit_text,
            Action::OptimizePrompt => &mut self.optimize_prompt,
            Action::Translate => &mut self.translate,
            Action::ScreenText => &mut self.screen_text,
            Action::VoiceInput => &mut self.voice_input,
            Action::ToggleEnabled => &mut self.toggle_enabled,
            Action::FixTypo => &mut self.fix_typo,
            Action::Paste(PasteAs::Plain) => &mut self.paste_plain,
            Action::Paste(PasteAs::Markdown) => &mut self.paste_markdown,
            Action::Paste(PasteAs::Json) => &mut self.paste_json,
            Action::Paste(PasteAs::TextFile) => &mut self.paste_txt_file,
            Action::Paste(PasteAs::HtmlFile) => &mut self.paste_html_file,
            Action::Paste(PasteAs::PngFile) => &mut self.paste_png_file,
            Action::Paste(PasteAs::ImageText) => &mut self.paste_image_text,
        } = hotkey;
    }

    /// A file from before an action existed gets that action's default keys: when another
    /// action holds them already, the new action stays without keys instead.
    fn drop_clashing_defaults(&mut self) {
        for action in [
            Action::Paste(PasteAs::Plain),
            Action::EditText,
            Action::VoiceInput,
        ] {
            if let Some(hotkey) = self.get(action)
                && self.bound_elsewhere(action, hotkey).is_some()
            {
                self.set(action, None);
            }
        }
    }

    /// The other action already bound to `hotkey`, if any.
    pub fn bound_elsewhere(&self, action: Action, hotkey: Hotkey) -> Option<Action> {
        Action::ALL
            .into_iter()
            .find(|&a| a != action && self.get(a) == Some(hotkey))
    }
}

/// Which builds update the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    /// Final releases only.
    #[default]
    Release,
    /// Alpha builds and final releases, whichever is newest.
    Alpha,
}

/// Where on the screen the Caps Lock / Num Lock overlay shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

impl Corner {
    pub const ALL: [Corner; 6] = [
        Corner::TopLeft,
        Corner::TopCenter,
        Corner::TopRight,
        Corner::BottomLeft,
        Corner::BottomCenter,
        Corner::BottomRight,
    ];

    /// Its name in settings.gob (`bottom-right`), also its i18n key's end.
    pub fn id(self) -> &'static str {
        match self {
            Corner::TopLeft => "top-left",
            Corner::TopCenter => "top-center",
            Corner::TopRight => "top-right",
            Corner::BottomLeft => "bottom-left",
            Corner::BottomCenter => "bottom-center",
            Corner::BottomRight => "bottom-right",
        }
    }
}

/// The AI assistant a prompt is made ready for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PromptTarget {
    #[default]
    Claude,
    ChatGpt,
    Gemini,
}

impl PromptTarget {
    pub const ALL: [PromptTarget; 3] = [
        PromptTarget::Claude,
        PromptTarget::ChatGpt,
        PromptTarget::Gemini,
    ];

    /// Its product name, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            PromptTarget::Claude => "Claude",
            PromptTarget::ChatGpt => "ChatGPT",
            PromptTarget::Gemini => "Gemini",
        }
    }
}

/// A language to translate into: those with a language pack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Ru,
    Es,
    Fr,
    De,
    Pl,
    Ar,
    Fa,
}

impl Language {
    pub const ALL: [Language; 8] = [
        Language::En,
        Language::Ru,
        Language::Es,
        Language::Fr,
        Language::De,
        Language::Pl,
        Language::Ar,
        Language::Fa,
    ];

    /// Its code, as in settings.gob; its name is `language-<id>` in the translations.
    pub fn id(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Ru => "ru",
            Language::Es => "es",
            Language::Fr => "fr",
            Language::De => "de",
            Language::Pl => "pl",
            Language::Ar => "ar",
            Language::Fa => "fa",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.id() == id)
    }
}

/// Where the language model for selected text runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiService {
    /// On this computer.
    Local,
    OpenAi,
    Claude,
    Gemini,
    /// Any address that speaks OpenAI's chat completions format.
    Custom,
}

impl AiService {
    pub const ONLINE: [AiService; 4] = [
        AiService::OpenAi,
        AiService::Claude,
        AiService::Gemini,
        AiService::Custom,
    ];

    /// Its product name, the same in every language; none for the other two.
    pub fn name(self) -> Option<&'static str> {
        match self {
            AiService::OpenAi => Some("OpenAI"),
            AiService::Claude => Some("Claude"),
            AiService::Gemini => Some("Gemini"),
            AiService::Local | AiService::Custom => None,
        }
    }
}

/// How the tray icon shows the language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TrayIcon {
    /// Two letters straight on the taskbar.
    Letters,
    /// Two letters on the green key.
    #[default]
    LettersKey,
    /// The flag of the layout's country, as large as the icon.
    Flag,
    /// The flag on the green key.
    FlagKey,
}

impl TrayIcon {
    pub const ALL: [TrayIcon; 4] = [
        TrayIcon::Letters,
        TrayIcon::LettersKey,
        TrayIcon::Flag,
        TrayIcon::FlagKey,
    ];

    /// Its name in settings.gob (`letters-key`), also its i18n key's end.
    pub fn id(self) -> &'static str {
        match self {
            TrayIcon::Letters => "letters",
            TrayIcon::LettersKey => "letters-key",
            TrayIcon::Flag => "flag",
            TrayIcon::FlagKey => "flag-key",
        }
    }

    pub fn is_flag(self) -> bool {
        matches!(self, TrayIcon::Flag | TrayIcon::FlagKey)
    }

    pub fn has_key(self) -> bool {
        matches!(self, TrayIcon::LettersKey | TrayIcon::FlagKey)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// UI language code; empty follows the system.
    pub language: String,
    pub theme: Theme,
    /// The accent colour picked in the settings (`[r, g, b]`); none = the Gobloon green.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<[u8; 3]>,
    /// Retype words typed in the wrong layout as they end (needs the languages' packs).
    pub auto_switch: bool,
    /// Fix typos as words end (needs the language's pack).
    pub fix_typos: bool,
    /// Fix slips of Shift and Caps Lock as words end (needs the language's pack).
    pub fix_case: bool,
    /// Start sentences with a capital letter (needs the language's pack).
    pub capitals: bool,
    /// Each program gets back the layout last used in it.
    pub layout_per_program: bool,
    /// The new language shows next to the text cursor for a moment when the layout changes.
    pub language_mark: bool,
    /// Show Caps Lock and Num Lock changes on the screen for a moment.
    pub lock_overlay: bool,
    pub lock_overlay_corner: Corner,
    pub tray_icon: TrayIcon,
    /// The last one picked in the window with the selected text.
    pub prompt_target: PromptTarget,
    /// Selected text is translated into this language, the last one picked...
    pub translate_to: Language,
    /// ...and text that is in it already into this one; none = the user's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translate_back: Option<Language>,
    /// Where the language model runs; none until the user chose.
    pub ai_service: Option<AiService>,
    /// The online model's name.
    pub ai_model: String,
    /// The address of a custom service. Its key is never here (kbg-platform secret.rs).
    pub ai_address: String,
    /// Run the language model on the graphics card.
    pub ai_gpu: bool,
    /// Minutes the language model stays loaded after its window closed; 0 = not at all.
    pub ai_keep: u32,
    /// Look for a new version on start and install it.
    pub check_updates: bool,
    pub update_channel: UpdateChannel,
    /// Write events and timings to the log too, not only errors. No switch in the panel: set
    /// `debug_log = true` at the top of settings.gob (before the first `[table]`) by hand.
    #[serde(skip_serializing_if = "is_false")]
    pub debug_log: bool,
    /// How long the keys of a long press (`Hold+Pause`) are held, in milliseconds.
    pub long_press_ms: u32,
    /// The microphone's volume for voice typing in percent, 0 to 400; 100 = as recorded.
    pub voice_volume: u32,
    /// Where words are not fixed by themselves.
    pub exclusions: Exclusions,
    pub words: Words,
    pub hotkeys: Hotkeys,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: String::new(),
            theme: Theme::default(),
            accent: None,
            auto_switch: true,
            fix_typos: true,
            fix_case: true,
            capitals: false,
            layout_per_program: false,
            language_mark: false,
            lock_overlay: true,
            lock_overlay_corner: Corner::default(),
            tray_icon: TrayIcon::default(),
            prompt_target: PromptTarget::default(),
            translate_to: Language::default(),
            translate_back: None,
            ai_service: None,
            ai_model: String::new(),
            ai_address: String::new(),
            ai_gpu: false,
            ai_keep: 0,
            check_updates: true,
            update_channel: UpdateChannel::default(),
            debug_log: false,
            long_press_ms: 3000,
            voice_volume: 100,
            exclusions: Exclusions::default(),
            words: Words::default(),
            hotkeys: Hotkeys::default(),
        }
    }
}

/// Next to the exe of the administrator copy (kbg-platform admin.rs): the folder of the app it
/// belongs to.
pub const HOME_FILE: &str = "home.txt";

/// The home of the administrator copy in `folder`; `None` when it is none.
pub fn home_of(folder: &Path) -> Option<PathBuf> {
    let home = std::fs::read_to_string(folder.join(HOME_FILE)).ok()?;
    Some(PathBuf::from(home.trim()))
}

fn exe_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}

/// This process's own folder when it is the administrator copy.
pub fn admin_copy_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| exe_dir().filter(|dir| home_of(dir).is_some()))
        .as_deref()
}

/// The app's folder, with the panel, languages and packs: the exe's, for the administrator copy
/// that of the app it belongs to.
pub fn home_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| match admin_copy_dir() {
        Some(copy) => home_of(copy),
        None => exe_dir(),
    })
    .as_deref()
}

/// Folder of settings and the log: the app's folder when it holds a `settings.gob` (portable
/// copy), else `default` (the user's application data, from the platform).
pub fn data_dir(default: impl FnOnce() -> Option<PathBuf>) -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let local = home_dir()
            .filter(|dir| dir.join(FILE).is_file())
            .map(Path::to_path_buf);
        local.or_else(default)
    })
    .as_deref()
}

impl Settings {
    /// Reads `dir/settings.gob`; missing or unreadable values are defaults.
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FILE))
            .ok()
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Takes over which language model is used from the file in `dir`: the wizard, a process of its own,
    /// may have changed it since. Nothing changes when the file cannot be read.
    pub fn take_model(&mut self, dir: &Path) {
        let file = std::fs::read_to_string(dir.join(FILE)).ok();
        if let Some(now) = file.and_then(|text| toml::from_str::<Self>(&text).ok()) {
            self.ai_service = now.ai_service;
            self.ai_model = now.ai_model;
            self.ai_address = now.ai_address;
        }
    }

    /// Like [`Settings::load`] from text: a broken table or value is replaced by its default
    /// instead of losing the whole file.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::parse_values(text);
        settings.hotkeys.drop_clashing_defaults();
        // Shorter, every press would be a long one.
        settings.long_press_ms = settings.long_press_ms.clamp(300, 10_000);
        settings.voice_volume = settings.voice_volume.min(400);
        // 0.1.0-alpha.14 had only a switch for the flag.
        if let Ok(table) = toml::from_str::<toml::Table>(text)
            && !table.contains_key("tray_icon")
            && table.get("tray_flag") == Some(&toml::Value::Boolean(true))
        {
            settings.tray_icon = TrayIcon::Flag;
        }
        settings
    }

    fn parse_values(text: &str) -> Self {
        if let Ok(settings) = toml::from_str(text) {
            return settings;
        }
        let Ok(table) = toml::from_str::<toml::Table>(text) else {
            return Self::default();
        };
        let mut settings = Self::default();
        let field = |name: &str| table.get(name).cloned();
        if let Some(Ok(v)) = field("language").map(toml::Value::try_into) {
            settings.language = v;
        }
        if let Some(Ok(v)) = field("theme").map(toml::Value::try_into) {
            settings.theme = v;
        }
        if let Some(Ok(v)) = field("accent").map(toml::Value::try_into) {
            settings.accent = Some(v);
        }
        if let Some(Ok(v)) = field("auto_switch").map(toml::Value::try_into) {
            settings.auto_switch = v;
        }
        if let Some(Ok(v)) = field("fix_typos").map(toml::Value::try_into) {
            settings.fix_typos = v;
        }
        if let Some(Ok(v)) = field("fix_case").map(toml::Value::try_into) {
            settings.fix_case = v;
        }
        if let Some(Ok(v)) = field("capitals").map(toml::Value::try_into) {
            settings.capitals = v;
        }
        if let Some(Ok(v)) = field("layout_per_program").map(toml::Value::try_into) {
            settings.layout_per_program = v;
        }
        if let Some(Ok(v)) = field("language_mark").map(toml::Value::try_into) {
            settings.language_mark = v;
        }
        if let Some(Ok(v)) = field("lock_overlay").map(toml::Value::try_into) {
            settings.lock_overlay = v;
        }
        if let Some(Ok(v)) = field("lock_overlay_corner").map(toml::Value::try_into) {
            settings.lock_overlay_corner = v;
        }
        if let Some(Ok(v)) = field("tray_icon").map(toml::Value::try_into) {
            settings.tray_icon = v;
        }
        if let Some(Ok(v)) = field("prompt_target").map(toml::Value::try_into) {
            settings.prompt_target = v;
        }
        if let Some(Ok(v)) = field("translate_to").map(toml::Value::try_into) {
            settings.translate_to = v;
        }
        if let Some(Ok(v)) = field("translate_back").map(toml::Value::try_into) {
            settings.translate_back = Some(v);
        }
        if let Some(Ok(v)) = field("ai_service").map(toml::Value::try_into) {
            settings.ai_service = Some(v);
        }
        if let Some(Ok(v)) = field("ai_model").map(toml::Value::try_into) {
            settings.ai_model = v;
        }
        if let Some(Ok(v)) = field("ai_address").map(toml::Value::try_into) {
            settings.ai_address = v;
        }
        if let Some(Ok(v)) = field("ai_gpu").map(toml::Value::try_into) {
            settings.ai_gpu = v;
        }
        if let Some(Ok(v)) = field("ai_keep").map(toml::Value::try_into) {
            settings.ai_keep = v;
        }
        if let Some(Ok(v)) = field("check_updates").map(toml::Value::try_into) {
            settings.check_updates = v;
        }
        if let Some(Ok(v)) = field("update_channel").map(toml::Value::try_into) {
            settings.update_channel = v;
        }
        if let Some(Ok(v)) = field("debug_log").map(toml::Value::try_into) {
            settings.debug_log = v;
        }
        if let Some(Ok(v)) = field("long_press_ms").map(toml::Value::try_into) {
            settings.long_press_ms = v;
        }
        if let Some(Ok(v)) = field("voice_volume").map(toml::Value::try_into) {
            settings.voice_volume = v;
        }
        if let Some(toml::Value::Table(exclusions)) = field("exclusions") {
            settings.exclusions = Exclusions::from_table(&exclusions);
        }
        if let Some(toml::Value::Table(words)) = field("words") {
            settings.words = Words::from_table(&words);
        }
        if let Some(toml::Value::Table(hotkeys)) = field("hotkeys") {
            for (name, value) in hotkeys {
                let one = toml::Table::from_iter([(name, value)]);
                if let Ok(parsed) = toml::Value::Table(one).try_into::<Hotkeys>() {
                    for action in Action::ALL {
                        let default = Hotkeys::default().get(action);
                        if parsed.get(action) != default {
                            settings.hotkeys.set(action, parsed.get(action));
                        }
                    }
                }
            }
        }
        settings
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        // A mistake made by hand loads as the defaults: the user's own values are kept aside.
        let path = dir.join(FILE);
        let readable = std::fs::read_to_string(&path)
            .is_ok_and(|old| toml::from_str::<toml::Table>(&old).is_ok());
        if !readable && path.exists() {
            std::fs::copy(&path, dir.join(BROKEN_FILE))?;
        }
        // Written whole and then renamed, so the app never reads half a file.
        let tmp = dir.join(format!("{FILE}.tmp"));
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Settings {
            language: "ru".into(),
            theme: Theme::Dark,
            accent: Some([200, 100, 50]),
            auto_switch: false,
            fix_case: false,
            capitals: true,
            layout_per_program: true,
            language_mark: true,
            lock_overlay: false,
            lock_overlay_corner: Corner::TopCenter,
            tray_icon: TrayIcon::FlagKey,
            prompt_target: PromptTarget::ChatGpt,
            translate_to: Language::De,
            translate_back: Some(Language::Fa),
            ai_service: Some(AiService::OpenAi),
            ai_model: "a-model".into(),
            ai_address: "http://localhost:1/v1".into(),
            ai_gpu: true,
            ai_keep: 5,
            long_press_ms: 1500,
            voice_volume: 250,
            ..Default::default()
        };
        s.hotkeys.switch_layout = Some("RCtrl".parse().unwrap());
        s.hotkeys.change_case = None;
        let text = toml::to_string_pretty(&s).unwrap();
        assert!(text.contains("switch_layout = \"RCtrl\""), "{text}");
        assert!(text.contains("change_case = \"\""), "{text}");
        assert_eq!(Settings::parse(&text), s);
    }

    #[test]
    fn a_file_with_a_mistake_is_kept_when_saving() {
        let dir = std::env::temp_dir().join(format!("kbg-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let broken = "debug_log = True\n[exclusions]\napps = [\"Code.exe\"]\n";
        std::fs::write(dir.join(FILE), broken).unwrap();
        let settings = Settings::load(&dir);
        settings.save(&dir).unwrap();
        // Saved again, the copy stays.
        settings.save(&dir).unwrap();
        let kept = std::fs::read_to_string(dir.join(BROKEN_FILE)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(kept, broken);
    }

    #[test]
    fn debug_log_only_written_when_on() {
        let off = toml::to_string_pretty(&Settings::default()).unwrap();
        assert!(!off.contains("debug_log"), "{off}");
        let s = Settings::parse("debug_log = true\n");
        assert!(s.debug_log);
        assert_eq!(Settings::parse(&toml::to_string_pretty(&s).unwrap()), s);
        // Kept when another value is broken.
        assert!(Settings::parse("debug_log = true\ntheme = 5\n").debug_log);
    }

    #[test]
    fn tray_icons() {
        let icon = |text: &str| Settings::parse(text).tray_icon;
        for i in TrayIcon::ALL {
            assert_eq!(icon(&format!("tray_icon = \"{}\"\n", i.id())), i);
        }
        // Kept when another value is broken.
        assert_eq!(icon("tray_icon = \"flag\"\ntheme = 5\n"), TrayIcon::Flag);
        // The switch of alpha.14.
        assert_eq!(icon("tray_flag = true\n"), TrayIcon::Flag);
        assert_eq!(icon("tray_flag = false\n"), TrayIcon::LettersKey);
        assert_eq!(
            icon("tray_flag = true\ntray_icon = \"letters\"\n"),
            TrayIcon::Letters
        );
    }

    #[test]
    fn defaults_for_missing_and_broken_values() {
        assert_eq!(Settings::parse(""), Settings::default());
        let s = Settings::parse(
            "theme = \"purple\"\n[hotkeys]\nconvert_last = \"F9\"\nchange_case = \"Hyper+Q\"\n",
        );
        assert_eq!(s.theme, Theme::System);
        assert!(s.auto_switch);
        assert!(s.fix_case);
        assert!(!s.capitals);
        assert!(!s.layout_per_program);
        assert!(Settings::parse("theme = 1\nlayout_per_program = true\n").layout_per_program);
        assert!(!s.language_mark);
        assert!(Settings::parse("theme = 1\nlanguage_mark = true\n").language_mark);
        assert!(Settings::parse("theme = 1\ncapitals = true\n").capitals);
        assert!(!Settings::parse("theme = 1\nfix_case = false\n").fix_case);
        assert_eq!(s.accent, None);
        assert!(s.lock_overlay);
        let channel =
            Settings::parse("theme = 1\nupdate_channel = \"alpha\"\ncheck_updates = false\n");
        assert_eq!(channel.update_channel, UpdateChannel::Alpha);
        assert!(!channel.check_updates);
        assert_eq!(
            Settings::parse("theme = 1\nupdate_channel = \"beta\"\n").update_channel,
            UpdateChannel::Release
        );
        let corner = Settings::parse("theme = 1\nlock_overlay_corner = \"top-left\"\n");
        assert_eq!(corner.lock_overlay_corner, Corner::TopLeft);
        assert_eq!(
            Settings::parse("theme = 1\nlock_overlay_corner = \"middle\"\n").lock_overlay_corner,
            Corner::BottomRight
        );
        assert_eq!(Settings::parse("accent = [1, 2]\n").accent, None);
        assert!(
            !Settings::parse(
                "theme = 1
auto_switch = false
"
            )
            .auto_switch
        );
        assert_eq!(s.hotkeys.convert_last, Some("F9".parse().unwrap()));
        assert_eq!(s.hotkeys.change_case, Hotkeys::default().change_case);
    }

    #[test]
    fn conflicts() {
        let h = Hotkeys::default();
        assert_eq!(
            h.bound_elsewhere(Action::SwitchLayout, Hotkey::key(PAUSE)),
            Some(Action::ConvertLast)
        );
        assert_eq!(
            h.bound_elsewhere(Action::ConvertLast, Hotkey::key(PAUSE)),
            None
        );
    }

    #[test]
    fn a_long_press_shares_its_keys_with_a_short_one() {
        let h = Hotkeys::default();
        assert_eq!(h.voice_input, Some("Hold+Pause".parse().unwrap()));
        assert_eq!(h.convert_last, Some("Pause".parse().unwrap()));
        let hold = Hotkey::key(PAUSE).held(true);
        assert_eq!(h.bound_elsewhere(Action::VoiceInput, hold), None);
        assert_eq!(
            h.bound_elsewhere(Action::ChangeCase, hold),
            Some(Action::VoiceInput)
        );
        let s = Settings::parse("theme = 1\nlong_press_ms = 750\n");
        assert_eq!(s.long_press_ms, 750);
        assert_eq!(Settings::parse("long_press_ms = 0\n").long_press_ms, 300);
        let s = Settings::parse("theme = 1\nvoice_volume = 900\n");
        assert_eq!(s.voice_volume, 400);
        // Another action holds the default already.
        let s = Settings::parse("[hotkeys]\nchange_case = \"Hold+Pause\"\n");
        assert_eq!(s.hotkeys.voice_input, None);
    }

    #[test]
    fn the_model_chosen_elsewhere_is_taken_over() {
        let dir = std::env::temp_dir().join(format!("kbg-model-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wizard = Settings {
            ai_service: Some(AiService::Claude),
            ai_model: "a-model".into(),
            ..Settings::default()
        };
        wizard.save(&dir).unwrap();
        let mut panel = Settings {
            fix_typos: false,
            ..Settings::default()
        };
        panel.take_model(&dir);
        assert_eq!(panel.ai_service, Some(AiService::Claude));
        assert_eq!(panel.ai_model, "a-model");
        assert!(!panel.fix_typos);
        // A broken or missing file changes nothing.
        std::fs::write(dir.join(FILE), "ai_service = [").unwrap();
        panel.take_model(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        panel.take_model(&dir);
        assert_eq!(panel.ai_service, Some(AiService::Claude));
    }

    #[test]
    fn new_defaults_give_way_to_older_keys() {
        // A file from before paste as plain text, with its default keys on another action.
        let s = Settings::parse("[hotkeys]\ntoggle_enabled = \"Ctrl+Alt+V\"\n");
        assert_eq!(
            s.hotkeys.toggle_enabled,
            Some("Ctrl+Alt+V".parse().unwrap())
        );
        assert_eq!(s.hotkeys.paste_plain, None);
        let s = Settings::parse("[hotkeys]\nchange_case = \"Ctrl+Alt+P\"\n");
        assert_eq!(s.hotkeys.edit_text, None);
        assert_eq!(
            Settings::parse("").hotkeys.paste_plain,
            Hotkeys::default().paste_plain
        );
    }
}
