//! The language packs auto-switching uses, shown on the Home view's layout cards. English and
//! Russian come with the app (`packs\` next to it); the others download from the catalog of the
//! GitHub release `packs` into `packs\` in the data folder. The network is used only when a
//! card's Get pack button is clicked (the catalog then stays loaded and shows updates).
//! Downloads run on a thread and must match the catalog's size and SHA-256; then the running app
//! is told to load the packs again (it unpacks only languages with a Windows layout).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use gob_i18n::I18n;
use kbg_core::LayoutId;
use kbg_core::lng::{self, Archive};
use serde::Deserialize;
use sha2::{Digest, Sha256};

const CATALOG: &str =
    "https://github.com/h0useRus/KeyboardGobloon/releases/download/packs/packs.json";
/// Larger answers are not packs.
const MAX_SIZE: u64 = 64 << 20;

#[derive(Clone, Deserialize)]
pub struct Entry {
    code: String,
    name: String,
    version: u32,
    size: u64,
    sha256: String,
    url: String,
}

#[derive(Deserialize)]
struct Catalog {
    packs: Vec<Entry>,
}

enum Done {
    Catalog(Result<Vec<Entry>, String>),
    Download {
        code: String,
        name: String,
        result: Result<(), String>,
    },
}

pub struct Languages {
    data: Option<PathBuf>,
    /// `None` until a pack is asked for; then loading until the thread answers.
    catalog: Option<Option<Vec<Entry>>>,
    /// Languages asked for while the catalog loads: (code, name shown).
    wanted: Vec<(String, String)>,
    /// Codes being downloaded.
    busy: Vec<String>,
    archives: Vec<Archive>,
    tx: Sender<Done>,
    rx: Receiver<Done>,
}

