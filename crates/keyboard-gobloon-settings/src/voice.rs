//! The speech models of voice typing (KeyboardGobloonVoice.exe), got and deleted on the Home tab: those
//! for the languages of the installed keyboard layouts. Downloaded only when the user clicks, from
//! tinyasr's repository at an exact version, checked by size and SHA-256. Also the microphone test:
//! its level while the switch is on, nothing is recorded.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;
use gob_i18n::I18n;
use kbg_audio::Capture;
use kbg_core::Layouts;
use kbg_settings::speech::{MODELS, Model};
use sha2::{Digest, Sha256};

struct Running {
    /// Bytes so far, of all models together.
    have: Arc<AtomicU64>,
    size: u64,
    done: Receiver<Result<(), String>>,
}

/// What the installed keyboard layouts have.
#[derive(Default)]
pub struct Languages {
    /// Names of those whose model is here...
    pub ready: Vec<String>,
    /// ...can be got...
    pub missing: Vec<String>,
    /// ...or does not exist.
    pub none: Vec<String>,
    /// The models to get.
    pub models: Vec<&'static Model>,
}

pub struct Voice {
    data: Option<PathBuf>,
    running: Option<Running>,
    /// The microphone test's switch.
    pub testing: bool,
    opening: Option<Receiver<Result<Capture, String>>>,
    microphone: Option<Capture>,
    /// The level as shown: it falls slowly.
    level: f32,
}

impl Voice {
    pub fn new(data: Option<PathBuf>) -> Self {
        Self {
            data,
            running: None,
            testing: false,
            opening: None,
            microphone: None,
            level: 0.0,
        }
    }

    /// The microphone test: opens the microphone (on a thread: some take seconds) or closes it, as
    /// the switch says. Its level (1.0 = cut off) once it is open, or why it did not open.
    pub fn test(&mut self, volume: u32, ctx: &egui::Context) -> Result<Option<f32>, String> {
        if !self.testing {
            self.stop_test();
            return Ok(None);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if let Some(microphone) = &self.microphone {
            if microphone.lost() {
                let name = microphone.name().to_string();
                self.stop_test();
                return Err(name);
            }
            microphone.set_volume(volume);
            self.level = microphone.level().max(self.level * 0.9);
            return Ok(Some(self.level));
        }
        let opening = self.opening.get_or_insert_with(|| {
            let (tx, opened) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(Capture::open(volume, |_| {}));
            });
            opened
        });
        match opening.try_recv() {
            Ok(Ok(microphone)) => {
                self.microphone = Some(microphone);
                self.opening = None;
            }
            Ok(Err(e)) => {
                self.stop_test();
                return Err(e);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.stop_test(),
        }
        Ok(None)
    }

    /// Closes the microphone.
    pub fn stop_test(&mut self) {
        self.testing = false;
        self.opening = None;
        self.microphone = None;
        self.level = 0.0;
    }

    pub fn languages(&self) -> Languages {
        let mut all = Languages::default();
        let Some(data) = &self.data else { return all };
        let mut seen = Vec::new();
        for layout in kbg_platform::SystemLayouts.installed() {
            let code = kbg_platform::language_letters(layout);
            if seen.contains(&code) {
                continue;
            }
            let name = kbg_platform::language_name(layout);
            match Model::of(&code) {
                None => all.none.push(name),
                Some(model) if model.path(data).is_file() => all.ready.push(name),
                Some(model) => {
                    all.missing.push(name);
                    if !all.models.contains(&model) {
                        all.models.push(model);
                    }
                }
            }
            seen.push(code);
        }
        all
    }

    pub fn downloading(&self) -> bool {
        self.running.is_some()
    }

    /// Bytes so far and in all, while a download runs.
    pub fn progress(&self) -> Option<(u64, u64)> {
        let running = self.running.as_ref()?;
        Some((running.have.load(Ordering::Relaxed), running.size))
    }

