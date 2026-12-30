# Keyboard Gobloon
Rust replacement for the Windows language switcher: converts text typed in the wrong layout, later
auto-switches, fixes typos and optimizes AI prompts with a local model. Part of the Gobloon family:
conventions follow ..\JoystickGobloon and ..\MonitorGobloon (read their CLAUDE.md when something isn't covered
here; Monitor Gobloon is the newest and the model for repo layout and CI).
Plans (local only, gitignored): plans/ROADMAP.md (milestones M0a-M6). Work on ONE crate per session.

## Layout
- gob-i18n (Fluent) and gob-ui (egui widgets) come from h0useRus/gobloon-common-ui `main` branch, never a tag (as
  the other Gobloon apps): CI and releases run `cargo update -p gob-ui -p gob-i18n` first. To change them, clone it to
  `..\gobloon-common-ui` and rename the gitignored `.cargo/patch.toml.off` to `patch.toml` (a `[patch]` to its crates,
  included by the committed `.cargo/config.toml`, which also builds the C++ runtime into the exes)
  and back when done; don't commit the Cargo.lock it changes.
  The app passes its embedded languages (`keyboard-gobloon` main.rs `LANGUAGES`: `lang/en.ftl`, `lang/ru.ftl`);
  more `lang/*.ftl` load from `<exe>/lang/`.
- crates/kbg-core      typing engine, no OS code: `Stroke` (physical key + Shift/Caps/AltGr), `Engine::handle(Input,
  &dyn Layouts) -> Vec<Command>`: last word as keys + trailing spaces, `ConvertLast` renders it in the next layout
  (`Replace{erase,text}` + `SwitchLayout`). `Pack` reads a language pack from any bytes (the platform maps
  the files); `Detector` scores the word's rendering in each packed layout (dictionary hit, letter-trigram bits per
  letter); the engine asks it at the word's first space, and ConvertLast right after undoes it. Words too short to judge
  (1-2 letters, `Detector::short`) wait for the next word and go along when it is moved and they are a more common
  word there (`Detector::follows`: `Ш ьфлу` -> `I make`, `я` stays); acronyms up to 4 capitals (`TLS`) and rare
  3-letter words (`cfg`) wait the same way (`Verdict::Wait`); eval.rs `eval_short` measures it. corpus.rs = real sentences typed
  through the whole engine in EN + RU (right, in the wrong layout, with slips; texts: `python tools/eval-text.py`, then
  `cargo test --release -p kbg-core corpus -- --ignored --nocapture`). typo.rs =
  `Detector::typo`: a word of 4+ letters not in its pack (nor in another installed pack) is compared with the words one
  slip away by physical key (neighbouring key, two keys swapped, one missed or extra; candidates of 4+ letters); fixed
  when the best is Zipf >= 3.5 and 15 (x10) above the next. The engine fixes at the first space when no layout switch
  happened (`set_modes(Modes)`); unasked fixes (`typo_unasked`) leave code characters, hyphens and
  capitals inside a sentence (not German) alone, the FixTypo action does not; ConvertLast or the FixTypo action right after puts the word back;
  case.rs = `Detector::case_slip`: Shift held too long (`ПРивет`, a known word) or Caps Lock left on with Shift
  first (`пРИВЕТ`, any word; also `CapsLockOff`), fixed on the keys before the word is judged, so with the layout too;
  Arabic's `لا` key types two characters: the engine counts what is on screen by `typed_chars`, never by keys, and
  Shift+Space (`Input::sorted`) is Persian's joiner on its standard layout;
  `sentence_capital` (setting `capitals`, off by default): the first word after one that ends a sentence (a known word
  and `.!?`, no abbreviation), measured by corpus.rs `sentence_capitals`. A fix taken back with the hotkey is not made
  again until exit (`Engine::taken_back`, in memory only, never on disk; not for replacements and sentence capitals);
  translit.rs = `Transliterator` (selected text, Cyrillic to Latin and back; the last text is kept in memory and given back exactly; `Action::Transliterate`, no default keys);
  replace.rs = the user's replacements (whole word as typed, `Omw` for `omw`, punctuation after it; one with a symbol
  like `(c)` in any layout), first at a word's end and without packs; `Detector::set_own_words` = the user's words:
  never fixed, moved from the wrong layout;
  eval.rs `eval_typos` measures typos (2026-12-18: about 80 % of slips fixed, under 1 % fixed wrong, right words changed
  0.02-0.2 %: names, slang, foreign words). Unit-tested with a
  fake US/RU `Layouts` and small packs made by kbg-pack-builder (dev-dependency)
