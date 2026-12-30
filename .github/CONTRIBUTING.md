# Contributing to Keyboard Gobloon

Thanks for wanting to help! Keyboard Gobloon is a small tray app, and most of what makes it better comes from people
telling how it works with their layouts and programs.

**Quick links:** [Website](https://h0userus.github.io/keyboard-gobloon/) ·
[Discord](https://discord.gg/8cd9APqwG4) · [Issues](https://github.com/h0useRus/KeyboardGobloon/issues) ·
[Discussions](https://github.com/h0useRus/KeyboardGobloon/discussions)

## What you can do

| You want to… | Do this |
| --- | --- |
| Ask how something works | [Discord](https://discord.gg/8cd9APqwG4) is the fastest |
| Report a bug | [New issue → Something doesn't work](https://github.com/h0useRus/KeyboardGobloon/issues/new/choose); attach the log |
| Suggest a feature | [New issue → Idea](https://github.com/h0useRus/KeyboardGobloon/issues/new/choose), or a discussion if it needs talking through |
| Translate the app | See [Translations](#translations) below |
| Improve a language pack | See [Language packs](#language-packs) below |
| Write code | Read on |

## A good bug report

1. **The log:** `KeyboardGobloon.log` in `%APPDATA%\KeyboardGobloon` (or next to the program for a portable copy).
   By default it holds only errors; for the whole story add the line `debug_log = true` at the top of `settings.gob` (before `[hotkeys]`) in the
   same folder, restart Keyboard Gobloon and repeat the problem. It holds counts and events, never the text you type.
2. **Your layouts:** the keyboard layouts installed in Windows (e.g. "English (US)", "Russian - Mnemonic").
3. **The program you typed in:** Notepad, a browser, Word, a terminal… Some programs, and windows running as
   administrator (which need *Work in administrators' windows too* on the General tab), handle typed text their own way.
   With that switch on the log is in `%ProgramFiles%\Keyboard Gobloon Administrator`.

Plus the version (bottom right of the panel) and the steps.

## Translations

The app's texts are [Fluent](https://projectfluent.org/) files in [`lang/`](../lang), one per language
(`en.ftl` is the original). To fix a translation, edit the file and open a pull request, or post the corrected
lines in an issue.

A new language: copy `en.ftl` to `<code>.ftl` (e.g. `pl.ftl`), translate the text after each `=`, and keep the
keys and `{ $placeholders }` as they are. To try it without building, put a `lang` folder with your file next to
`KeyboardGobloon.exe` and pick it on the panel's General tab. "Keyboard Gobloon" stays untranslated.

## Language packs

Automatic layout switching uses a pack per language: a word list and letter statistics. The sources are in
[`packs/`](../packs) (`source.toml`: alphabet and layouts); the word lists are generated from open data by
[`tools/pack-words.py`](../tools/pack-words.py) and built by `kbg-pack-builder`. Words that get switched when they
shouldn't (or the other way round) are worth an issue: name the language, the layouts and the word.

## Code

Keyboard Gobloon is written in Rust; the panel uses [egui](https://github.com/emilk/egui). The Rust
version is pinned in [`rust-toolchain.toml`](../rust-toolchain.toml); `rustup` installs it on the first build.
Windows 10/11 with Visual Studio Build Tools (C++ workload).

```sh
git clone https://github.com/h0useRus/KeyboardGobloon
cd KeyboardGobloon
git switch dev
cargo build
target\debug\KeyboardGobloon.exe
```

Debug builds use their own window and instance names, so they run next to an installed copy. While it runs, the app
watches the keyboard and mouse system-wide and takes the Pause key. `KEYBOARD_GOBLOON_DEMO=1` opens the panel as a
normal window with a made-up app state and saves nothing, no app needed.

| Crate | What it does |
| --- | --- |
| `keyboard-gobloon` | The tray app (`KeyboardGobloon.exe`): runs the typing engine, loads the language packs |
| `keyboard-gobloon-settings` | The panel next to the tray icon (`KeyboardGobloonSettings.exe`, egui), open only while you use it |
| `keyboard-gobloon-voice` | Voice typing (`KeyboardGobloonVoice.exe`), started by its hotkey; under the GPL 3.0, as the speech recognizer in `vendor/tinyasr`, while the other crates are MIT and must not depend on it |
| `kbg-core` | Plain logic with tests: the typing engine and the layout detector, no Windows calls |
| `kbg-platform` | Every Windows call: keyboard hook, typing, layouts, tray, selection, clipboard, text recognition |
| `kbg-audio` | The microphone, for voice typing and the panel's microphone test |
| `kbg-settings` | The settings file and hotkeys |
| `kbg-pack-builder` | Builds language packs from word lists (a tool, not shipped) |

Before a pull request: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`. Commits are [Conventional Commits](https://www.conventionalcommits.org/) with the crate
as scope (`feat(kbg-core): …`): the release version is computed from them.
