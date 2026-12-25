//! Where words are not fixed by themselves: full-screen programs, remote desktops and virtual
//! machines, and the programs the user names. The hotkeys work everywhere.

use serde::{Deserialize, Serialize};

/// Programs that show another computer's screen: the keys go there, and what they type is
/// decided by the layout over there.
const REMOTE: [&str; 22] = [
    "anydesk.exe",
    "cdviewer.exe",
    "mstsc.exe",
    "msrdc.exe",
    "msrdcw.exe",
    "parsecd.exe",
    "qemu-system-x86_64.exe",
    "qemu-system-x86_64w.exe",
    "remote-viewer.exe",
    "rustdesk.exe",
    "teamviewer.exe",
    "tvnviewer.exe",
    "virtualbox.exe",
    "virtualboxvm.exe",
    "vmconnect.exe",
    "vmplayer.exe",
    "vmware.exe",
    "vmware-remotemks.exe",
    "vmware-view.exe",
    "vmware-vmx.exe",
    "vncviewer.exe",
    "wfica32.exe",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exclusions {
    /// Programs that fill the whole screen, such as games.
    pub full_screen: bool,
    /// Remote desktops and virtual machines.
    pub remote: bool,
    /// The user's own list: file names such as `Code.exe`, in any case.
    pub apps: Vec<String>,
}

impl Default for Exclusions {
    fn default() -> Self {
        Self {
            full_screen: true,
            remote: true,
            apps: Vec::new(),
        }
    }
}

impl Exclusions {
    /// Whether words stay as typed in the program `exe` (its file name; empty = unknown).
    pub fn covers(&self, exe: &str, full_screen: bool) -> bool {
        (self.full_screen && full_screen)
            || (self.remote && REMOTE.iter().any(|r| r.eq_ignore_ascii_case(exe)))
            || self.lists(exe)
    }

    /// Whether the user's own list has `exe`.
    pub fn lists(&self, exe: &str) -> bool {
        let exe = exe.to_lowercase();
        !exe.is_empty() && self.apps.iter().any(|a| a.trim().to_lowercase() == exe)
    }

    /// Values one by one, for a file with a broken one: that one keeps its default.
    pub(crate) fn from_table(table: &toml::Table) -> Self {
        let mut exclusions = Self::default();
        let field = |name: &str| table.get(name).cloned();
        if let Some(Ok(v)) = field("full_screen").map(toml::Value::try_into) {
            exclusions.full_screen = v;
        }
        if let Some(Ok(v)) = field("remote").map(toml::Value::try_into) {
            exclusions.remote = v;
        }
        if let Some(toml::Value::Array(apps)) = field("apps") {
            exclusions.apps = apps.into_iter().filter_map(|a| a.try_into().ok()).collect();
        }
        exclusions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    #[test]
    fn covers_by_name_kind_and_screen() {
        let mut e = Exclusions::default();
        assert!(!e.covers("notepad.exe", false));
        assert!(e.covers("notepad.exe", true));
        assert!(e.covers("MSTSC.EXE", false));
        e.full_screen = false;
        e.remote = false;
        assert!(!e.covers("notepad.exe", true));
        assert!(!e.covers("mstsc.exe", false));
        e.apps = vec!["Code.exe".into(), "Блокнот.exe".into()];
        assert!(e.covers("code.EXE", false));
        assert!(e.covers("БЛОКНОТ.exe", false));
        // An unknown program is not on any list, even one with an empty line.
        e.apps.push(String::new());
        assert!(!e.covers("", false));
    }

    #[test]
    fn saved_and_read_again() {
        let s = Settings {
            exclusions: Exclusions {
                full_screen: false,
                remote: true,
                apps: vec!["Code.exe".into()],
            },
            ..Default::default()
        };
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(Settings::parse(&text), s);
        assert_eq!(Settings::parse("").exclusions, Exclusions::default());
    }

    #[test]
    fn a_broken_value_loses_only_itself() {
        let e = Settings::parse(
            "[exclusions]\nfull_screen = 5\nremote = false\napps = [\"a.exe\", 7]\n",
        )
        .exclusions;
        assert!(e.full_screen);
        assert!(!e.remote);
        assert_eq!(e.apps, ["a.exe"]);
        // Kept when a value elsewhere is broken.
        let e = Settings::parse("theme = 5\n[exclusions]\napps = [\"a.exe\"]\n").exclusions;
        assert_eq!(e.apps, ["a.exe"]);
    }
}