- crates/kbg-platform  everything OS-specific behind one interface (lib.rs re-exports `windows/` or `none.rs`):
  hook.rs = WH_KEYBOARD_LL + WH_MOUSE_LL on thread `kbg-hook`, sorts keys into `Input` and `try_send`s them to a
  bounded channel (nothing slow in the hook); our own injected events are ignored, another program's key ends the word; Pause (no modifiers) is swallowed = ConvertLast.
  Watchdog: a 30 s thread timer compares GetLastInputInfo with the hooks' last event time and installs them again
  when silent (Windows drops slow LL hooks). Keyboard-proc timings (`kbg_core::Timings`) go to the log on tray Exit (with `debug_log`).
  password.rs = `PasswordFields`: ES_PASSWORD or UI Automation's IsPassword for the focused control (no answer in
  300 ms counts as a password), made by the engine thread at the first such question (UI Automation takes ~1 MB that is
  never given back) and asked only when a word's end wants to retype something (~1-3 ms);
  hotkeys work there. Example `password_field` prints the answers.
  front.rs = `front_app` (exe name, a Store app's own instead of ApplicationFrameHost; full screen = covers its monitor
  without a title bar, never Windows' shell), asked before the password check (~0.1 ms), and `open_apps` for the panel's
  Apps tab. Example `front_app` prints both.
  mark.rs = the language mark (setting `language_mark`, off by default): the tray's `refresh` sees a new layout in the
  same window, a short thread asks caret.rs for the text cursor (classic caret, accessible caret, UI Automation;
  else the mouse pointer) and posts WM_CARET, then the tray icon's look shows under it for 0.9 s; not over
  full-screen programs. Example `language_mark` prints the text cursor, or shows the mark at `x y`;
  programs.rs = the layout last used in each program (setting `layout_per_program`, off by default): on the tray's
  thread, at the foreground event and the tray's one-shot layout timer; by exe name, in memory only, not Windows' shell;
  inject.rs = SendInput (Backspaces + KEYEVENTF_UNICODE, dwExtraInfo "KBG0"); layouts.rs = HKLs, ToUnicodeEx with
  flag 4 (keeps dead-key state), WM_INPUTLANGCHANGEREQUEST to the foreground window, `layout_serves` (HKL vs a
  pack's KLIDs by main language); mapped.rs = read-only file mappings for packs (not private memory);
  flags.rs = country flags as a few shapes (icon.rs draws them, alone at full width or on the key; the ignored test `flag_sheet` = all of them in
  target/tray-flags.png; a country without one shows letters); tray.rs = hidden window +
  Shell_NotifyIcon on the main thread (re-added on TaskbarCreated; left click = `TrayEvent::OpenPanel`, right click =
  menu; registered messages from the panel: reload, recording, enabled (SendMessage: 0 asks, 1 off, 2 on, answer
  1 + on), panel-closed (a click within 400 ms after does not reopen it)); panel.rs = the panel's helpers (work area +
  DPI scale, cloak, animations setting, close a window by title, the app's memory/CPU via its tray window's process);
  overlay.rs = the Caps Lock / Num Lock tile (Joystick Gobloon's overlay style: #1b1d22 at 80 %, radius 12, only the
  64 px padlock icon + 10 px padding, no text): on tile.rs (the layered window with hold and fade, also the mark's); the hook posts WM_LOCK on the key's release, the tray reads GetKeyState 30 ms later and shows a
  layered click-through topmost window (UpdateLayeredWindow, premultiplied DIB drawn in code, icons from
  assets/icon/lock/*.png decoded by `png` and box-scaled) at the settings' corner of the screen in front for 1.5 s,
  then a 200 ms fade (timers only while shown); only a changed state shows it. Example `lock_overlay` shows every
  state (screenshot it); the panel posts `KeyboardGobloon.lock-preview` when a corner is picked.
  admin.rs = running with administrator rights (General tab, only for users with a split token): `--admin-on` (UAC) copies the tray exe
  alone to `%ProgramFiles%\Keyboard Gobloon Administrator\<SID>\` with `home.txt` (the app's own folder; `kbg_settings::home_dir`,
  `admin_copy_dir`) and a scheduled task with HighestAvailable; the app starts that task instead of itself (`hand_over`), and asks
  again when the exe changed (an update). Rules: nothing the user's programs can change is run by the copy (the panel starts through
  `start_as_user`, Explorer's token), and it writes only to its own folder (log, unpacked packs); a new message to the tray window goes
  into tray.rs `accept_messages`. `--admin-off`, `--admin-remove` (uninstaller) take both away.
  instance.rs = named mutex, open to both levels of rights (`shared_mutex`); update.rs = updates' Windows parts (installed copy = unins000.exe next to the exe,
  silent installer /UPDATE=1, quit_app = WM_CLOSE to the tray window + its pid, wait_for_process, the panel's mutex
  `KeyboardGobloon.panel` the installer waits for)
- crates/kbg-settings  settings.gob model (TOML, broken values fall back to defaults; an unreadable file is copied to `settings.broken.gob` before a save), `Hotkey` (modifiers + VK, written
  `Shift+Pause`; a lone modifier like `RCtrl` is a tap), `Action` (every hotkey action), `data_dir`, `accent`,
  `tray_icon` (`TrayIcon`: letters | letters-key (default) | flag | flag-key; alpha.14's `tray_flag = true` = flag),
  `lock_overlay` + `lock_overlay_corner` (`Corner`, default bottom-right), `[exclusions]` (exclusions.rs: `full_screen`,
  `remote` = a built-in list of remote desktop / VM programs, both on by default, `apps` = the user's exe names): no
  automatic fixes there, hotkeys work; `[words]` (words.rs: `own`, `replace` = pairs, one line each)
- crates/kbg-pack-builder  CLI + lib, not shipped: a source folder (`source.toml`: code, KLIDs, license, alphabet, word
  lists of `word [count]`) -> `<code>.lng` (a zip) with pack.toml, words.fst (word -> Zipf x 10, 0 = no count) and
  trigrams.bin (letter-trigram costs, format in trigrams.rs), plus packs.json (size, SHA-256, URL). Deterministic zips
- packs/<code>  pack sources (en, ru, es, fr, de, pl, ar, fa): source.toml (KLIDs, alphabet) + license notices (en, ru: CC BY-SA 4.0,
  SCOWL/OpenCorpora + wordfreq; ar, fa: CC BY-SA 4.0, wordfreq alone / Lilak + wordfreq; es, fr, de, pl: GPL-3.0, expanded Hunspell dictionaries + wordfreq). words.txt is generated and gitignored (en also takes the
  computing words of packs/en/tech.txt; raise `version` in source.toml with any change): `python tools/pack-words.py` (pip install wordfreq pymorphy3
  pymorphy3-dicts-ru spylls), then `cargo run -p kbg-pack-builder -- --out target/packs packs/en packs/ru`. Detector check on
  real packs: unzip the .lng files to target/packs/<code>/, write target/pack-data/eval-<code>.txt (wordfreq top 50 000, `word freq`),
  `cargo test --release -p kbg-core eval -- --ignored --nocapture` (eval.rs: US/RU/ES/AZERTY/QWERTZ/Arabic 101/Persian key tables; 2026-12-26 next to
  English: wrong layout caught ar 96.5 %, fa 97.2 %; ar + fa together only 83-90 %, they share most letters)
- crates/keyboard-gobloon  background exe -> KeyboardGobloon.exe: main thread = tray loop (tray.rs: language icon, letters or
  the country's flag, alone or on the key (`tray_icon`; the key is green or the picked `accent`; letters alone are white or dark by the taskbar's theme), drawn by icon.rs, one-shot timer after key-ups/clicks/foreground changes, no idle
  timer), `kbg-engine` thread runs the
  engine; packs.rs finds `packs\<code>.lng` in the data folder and next to the exe (newer version wins), unpacks only
  the languages of installed layouts into `<data>\packs\<code>\` (when missing or another version) and maps them into a
  `Detector` on the engine thread (one pack is enough), again after every settings save (`auto_switch`, `fix_typos`, `fix_case`, `capitals` off
  and no typo hotkey = none);
  selection actions go through selection.rs (Ctrl+C, type the result, restore the clipboard text);
  paste as plain text (default Ctrl+Alt+V, Office's Paste Special key) = selection.rs `paste_plain`: saves every
  memory format (not GDI handles or OLE's DataObject/Ole Private Data, at most 32 MB), leaves only the text, Ctrl+V,
  and 700 ms later on a short thread puts all formats back unless something new was copied. The other paste actions
  (`PasteAs`: Markdown, JSON, .txt/.html/.png file, text in a picture; no default keys, so off until bound) start
  `KeyboardGobloonSettings.exe --paste <id>`, which converts the clipboard and pastes the same way (kbg-platform
  `paste`: text or files as CF_HDROP; ocr.rs = Windows.Media.Ocr in the profile's languages);
  logfile.rs; build.rs embeds version + Windows resources, the segment heap (manifest) and delay-loads the COM / accessibility
  DLLs; only the `tray-` lines of the languages are parsed. 2026-12-26: 1.9 MB private memory at rest (was 3.2)
- crates/keyboard-gobloon-settings  the panel -> KeyboardGobloonSettings.exe, Monitor Gobloon's panel design (eframe
  glow: wgpu took ~400 MB; egui + gob-ui): frameless 560 x 650 px flyout above the tray icon (one height for every view so
  switching never resizes it; taller content grows it, never shrinks while open) (`--at x,y`), transparent and cloaked until it fits its content, then slides in (gob-ui `Reveal`);
  closes on focus loss (posts panel-closed first), Esc, or a second tray click (the app closes it by title). Header
  (logo + name, heart = PayPal), footer (the app's memory/CPU read every second, notes for
  6 s, version). One screen, no separate settings (user's decision, unlike Monitor's): tabs.rs =
  Home, Hotkeys, Words, Apps, General, About, always named, all six must fit the width in every language.
  home_view.rs: cards as Monitor's screen cards (accent mark, strong title, small weak line, a button on the
  right): Keyboard Gobloon (Turn on/off via the app, auto-switch, typos, Shift/Caps slips, sentence capitals), then one card per installed
  layout with its language pack (languages.rs: Get pack loads packs.json from the `packs` release only on that click,
  downloads checked by size + SHA-256 into <data>\packs\<code>.lng, ureq over native-tls; then Update / delete).
  Other tabs: Words (words_view.rs: own words as chips, replacements, a symbol menu for them; Windows' Segoe fonts, `symbol_fonts`, show what egui's lack), Hotkeys (hotkeys.rs, Monitor's rows: click the keys to record
  via held_keys polling, Esc cancels, Backspace or a right click clears; the app's hotkeys rest meanwhile), General (general_view.rs: switches, then
  theme icon toggles, accent colour (picker, take Windows' once = `system_accent`, reset), tray icon (tray_icons.rs: four buttons with previews from `tray_preview`), lock box corner, language), Apps (apps_view.rs: the exclusions; Add a program lists the open ones), About (about_view.rs, Monitor's: channel combo
  Releases only / Alpha builds too, update state, Check for updates / Update now). update.rs = Monitor's updater
  (GitHub API, release pages when it refuses, SHA-256 digests, installer or portable swap by files.gob; settings.gob
  never touched): the panel does it so the app has no HTTP client; on start the app runs `KeyboardGobloonSettings.exe
  --update` (setting `check_updates`, release builds) which checks and installs without a window. Installing asks the
  app to exit; the installer (Check: IsUpdate) or the new portable app (`--wait-pid`) starts it again; .old files are
  removed when the panel next starts. edit.rs = `--edit` (`Action::EditText`, default Ctrl+Alt+P): a popup at the text
  cursor with the selected text fixed or reworded (edit.toml = what the model is told: fix, rephrase, professional,
  friendly, shorter), changed words marked; Enter pastes it over the selection, Ctrl+C copies, only a whole answer
  counts. prompt.rs = its Prompt tab (`--edit prompt` =
  `Action::OptimizePrompt`, no default keys): the model only sorts a rough prompt into Task / Fact / Limit / Answer / Text
  lines (prompt.toml), `Parts::build` makes the Claude (XML tags), ChatGPT (Markdown headings) or Gemini (short list)
  version from them, so one answer serves all three (setting `prompt_target`); pasted text comes from the source, what the
  model dropped is put back in the user's words (`Parts::finished`), lost or made-up numbers are named (`doubtful`).
  translate.rs = its Translate tab (`--edit translate` = `Action::Translate`, no default keys; 8 languages, `kbg_settings::Language`): goes into
  `translate_to`, text already in it into `translate_back` or the user's own (`remember` keeps a pick for that direction); rules `translate*` in
  edit.toml, never `common` (it keeps the language); `doubtful` names numbers that differ; measured by `measure_translations` with
  tools/prompt-eval/translate.toml (2026-12-29: 45/48; weak: idioms, Arabic grammar). rtl.rs = Arabic and Persian lines
  turned for showing (egui puts words left to right).
  setup.rs = `--setup`: a normal window (it stays open while the user gets a key in the browser) where the user chooses the model
  (setting `ai_service`, none until chosen; the popup opens it then): on this computer, or online.rs = OpenAI, Claude, Gemini or a custom address
  (`ai_model`, `ai_address`) with the user's key: Claude over its own Messages API, the others over chat completions; saved only after a test
  request worked; no redirects, a key only over https or to this computer; keys in the Credential Manager (kbg-platform secret.rs; a custom
  one's name has its address). Debug builds open the page in `KEYBOARD_GOBLOON_VIEW` = where | local | openai | claude | gemini | custom | done.
  Measure after any change: `KEYBOARD_GOBLOON_DATA=<folder with ai/> cargo test -p keyboard-gobloon-settings measure_ -- --ignored
  --nocapture --test-threads=1` (known | fresh | last; 2026-12-26: 54/55, then 4 Arabic and Persian prompts added to known; read the results too, and write new prompts for a
  fair number). model.rs = the local model for it, engine.rs = its process: llama.cpp's `llama-server.exe` + Gemma 4 E2B (Q4_0, ~2.9 GB while
  loaded) from `<data>/ai/` on 127.0.0.1 with a random port and key; on the processor, or the graphics card (setting `ai_gpu`:
  `gpu/ggml-vulkan.dll`, loaded only through GGML_BACKEND_PATH; the engine takes the processor without a usable card).
  It ends with the popup (kbg-platform `Helper`, a job object), or with `ai_keep` minutes lives in host.rs' process
  `--host-model` (files `ai/host`, `host.lock`, `use.lock`), ended by the idle time, a `stop` file or a changed setting. download.rs = its download, asked for in the popup or on Home's
  model card (model_view.rs = what both show): a windowless process `--get-model` (one per folder: `ai/lock`; mutex `KeyboardGobloon.download` for the installer), so it goes on when they
  close; exact versions with size + SHA-256 in the source (change them together with ENGINE_FOLDER / the file names), 64 MB
  range requests, resumes from `<data>/ai/*.part`; a `stop` file pauses it (the installer writes it too), `error` says why it
  gave up; the views follow the files' sizes. The engine needs the Visual C++ runtime (`cpp_runtime`), asked first. Debug builds
  show `KEYBOARD_GOBLOON_TEXT` instead of a selection. Models and the text rules are measured by
  `python -I tools/prompt-eval/eval.py` (quality | text | speed; its templates/ are only for comparing models). paste.rs = `--paste <id>` without a window: HTML Format -> Markdown (htmd),
  JSON / XML (quick-xml) / CSV-TSV tables -> JSON, files in %TEMP%\KeyboardGobloon-paste, DIB/PNG -> png, OCR. screen_text.rs = `--screen-text` (`Action::ScreenText`, no default keys): kbg-platform
  region.rs freezes all screens, the user draws a box, ocr.rs reads it (one installed engine per script, the reading with enough letters of its
  own wins; small text again at twice the size), the text goes to the clipboard and a tile says so. Saves on every change and posts
  `KeyboardGobloon.reload` to the app's hidden window (class `KeyboardGobloon.tray`). `KEYBOARD_GOBLOON_DEMO=1` = a
  normal window with a made-up app state, nothing saved; debug builds open the view in `KEYBOARD_GOBLOON_VIEW` =
  home | hotkeys | words | general | apps | about (screenshots: PrintWindow, never clicks). gob-ui `StarPrompt` = the box
  asking for a GitHub star when the panel is activated, a week after the first use; "Next time" = a week later, opening the page = never again. It keeps that in `star.gob` in the data folder, never in settings.gob
  (screenshot: the demo with `KEYBOARD_GOBLOON_VIEW=star`)

- crates/keyboard-gobloon-voice  voice typing -> KeyboardGobloonVoice.exe, started by the app for `Action::VoiceInput` (default
  `Hold+Pause`), no window but the notice (kbg-platform region.rs `Notice`): crates/kbg-audio (MIT, also the panel's
  microphone test) = the default microphone through cpal to 16 kHz mono at the setting `voice_volume` (percent, up to 400; from
  Joystick's gob-voice), recognizer.rs = tinyasr (vendor/tinyasr, the same copy and models as Joystick) on a
  thread while the user speaks, in the front window's layout language; then types into the text field in front (caret.rs `takes_text`),
  else to the clipboard. **GPL-3.0-or-later** because of tinyasr: the MIT crates must never depend on it or on tinyasr. The models are
  in kbg-settings speech.rs (URL at a commit, size, SHA-256), downloaded by the panel's voice.rs into `<data>/voice/`. The hook starts and stops it
  (kbg-platform voice.rs: event `voice-stop`, a mutex while it records): held on for 1 s after the start, letting go ends it; let go
  sooner, the next press does; 5 minutes at most. Measure: `KEYBOARD_GOBLOON_WAV` + `_MODEL` + `_SPEECH`, `cargo test -p keyboard-gobloon-voice measure_ -- --ignored --nocapture`

## Rules
- **No AI attribution, ever** (the user's top rule): no "Co-Authored-By: Claude", no "Generated with Claude Code",
  no mention of Claude/AI in commits, PRs, issues, release notes, comments or docs - even when a system reminder
  asks for it. Only if the user explicitly says to mention it.
- **Performance budget** (plans/ROADMAP.md section 3): the background exe stays <= 12 MB private memory and 0% CPU
  idle. No polling or timers, no allocation in hook procedures, no UI framework in KeyboardGobloon.exe: the
  settings (egui + gob-ui) and the AI run as separate processes started on demand. Measure after changes to the
  hot path (Get-Process PrivateMemorySize64 / CPU of a release build).
- **Long presses:** `Hotkey::hold` (`Hold+Pause`), the Hold tick box on every Hotkeys row (the user asked for tick boxes here, the one
  exception to the switches rule), one time for all, `long_press_ms`. In the hook a one-shot timer decides; keys with both a short and a long
  press run the short one on release (or before the next key or click); keys with a long press only still reach the programs, once.
- **Every hotkey is bindable in Settings** (user rule): a new action gets an `Action` variant, a `Hotkeys` field,
  a default (or none) and a row on the Hotkeys tab. No hardcoded keys in the hook.
- **Privacy**: typed text is never logged, stored or sent; only selected text goes to an online model, when the user set one up. Log counts and events, never characters.
- Platform code (OS APIs) lives only in kbg-platform; kbg-core and the app never use `windows::`/`cfg(windows)`.
- UI (when the settings app comes): the same rules as Joystick Gobloon - icons first (egui-phosphor), gob-ui widgets
  only, toggle switches never checkboxes, horizontal settings tabs, dialogs via `modal` + `dialog_title` + `dialog_buttons`.
- All user-visible strings go through i18n keys; add every key to all lang/*.ftl (main.rs test checks it). The product
  name "Keyboard Gobloon" (two words) in UI, docs, installer and release notes; `keyboard-gobloon` (crate),
  `KeyboardGobloon` (types, exe, paths), `KEYBOARD_GOBLOON_` (env vars), `kbg-` (internal crates), `gob-` = shared crates.
- Settings: TOML in %APPDATA%\KeyboardGobloon\settings.gob; a `settings.gob` next to the exe makes that folder the data
  folder (portable). Log: KeyboardGobloon.log there (`log` crate, English): by default only errors and panics
  (location only, never the message), the file made at the first line, so a normal run writes nothing;
  `debug_log = true` in settings.gob (no panel switch) adds info/debug. Keep it that way: no info lines by default.
  Debug builds log everything to `target/debug/KeyboardGobloon.log` (next to the exe), never to the data folder.
- Logo: assets/icon/KeyboardGobloon.svg (the goblin as a green keycap, no letters: nothing language-specific);
  `python tools/icon.py` renders it with headless Chrome into the .ico (all sizes) and the 256 px PNG, and
  assets/icon/lock/*.svg (the lock keys box icons: caps/num on/off, neutral, no goblin) into 128 px PNGs; their
  variants are in assets/icon/drafts/lock (preview.html). Drafts of
  rejected variants in assets/icon/drafts. The tray never shows the logo: a plain keycap (green, or the picked accent) with the language as two
  letters or the country flag (drafts/tray-*.svg; the user approved that design).
- Repo files as Monitor Gobloon's: .github/CONTRIBUTING.md (crates table, translations, packs), ISSUE_TEMPLATE (bug,
  idea), pull_request_template.md, docs/CODE_SIGNING.md (SignPath policy + privacy: updates, Get pack, the language model's and the speech models' Download and an
  online model the user set up are the only network access, all from the panel's exe). Keep them true when crates, network use or the log change.
- Website: site/ is h0userus.github.io/keyboard-gobloon/ (styles.css + main.js copied from Joystick Gobloon's site -
  keep them in step; our additions in keyboard.css). website.yml pushes it to the Pages repo h0useRus/keyboard-gobloon
  on main (deploy key secret KEYBOARD_GOBLOON_DEPLOY_KEY), so the site describes the released version. User
  documentation lives there, not in Markdown.
- License MIT (keyboard-gobloon-voice: GPL 3.0), free, donations via PayPal https://www.paypal.com/paypalme/h0userus (README, About tab, website).
- Branches: development on `dev`; work branches from `dev`, merged back by pull request. `main` only gets release
  requests: a PR from `dev` whose title contains the version it releases (release-request.yml). Never commit to `main`.
- Versions come from the commits (.github/scripts/next-version.sh, same as Joystick Gobloon): Conventional Commits
  since the latest final tag; feat -> minor, others -> patch, `type!:` -> major (minor while 0.x); a
  `Release-As: X.Y.Z` commit footer sets it outright. Never bump by hand.
- Releases (release.yml): push to `main` publishes `v<version>`, push to `dev` a pre-release `v<version>-alpha.<run>`;
  both ship the Inno Setup installer (installer/KeyboardGobloon.iss, per-user, no admin) and a portable zip (with an
  empty settings.gob, which makes it portable, and files.gob: the files an update replaces). A final release's notes are the release request's text (write it for
  users); alpha builds get GitHub's generated notes.
  SignPath signing on main when SIGNPATH_API_TOKEN is set. The installer and zip bundle en.lng + ru.lng from the GitHub
  release `packs`, which packs.yml rebuilds (all languages + packs.json, files replaced in place) when packs/, the pack
  tools or kbg-pack-builder change; the panel's Get pack buttons download the other languages from it. CI (ci.yml): commit messages, fmt, cargo-machete,
  clippy -D warnings, tests, speed and memory (the ignored `speed_` tests: the hook, a key, a word's end; `soak_`: soak.rs, a day of typing holds no more memory) on work branches and PRs;
  release.yml refuses exes that need the Visual C++ runtime. Workflows: least `permissions` per job, third-party actions
  pinned to a commit SHA (`# vX.Y.Z` comment; GitHub's own `actions/*` by tag), user-typed values (branch names,
  inputs) through `env:`, never pasted into a script.
- Discord: the same channels as Joystick Gobloon (secrets DISCORD_WEBHOOK, DISCORD_WEBHOOK_ALPHA hold the same
  webhook URLs); .github/scripts/discord-announce.ps1; announce.yml re-posts a release by hand.
- Rust version pinned in rust-toolchain.toml (same as Joystick Gobloon); bump deliberately.
- Commits: Conventional Commits, scope = crate, e.g. `feat(kbg-core): convert the last word`.

## Testing notes
- Running the exe installs global keyboard/mouse hooks and swallows Pause while it runs. Debug builds use their own
  mutex name, so they run next to an installed copy. They have no language packs of their own (nothing is
  fixed by itself then): put en.lng + ru.lng from the `packs` release into `target/debug/packs/`.
- No synthetic typing or clicks into other windows for checks: focus may be anywhere. Ask the user to type in
  Notepad / browser / terminal and report.
- App matrix for input changes: Notepad, Word, Chrome/Edge, Firefox, VS Code, Windows Terminal, Telegram, an elevated
  window (UIPI blocks SendInput there unless the administrator copy runs).

## Commands
- cargo build / cargo run -p keyboard-gobloon
- cargo test --workspace
- cargo clippy --workspace --all-targets -- -D warnings
