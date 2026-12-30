# tinyasr, vendored

Speech recognition for keyboard-gobloon-voice, unmodified from https://github.com/dkaraush/tinyasr at commit
`8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0` (2026-12-28): `src/`, `Cargo.toml`, `README.md` and the
licenses. Ours are only this file, `rustfmt.toml` (keeps `cargo fmt --all` off these files) and the
`[lints.rust]` table at the end of `Cargo.toml`. Joystick Gobloon has the same copy.

A copy, because the repository carries every model in its history (about 2 GB for a cargo git
dependency).

It is under the GPL 3.0 or later: only `keyboard-gobloon-voice`, a program of its own under the same license,
may depend on it, never the MIT crates.

To update: copy the same files from a newer commit, then set `COMMIT` and the models' sizes and
SHA-256 in `crates/kbg-settings/src/speech.rs`.
