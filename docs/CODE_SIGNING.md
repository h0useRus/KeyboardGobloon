# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org)

## What is signed

Signing through SignPath is being set up: until it is, final releases are published unsigned and their release
notes say so. Once it works, these files are signed.

Final releases of Keyboard Gobloon published on the
[Releases page](https://github.com/h0useRus/KeyboardGobloon/releases):

- `KeyboardGobloon.exe`, `KeyboardGobloonSettings.exe` and `KeyboardGobloonVoice.exe` (in the installer and in the portable zip);
- the installer `KeyboardGobloon-<version>-setup.exe`.

Pre-release (alpha) builds are not signed. Language packs (`.lng` files) are data, not programs: they are not
signed; the panel checks each download against the size and SHA-256 listed in `packs.json`.

Every signed file is built from the source code in this repository by GitHub Actions
([release.yml](../.github/workflows/release.yml)) and submitted to SignPath from that workflow;
nothing is built or signed on a personal computer.

SignPath artifact configurations used by the workflow: [app](../.github/signpath/app.xml),
[installer](../.github/signpath/installer.xml).

## Team roles

- Committers and reviewers: [h0use](https://github.com/h0useRus)
- Approvers: [h0use](https://github.com/h0useRus)

Every signing request is approved manually by an approver.

## Privacy policy

This program will not transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it.

Keyboard Gobloon works on the local computer: it watches the keyboard to fix text typed in the wrong
layout, and stores its settings and log in `%APPDATA%\KeyboardGobloon`. What you type is never logged,
stored or sent: the log holds counts and events only. Only text you select and ask to have edited can go to
an online service, and only when you set one up (below). A word whose fix you take back, the last text you
transliterate, and each program's layout if you turn that on, are remembered in memory until the app exits, never on disk. Words and replacements you add yourself on the *Words* tab are
kept in the settings file. Links in the *About* tab open in the web browser
only when you click them. The paste actions read the clipboard only when you press their keys; the
ones that paste a file write it to `%TEMP%\KeyboardGobloon-paste`, and text in a picture is recognized
by Windows on the computer. *Copy the text in a part of the screen* takes a picture of the screens only when you
press its keys; it stays in memory until you have drawn the box, and is never saved or sent.

Voice typing opens the microphone only when you hold its keys (*Pause* for 3 seconds unless you change it) and
closes it when you let go or press them again, after 5 minutes at the latest; a notice on the screen says that it
listens. The panel opens it only while you have *Test the microphone* switched on, to show how loud it is; nothing is
kept. The sound stays in memory, is written down on this computer by a program of its own
(`KeyboardGobloonVoice.exe`), and is never saved or sent. The text goes into the text field in front, or to
the clipboard.

Network access happens only in five cases, the first two only to this project's GitHub releases:

- **Updates:** on start (when *Check for a new version on startup and install it* is on, the default)
  and when you press *Check for updates* in the *About* tab, it asks GitHub for the newest release of
  the chosen channel (releases only, or alpha builds too), and downloads and installs it when it is
  newer. Downloads are checked against the SHA-256 digest GitHub keeps for every release file.
- **Language packs:** when you press *Get pack* on a keyboard layout in the panel, it reads the list of
  language packs (`packs.json`) and downloads that language's pack (and *Update* a newer version).
- **The language model on this computer:** when you press *Download* for it, in the window where you choose the
  model, on the *Home* tab or in the window that fixes the selected text, it downloads the Gemma 4 model (2.8 GB) from huggingface.co and the program that runs it,
  llama.cpp, from that project's GitHub releases. Both are exact versions, checked against the SHA-256
  written in Keyboard Gobloon's source code. *Delete* on the *Home* tab, or uninstalling, removes them.
- **Speech models:** when you press *Download* under *Voice typing* on the *Home* tab, it downloads the models for
  your keyboard layouts' languages (about 33 MB each) from the GitHub repository of tinyasr, the speech recognizer.
  They are exact versions, checked against the SHA-256 in Keyboard Gobloon's source code. The bin next to them, or
  uninstalling, removes them.
- **A language model online:** only when you choose *Online, with your own key* and set up OpenAI, Claude,
  Gemini or an address of your own. Then the text you select and ask to have fixed, reworded or made into a
  prompt goes to that service, with your key and the instructions for the model, and so do a short test
  request and the request for its list of models. Nothing else is sent, and the window shows which service gets
  the text. What the service does with it is up to its own terms. Your key is kept in Windows' Credential
  Manager, not in the settings file; the bin next to it removes it. Uninstalling leaves a saved key there.

The language model on this computer runs while the window with the selected text is open, and 5 or 30 minutes
longer only when you choose *Keep loaded* on the *Home* tab. The text goes
to it through an address that only this computer can reach, protected by a key made anew each time, and is
not logged or stored.

The background app itself never connects anywhere: the panel's program does all of it, also the check on
start (`KeyboardGobloonSettings.exe --update`, without a window).

Administrator rights are used only when you turn on *Work in administrators' windows too* on the *General* tab.
Windows asks you, then a copy of `KeyboardGobloon.exe` goes to
`%ProgramFiles%\Keyboard Gobloon Administrator`, which only administrators can change, with a scheduled task
that starts it with these rights. It keeps its log there. Your settings, with your replacements, stay in your own
folder and apply in administrators' windows too. The panel, updates, downloads and the language model never
get the rights. Turning the switch off, or uninstalling, removes the copy and the task.

No personal data, telemetry or usage statistics are collected or sent.
