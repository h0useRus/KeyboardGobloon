<p align="center">
  <img src="assets/icon/KeyboardGobloon.svg" width="140" alt="Keyboard Gobloon logo">
</p>

<h1 align="center">Keyboard Gobloon</h1>

<p align="center">
  <b>A light replacement for the Windows language switcher: fixes text typed in the wrong layout.</b>
</p>

<p align="center">
  <a href="https://github.com/h0useRus/KeyboardGobloon/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/h0useRus/KeyboardGobloon?label=release"></a>
  <a href="https://github.com/h0useRus/KeyboardGobloon/actions/workflows/release.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/h0useRus/KeyboardGobloon/release.yml?branch=dev&label=build"></a>
  <img alt="Windows 10 / 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4">
  <a href="https://discord.gg/8cd9APqwG4"><img alt="Discord" src="https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-green"></a>
</p>

<p align="center">
  <a href="https://h0userus.github.io/keyboard-gobloon/"><b>Website</b></a> ·
  <a href="https://github.com/h0useRus/KeyboardGobloon/releases/latest"><b>Download</b></a> ·
  <a href="https://discord.gg/8cd9APqwG4"><b>Discord</b></a> ·
  <a href="https://www.paypal.com/paypalme/h0userus"><b>Donate with PayPal</b></a>
</p>

---

Typed `ghbdtn` when you meant `привет`? Keyboard Gobloon notices as the word ends, retypes it in the
right layout and switches the layout for you. **Pause** puts your word back, or retypes the last word in
the next layout whenever you ask.

It runs in the tray, uses about 3 MB of memory and no CPU while you're not typing, and never sends or
stores what you type.

- **Languages:** automatic switching and typo fixes need a language pack. English and Russian come with
  the app; Spanish, French, German, Polish, Arabic and Persian are one click on the
  Home tab. Pause works between any layouts installed in Windows.
- **Selected text:** Shift+Pause retypes the selection in the other layout, Alt+Pause cycles its case
  (lower, UPPER, Title). Give it keys and another action transliterates it (`привет` ↔ `privet`).
- **Typos:** a word that is not in the dictionary is fixed as it ends when one slip of a finger
  explains it (a neighbouring key, two keys swapped, a key missed or doubled) and the right word is clear;
  Pause right after puts your word back. For languages with a language pack. Password boxes are left
  alone.
- **Capitals:** Shift held too long (`ПРивет`) and Caps Lock left on (`пРИВЕТ`) become `Привет` as the
  word ends, and Caps Lock is turned off.
- **Your words:** names, slang and terms you add on the Words tab are never "fixed". Your own
  replacements (`omw` → `on my way`, `(c)` → `©`) are typed for you as the word ends.
- **It learns:** take a fix back with Pause and that word is left alone until the app exits. It is kept in
  memory only, never on disk.
- **Sentence capitals**, off until you turn them on: the first word after a full stop, ! or ? gets its
  capital letter.
- **Not everywhere:** words stay as typed in full-screen programs such as games, in remote desktops and
  virtual machines, and in the programs you add (the Apps tab). The hotkeys still work there.
- **Paste as plain text:** Ctrl+Alt+V pastes only the text, without the font and colours it was copied
  with (no dark background from a dark app); Ctrl+V still pastes everything.
