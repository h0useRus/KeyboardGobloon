//! The speech models for voice typing: which there are, where they come from and where they lie.
//! The panel downloads them, KeyboardGobloonVoice.exe reads them. The same models as Joystick
//! Gobloon's voice commands: tinyasr's, one file for several languages.

use std::path::{Path, PathBuf};

/// The commit of the vendored tinyasr (vendor/tinyasr/VENDORED.md): library and models change
/// together.
const COMMIT: &str = "8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0";
/// The models' folder in the data folder.
pub const FOLDER: &str = "voice";

/// A speech model to download.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// The languages voice typing uses it for (ISO 639-1).
    pub languages: &'static [&'static str],
    /// Its name in tinyasr's repository.
    pub name: &'static str,
    /// Download size in bytes.
    pub bytes: u64,
    /// Of the download.
    pub sha256: &'static str,
}

/// The models (sizes and SHA-256 of the files at [`COMMIT`]).
pub const MODELS: &[Model] = &[
    Model {
        languages: &["en", "ru", "uk"],
        name: "en-ru-uk",
        bytes: 33_400_935,
        sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
    },
    Model {
        languages: &["fr", "de"],
        name: "fr-de",
        bytes: 32_274_593,
        sha256: "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
    },
    Model {
        languages: &["es", "it", "pt"],
        name: "en-es-it-pt",
        bytes: 32_201_841,
        sha256: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
    },
    Model {
        languages: &["ko"],
        name: "ko",
        bytes: 37_771_646,
        sha256: "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0",
    },
    Model {
        languages: &["zh"],
        name: "zh",
        bytes: 37_248_441,
        sha256: "5c381dab6ed388ac485c957835e3fe0d67edaebf00c98163b0666dabab478eea",
    },
];

impl Model {
    /// The model of a language code (`en`, `RU`).
    pub fn of(language: &str) -> Option<&'static Self> {
        MODELS
            .iter()
            .find(|m| m.languages.iter().any(|l| l.eq_ignore_ascii_case(language)))
    }

    /// The download: the file compressed with gzip.
    pub fn url(&self) -> String {
        let name = self.name;
        format!("https://github.com/dkaraush/tinyasr/raw/{COMMIT}/models/{name}.tzf.gz")
    }

    /// Its file, unpacked, under the data folder `data`. A model of another [`COMMIT`] is another
    /// file: its reader may not know this one.
    pub fn path(&self, data: &Path) -> PathBuf {
        data.join(FOLDER)
            .join(format!("{}-{}.tzf", self.name, &COMMIT[..8]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_by_language() {
        assert_eq!(Model::of("RU").unwrap().name, "en-ru-uk");
        assert_eq!(Model::of("de").unwrap().name, "fr-de");
        assert_eq!(Model::of("pl"), None);
        let mut all: Vec<_> = MODELS.iter().flat_map(|m| m.languages).collect();
        let count = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), count, "one model for each language");
    }
}