    pub fn get(&mut self, models: Vec<&'static Model>, ctx: &egui::Context) {
        let Some(data) = self.data.clone().filter(|_| self.running.is_none()) else {
            return;
        };
        let (tx, done) = channel();
        let have = Arc::new(AtomicU64::new(0));
        self.running = Some(Running {
            have: have.clone(),
            size: models.iter().map(|m| m.bytes).sum(),
            done,
        });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = models.iter().try_for_each(|m| download(m, &data, &have));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    /// A note when the download ended (every frame).
    pub fn poll(&mut self, i18n: &I18n) -> Option<String> {
        let result = self.running.as_ref()?.done.try_recv().ok()?;
        self.running = None;
        Some(match result {
            Ok(()) => i18n.tr("voice-downloaded"),
            Err(e) => i18n.trf("voice-download-failed", &[("error", e.into())]),
        })
    }

    /// Deletes every speech model.
    pub fn delete(&self) -> std::io::Result<()> {
        let Some(data) = &self.data else {
            return Ok(());
        };
        for path in MODELS.iter().map(|m| m.path(data)) {
            if path.is_file() {
                std::fs::remove_file(path)?;
            }
        }
        // Only when nothing else is in it.
        let _ = std::fs::remove_dir(data.join(kbg_settings::speech::FOLDER));
        Ok(())
    }
}

/// Gets `model` into the data folder: whole and checked, or not at all.
fn download(model: &Model, data: &Path, have: &AtomicU64) -> Result<(), String> {
    let response = crate::update::agent()
        .get(model.url())
        .call()
        .map_err(|e| e.to_string())?;
    // One byte more shows that it is another file.
    let body = response.into_body().into_reader().take(model.bytes + 1);
    unpack(model, body, data, have)
}

fn unpack(model: &Model, mut body: impl Read, data: &Path, have: &AtomicU64) -> Result<(), String> {
    let text = |e: std::io::Error| e.to_string();
    let mut packed = Vec::with_capacity(model.bytes as usize);
    let mut block = vec![0; 64 << 10];
    loop {
        let n = body.read(&mut block).map_err(text)?;
        if n == 0 {
            break;
        }
        packed.extend_from_slice(&block[..n]);
        have.fetch_add(n as u64, Ordering::Relaxed);
    }
    let sha256: String = Sha256::digest(&packed)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if packed.len() as u64 != model.bytes || sha256 != model.sha256 {
        return Err("the file is damaged".into());
    }
    let path = model.path(data);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(text)?;
    }
    // Renamed once it is whole.
    let part = path.with_extension("part");
    let written = std::fs::File::create(&part)
        .and_then(|mut file| {
            std::io::copy(&mut flate2::read::GzDecoder::new(&packed[..]), &mut file)?;
            // On the disk before the name says that it is whole.
            file.sync_all()
        })
        .and_then(|_| std::fs::rename(&part, &path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        e.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_file_is_kept() {
        // `echo -n model | gzip`
        let mut packed = Vec::new();
        let mut gz = flate2::read::GzEncoder::new(&b"model"[..], Default::default());
        gz.read_to_end(&mut packed).unwrap();
        let sha256: String = Sha256::digest(&packed)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let model = Model {
            languages: &["en"],
            name: "test",
            bytes: packed.len() as u64,
            sha256: sha256.leak(),
        };
        let dir = std::env::temp_dir().join(format!("kbg-speech-{}", std::process::id()));
        let have = AtomicU64::new(0);
        let mut wrong = packed.clone();
        wrong[12] ^= 1;
        assert!(unpack(&model, &wrong[..], &dir, &have).is_err());
        assert!(unpack(&model, &packed[1..], &dir, &have).is_err());
        assert!(!model.path(&dir).exists());
        have.store(0, Ordering::Relaxed);
        unpack(&model, &packed[..], &dir, &have).unwrap();
        assert_eq!(std::fs::read(model.path(&dir)).unwrap(), b"model");
        assert_eq!(have.into_inner(), model.bytes);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[ignore = "downloads 33 MB"]
    fn a_real_model_downloads() {
        let dir = std::env::temp_dir().join(format!("kbg-speech-real-{}", std::process::id()));
        let model = Model::of("en").unwrap();
        let have = AtomicU64::new(0);
        download(model, &dir, &have).unwrap();
        assert!(model.path(&dir).is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