- **More ways to paste**, each off until you give it keys on the Hotkeys tab: as Markdown (from a web
  page or a document), as JSON (from JSON, XML or a table), as a .txt, .html or .png file (into
  Explorer, a chat or an e-mail), and the text in a copied picture (Windows' own text recognition).
  All of it on your computer: nothing is sent anywhere.
- **Every hotkey is yours:** all actions, including switching the layout (Windows' own keys by
  default, or any combination or a tap of Right Ctrl), are bound on the panel's Hotkeys tab.
- **The language in the tray** as two letters, like the Windows switcher, or as the country's flag,
  alone or on a key in your accent colour (the General tab).
- **A layout for each program**, off until you turn it on (the General tab): return to a program and the
  keyboard switches to the layout you last used there.
- **The language at the text cursor**, off until you turn it on (the General tab): when the layout changes,
  its letters or flag show there for a moment.
- **Works in administrators' windows too**, off until you turn it on (the General tab): Windows asks you, then
  a protected copy of the tray program runs with administrator rights.
- **Caps Lock and Num Lock on screen:** a padlock icon shows for a moment whether you just
  turned them on (closed) or off (open) (bottom right, or any corner you pick).
- **One click on the tray icon** opens a small panel with everything on tabs: turn it on or off, your
  layouts and their language packs, hotkeys, excluded programs, looks and updates.
- **Fix or reword the selected text** (Ctrl+Alt+P): a small window shows it with its mistakes fixed, or
  rephrased, professional, friendly or shorter; Enter puts it in place. You choose the language model: on
  your own computer (one download of 2.9 GB, about 3 GB of memory while it is loaded, and the text never
  leaves the computer), or online with your own key for OpenAI, Claude, Gemini or another service (no
  download, but the text you select is sent there).
  - **To set up an online model:** press Ctrl+Alt+P the first time, or *Change the model* on the Home tab;
    choose *Online, with your own key* and the service, click *Get a key*, paste the key, then *Test and use*.
  - The service charges your account for each use; a ChatGPT or Claude subscription does not include it.
    Gemini has a free tier, but Google may use the text sent on it to improve its products.
  - *Custom* takes any service with the OpenAI chat format, such as OpenRouter, Ollama or LM Studio.
- **Turn a rough prompt into a clear one** for Claude, ChatGPT or Gemini: the Prompt tab of the same window
  sorts your notes into task, facts and limits, in the structure each assistant likes, in your language.
  Pasted text and code stay exactly as they are.
- **Translate the selected text**, on the Translate tab of the same window: English, Russian, Spanish,
  French, German, Polish, Arabic and Persian. It goes into the language you picked last, and text already in
  that one into your own, so a pair of languages works both ways. Numbers that do not match the original are
  pointed out.
- **Copy text from the screen**, off until you give it keys on the Hotkeys tab: the screen freezes, you draw a
  box around text in a picture, a video or a window that does not let you select it, and it is on the
  clipboard. Windows' own text recognition reads it, in the languages installed in Windows; nothing is sent
  anywhere.
- **Type by voice:** hold Pause for 3 seconds and speak. Keep holding and let go when you are done, or let go at
  once and press Pause again to finish. The text goes into the text field you are in, over a selection if there is one,
  or to the clipboard. English, Russian, Ukrainian, Spanish, French, German, Italian, Portuguese, Korean and
  Chinese, by your keyboard layout, after one download of about 33 MB (the Home tab). Your voice never leaves your computer.
- **Long presses:** tick *Hold* next to any hotkey and it works only when you hold it; a short press of the same keys can
  do something else. How long is up to you, from half a second to 5 seconds.
- **Updates itself** from GitHub releases on start (or from About → Check for updates), final
  releases only or alpha builds too; installed and portable copies alike.

## Getting started

Windows 10 / 11 (x64): download the installer or the portable zip from the
[latest release](https://github.com/h0useRus/KeyboardGobloon/releases/latest). The installer needs no
administrator rights; Windows asks for them only if you turn on *Work in administrators' windows too*.

Builds are not code-signed yet, so Windows SmartScreen may warn on the first start:
*More info → Run anyway*.

Keyboard Gobloon is free, with no ads and no tracking. If it saves you time, a
[donation](https://www.paypal.com/paypalme/h0userus) helps keep it going.

## Building

Windows 10/11, Visual Studio Build Tools (C++ workload); the Rust version is pinned in
[`rust-toolchain.toml`](rust-toolchain.toml).

```sh
cargo build --release
target\release\KeyboardGobloon.exe
```

## Contributing

Bug reports, ideas, translations, language pack fixes and code are all welcome. The
[contribution guide](.github/CONTRIBUTING.md) explains how, in a few minutes, and most of it needs no programming.

## Credits

The language packs are built from [SCOWL](http://wordlist.aspell.net/), [OpenCorpora](https://opencorpora.org/),
[wordfreq](https://github.com/rspeer/wordfreq) and Hunspell dictionaries; each pack carries its data's license. The selected text is fixed by
[Gemma 4](https://huggingface.co/google/gemma-4-E2B-it) (Apache 2.0) running in
[llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT); both are downloaded from their own pages. Speech is
written down by [tinyasr](https://github.com/dkaraush/tinyasr) by dkaraush.

## License

[MIT](LICENSE), but for voice typing (`KeyboardGobloonVoice.exe`), a program of its own under the
[GPL 3.0](crates/keyboard-gobloon-voice/LICENSE) or later, as the speech recognizer in it
([notices](assets/VOICE-NOTICES.txt)). [Code signing policy](docs/CODE_SIGNING.md).
