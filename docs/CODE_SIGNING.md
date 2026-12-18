# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org)

## What is signed

Final releases of Keyboard Gobloon published on the
[Releases page](https://github.com/h0useRus/KeyboardGobloon/releases):

- `KeyboardGobloon.exe` and `KeyboardGobloonSettings.exe` (in the installer and in the portable zip);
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
stored or sent: the log holds counts and events only. Links in the *About* tab open in the web browser
only when you click them.

Network access happens only when you press *Get pack* on a keyboard layout in the panel: it then
reads the list of language packs (`packs.json`) from this project's GitHub releases and downloads that
language's pack from there (and an *Update* button downloads a newer version).

No personal data, telemetry or usage statistics are collected or sent.