fn agent() -> ureq::Agent {
    // Windows' own TLS and certificate store.
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .build()
        .into()
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    let mut response = agent().get(url).call().map_err(|e| e.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_SIZE)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

fn fetch_catalog() -> Result<Vec<Entry>, String> {
    let catalog: Catalog = serde_json::from_slice(&get(CATALOG)?).map_err(|e| e.to_string())?;
    Ok(catalog.packs)
}

/// Downloads `entry` to `<dir>\<code>.lng`: whole and checked, or not at all.
fn download(entry: &Entry, dir: &Path) -> Result<(), String> {
    let bytes = get(&entry.url)?;
    let sha256: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if bytes.len() as u64 != entry.size || sha256 != entry.sha256 {
        return Err("the file is damaged".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.{}", entry.code, lng::EXTENSION));
    let part = path.with_extension("part");
    std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
    // A pack that is not one this app reads never takes the place of a working one.
    lng::manifest(&part).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })?;
    std::fs::rename(&part, &path).map_err(|e| e.to_string())
}

impl Languages {
    pub fn new(data: Option<PathBuf>) -> Self {
        let (tx, rx) = channel();
        let mut languages = Self {
            data,
            catalog: None,
            wanted: Vec::new(),
            busy: Vec::new(),
            archives: Vec::new(),
            tx,
            rx,
        };
        languages.rescan();
        languages
    }

    fn rescan(&mut self) {
        self.archives = lng::archives(&lng::roots(self.data.as_deref()), |_, _| {});
    }

    fn downloads(&self) -> Option<PathBuf> {
        self.data.as_ref().map(|d| d.join(lng::FOLDER))
    }

    fn load_catalog(&mut self, ctx: &egui::Context) {
        self.catalog = Some(None);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Done::Catalog(fetch_catalog()));
            ctx.request_repaint();
        });
    }

    fn start_download(&mut self, entry: Entry, ctx: &egui::Context) {
        let Some(dir) = self.downloads() else { return };
        self.busy.push(entry.code.clone());
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = download(&entry, &dir);
            let _ = tx.send(Done::Download {
                code: entry.code,
                name: entry.name,
                result,
            });
            ctx.request_repaint();
        });
    }

    /// The pack that serves `layout` (auto-switching works for it).
    pub fn pack(&self, layout: LayoutId) -> Option<&Archive> {
        self.archives
            .iter()
            .find(|a| kbg_platform::layout_serves(layout, &a.manifest.layouts))
    }

    /// The pack was downloaded (not one that came with the app): it can be deleted.
    pub fn downloaded(&self, archive: &Archive) -> bool {
        self.downloads()
            .is_some_and(|dir| archive.path.starts_with(dir))
    }

    /// Packs can be downloaded (there is a data folder).
    pub fn can_download(&self) -> bool {
        self.downloads().is_some()
    }

    /// `code` is being downloaded, or its catalog entry looked up.
    pub fn busy(&self, code: &str) -> bool {
        self.busy.iter().any(|c| c == code)
            || (matches!(self.catalog, Some(None)) && self.wanted.iter().any(|(c, _)| c == code))
    }

    /// The catalog's pack for `archive` when it is newer (only once the catalog is loaded).
    pub fn update(&self, archive: &Archive) -> Option<&Entry> {
        self.entries()
            .iter()
            .find(|e| e.code == archive.manifest.code && e.version > archive.manifest.version)
    }

    fn entries(&self) -> &[Entry] {
        match &self.catalog {
            Some(Some(entries)) => entries,
            _ => &[],
        }
    }

    /// Downloads the pack of language `code` (ISO 639-1); `name` names it in notes. Loads the
    /// catalog first when it is not loaded yet. A note when there is no such pack.
    pub fn get(
        &mut self,
        code: &str,
        name: &str,
        i18n: &I18n,
        ctx: &egui::Context,
    ) -> Option<String> {
        match &self.catalog {
            Some(Some(_)) => {
                let Some(entry) = self.entries().iter().find(|e| e.code == code).cloned() else {
                    return Some(
                        i18n.trf("status-pack-none", &[("name", name.to_string().into())]),
                    );
                };
                self.start_download(entry, ctx);
            }
            Some(None) => self.wanted.push((code.into(), name.into())),
            _ => {
                self.wanted.push((code.into(), name.into()));
                self.load_catalog(ctx);
            }
        }
        None
    }

    /// Updates the pack of `layout` to the catalog's newer version.
    pub fn update_pack(&mut self, layout: LayoutId, ctx: &egui::Context) {
        if let Some(entry) = self.pack(layout).and_then(|p| self.update(p)).cloned() {
            self.start_download(entry, ctx);
        }
    }

    /// Deletes the downloaded pack of `layout`; a note for the footer.
    pub fn delete(&mut self, layout: LayoutId, i18n: &I18n) -> Option<String> {
        let archive = self.pack(layout).filter(|p| self.downloaded(p))?;
        let name = archive.manifest.name.clone();
        let note = match std::fs::remove_file(&archive.path) {
            Ok(()) => {
                // The app removes the unpacked folder when it loads the packs again.
                kbg_platform::notify_app();
                i18n.trf("status-pack-deleted", &[("name", name.into())])
            }
            Err(e) => e.to_string(),
        };
        self.rescan();
        Some(note)
    }

    /// Answers from the threads (every frame); a note when something finished.
    pub fn poll(&mut self, i18n: &I18n, ctx: &egui::Context) -> Option<String> {
        let mut note = None;
        while let Ok(done) = self.rx.try_recv() {
            match done {
                Done::Catalog(Err(e)) => {
                    // Asked again on the next click.
                    self.catalog = None;
                    self.wanted.clear();
                    note = Some(i18n.trf("status-catalog-failed", &[("error", e.into())]));
                }
                Done::Catalog(Ok(entries)) => {
                    self.catalog = Some(Some(entries));
                    for (code, name) in std::mem::take(&mut self.wanted) {
                        if let Some(n) = self.get(&code, &name, i18n, ctx) {
                            note = Some(n);
                        }
                    }
                }
                Done::Download { code, name, result } => {
                    self.busy.retain(|c| *c != code);
                    self.rescan();
                    note = Some(match result {
                        Ok(()) => {
                            kbg_platform::notify_app();
                            i18n.trf("status-pack-downloaded", &[("name", name.into())])
                        }
                        Err(e) => i18n.trf(
                            "status-pack-failed",
                            &[("name", name.into()), ("error", e.into())],
                        ),
                    });
                }
            }
        }
        note
    }
}
