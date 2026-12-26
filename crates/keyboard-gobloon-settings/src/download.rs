//! The language model's files, downloaded once when the user asks for them: llama.cpp's engine
//! from its GitHub release and the model from Hugging Face, each one exact version checked by
//! size and SHA-256. They live in `<data>\ai\`.
//!
//! A process of its own without a window does it (`KeyboardGobloonSettings.exe --get-model`), so
//! it goes on when the popup or the panel closes. Those follow it by the files' sizes
//! ([`Download`]). It downloads in pieces, tries again when the connection breaks, and goes on
//! later where it was left: paused, or the computer turned off. A `stop` file pauses it (the
//! installer writes one too), an `error` file says why it gave up.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// The command line flag.
pub const FLAG: &str = "--get-model";

struct Source {
    /// The file's name while it downloads; another version never goes on from it.
    part: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
}

/// llama.cpp for the processor and (Vulkan) any graphics card. Its folder carries the version, and
/// a number for what is taken from it.
const ENGINE: Source = Source {
    part: "engine-b13710-2.part",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b13710/llama-b13710-bin-win-vulkan-x64.zip",
    size: 31_191_983,
    sha256: "0fc304dd213c509effb10065311497023d1e708f69e0a7aee3a666812d4fd0e4",
};
const ENGINE_FOLDER: &str = "engine-b13710-2";
const ENGINE_EXE: &str = "llama-server.exe";
/// In a folder of its own: the engine loads every library next to it, and a bad graphics driver
/// must not stop who does not use the card.
const GPU_LIBRARY: &str = "ggml-vulkan.dll";
const GPU_FOLDER: &str = "gpu";

/// Gemma 4 E2B, picked by tools/prompt-eval.
const MODEL: Source = Source {
    part: "gemma-4-E2B-it-Q4_0.part",
    url: "https://huggingface.co/ggml-org/gemma-4-E2B-it-GGUF/resolve/2a8538c2e2d4687953a86c422c7c623cfd022880/gemma-4-E2B-it-Q4_0.gguf",
    size: 2_841_481_184,
    sha256: "8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52",
};
const MODEL_FILE: &str = "gemma-4-E2B-it-Q4_0.gguf";

/// Both downloads, in bytes.
pub const TOTAL: u64 = ENGINE.size + MODEL.size;
/// Kept free on the drive besides the files: the unpacked engine and some room for Windows.
const SPARE: u64 = 500_000_000;

/// Locked while a process downloads into this folder (another copy of the app has its own).
const LOCK: &str = "lock";
pub const STOP: &str = "stop";
const ERROR: &str = "error";
/// The [`ERROR`] the views word themselves.
const NO_SPACE: &str = "no space";

/// Bytes asked for at once.
const PIECE: u64 = 64 << 20;
/// The time for a piece. What came by then is kept, so a slow connection gets there too, and a
/// dead one is noticed.
const PIECE_TIME: Duration = Duration::from_secs(120);
/// Failures in a row, without a byte in between, until it gives up (about a minute).
const TRIES: u32 = 8;

pub fn folder(dir: &Path) -> PathBuf {
    dir.join("ai")
}

/// The engine's program.
pub fn engine(dir: &Path) -> PathBuf {
    folder(dir).join(ENGINE_FOLDER).join(ENGINE_EXE)
}

/// What the engine needs for the graphics card.
pub fn gpu_library(dir: &Path) -> PathBuf {
    folder(dir)
        .join(ENGINE_FOLDER)
        .join(GPU_FOLDER)
        .join(GPU_LIBRARY)
}

/// The model's file.
pub fn model(dir: &Path) -> PathBuf {
    folder(dir).join(MODEL_FILE)
}

/// Whether a process downloads into this folder.
fn running(dir: &Path) -> bool {
    locked(&folder(dir).join(LOCK))
}

/// Whether another process has claimed the lock file `path`.
pub fn locked(path: &Path) -> bool {
    File::open(path)
        .is_ok_and(|lock| matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

/// The lock file `path` for this process alone, while it is open.
pub fn claim(path: &Path) -> Option<File> {
    let lock = File::create(path).ok()?;
    // A view asking `locked` holds it for a moment too.
    for _ in 0..20 {
        if lock.try_lock().is_ok() {
            return Some(lock);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    None
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}

/// Bytes downloaded so far.
fn downloaded(dir: &Path) -> u64 {
    let have = |done: PathBuf, source: &Source| {
        if done.is_file() {
            source.size
        } else {
            size(&folder(dir).join(source.part)).min(source.size)
        }
    };
    have(engine(dir), &ENGINE) + have(model(dir), &MODEL)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NoSpace,
    Other(String),
}

/// Where the download stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Not started, paused or given up, with the bytes that are here already.
    Missing {
        have: u64,
        problem: Option<Problem>,
    },
    Running {
        have: u64,
    },
    /// All is here and being checked.
    Checking,
    Ready,
}

/// The state on the disk; `running`: a process downloads.
fn read(dir: &Path, running: bool) -> State {
    if engine(dir).is_file() && model(dir).is_file() {
        return State::Ready;
    }
    let have = downloaded(dir);
    if running {
        if have == TOTAL {
            State::Checking
        } else {
            State::Running { have }
        }
    } else {
        let problem = fs::read_to_string(folder(dir).join(ERROR))
            .ok()
            .map(|e| match e.as_str() {
                NO_SPACE => Problem::NoSpace,
                _ => Problem::Other(e),
            });
        State::Missing { have, problem }
    }
}

/// The download as the popup and the panel see it.
pub struct Download {
    dir: PathBuf,
    state: State,
    read: Instant,
    /// Asked for, its process may not be there yet.
    started: Option<Instant>,
}

impl Download {
    /// How often the disk is asked.
    pub const EVERY: Duration = Duration::from_millis(300);
    /// How long the process gets to start.
    const START: Duration = Duration::from_secs(3);

    pub fn new(dir: PathBuf) -> Self {
        Self {
            state: read(&dir, running(&dir)),
            dir,
            read: Instant::now(),
            started: None,
        }
    }

    pub fn state(&mut self) -> State {
        if self.read.elapsed() >= Self::EVERY {
            self.refresh();
        }
        self.state.clone()
    }

    fn refresh(&mut self) {
        let running = running(&self.dir);
        let starting = self.started.is_some_and(|at| at.elapsed() < Self::START);
        let failed = folder(&self.dir).join(ERROR).exists();
        if running || failed || !starting {
            self.started = None;
        }
        self.state = read(&self.dir, running || self.started.is_some());
        self.read = Instant::now();
    }

    /// Starts it, or goes on with it.
    pub fn start(&mut self) {
        let ai = folder(&self.dir);
        let _ = fs::remove_file(ai.join(STOP));
        let _ = fs::remove_file(ai.join(ERROR));
        let begun =
            std::env::current_exe().and_then(|exe| Command::new(exe).arg(FLAG).spawn().map(drop));
        match begun {
            Ok(()) => {
                self.started = Some(Instant::now());
                self.refresh();
            }
            Err(e) => {
                self.state = State::Missing {
                    have: downloaded(&self.dir),
                    problem: Some(Problem::Other(e.to_string())),
                };
            }
        }
    }

    /// What is here stays.
    pub fn pause(&mut self) {
        let _ = fs::write(folder(&self.dir).join(STOP), "");
        self.started = None;
    }

    /// Deletes everything downloaded.
    pub fn delete(&mut self) -> std::io::Result<()> {
        crate::host::release(&self.dir);
        let result = fs::remove_dir_all(folder(&self.dir));
        self.refresh();
        result
    }
}

/// The process of `--get-model`.
pub fn run() {
    let Some(dir) = kbg_settings::data_dir(kbg_platform::default_data_dir) else {
        return;
    };
    let ai = folder(dir);
    if fs::create_dir_all(&ai).is_err() {
        return;
    }
    let Some(_lock) = claim(&ai.join(LOCK)) else {
        return;
    };
    kbg_platform::mark_download();
    // Ends the process at any point; what is written so far stays good.
    let stop = ai.join(STOP);
    std::thread::spawn(move || {
        loop {
            if stop.exists() {
                std::process::exit(0);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    if let Err(e) = get_all(dir) {
        let _ = fs::write(ai.join(ERROR), e);
    }
}

fn get_all(dir: &Path) -> Result<(), String> {
    let ai = folder(dir);
    let left = TOTAL - downloaded(dir);
    if kbg_platform::free_space(&ai).is_some_and(|free| free < left + SPARE) {
        return Err(NO_SPACE.into());
    }
    if !engine(dir).is_file() {
        let zip = ai.join(ENGINE.part);
        get(&ENGINE, &zip)?;
        // Moved to its place only when it is whole.
        let new = ai.join("engine.new");
        let _ = fs::remove_dir_all(&new);
        unpack(&zip, &new)?;
        let place = ai.join(ENGINE_FOLDER);
        let _ = fs::remove_dir_all(&place);
        fs::rename(&new, &place).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&zip);
        remove_old_engines(&ai);
    }
    if !model(dir).is_file() {
        let part = ai.join(MODEL.part);
        get(&MODEL, &part)?;
        fs::rename(&part, model(dir)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Engines of earlier versions.
fn remove_old_engines(ai: &Path) {
    for entry in fs::read_dir(ai).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("engine-") && !name.starts_with(ENGINE_FOLDER) {
            let path = entry.path();
            let _ = fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path));
        }
    }
}

/// Downloads `source` to `part`, or the rest of it, and checks it.
fn get(source: &Source, part: &Path) -> Result<(), String> {
    let agent = crate::update::agent_for(PIECE_TIME);
    let piece = |from: u64, to: u64| -> Result<Box<dyn Read>, String> {
        let response = agent
            .get(source.url)
            .header("Range", format!("bytes={from}-{to}"))
            .call()
            .map_err(|e| e.to_string())?;
        // The whole file instead of the piece would be added at the wrong place.
        if response.status() != 206 {
            return Err(format!("unexpected answer {}", response.status()));
        }
        Ok(Box::new(response.into_body().into_reader()))
    };
    fetch(source.size, part, piece, |failures| {
        std::thread::sleep(Duration::from_secs(2 * u64::from(failures)));
    })?;
    if sha256(part).map_err(|e| e.to_string())? == source.sha256 {
        return Ok(());
    }
    let _ = fs::remove_file(part);
    Err("the file is damaged".into())
}

/// Adds pieces (`piece(first, last)`) to `part` until it has `size` bytes; `wait` between
/// failures in a row.
fn fetch(
    size: u64,
    part: &Path,
    mut piece: impl FnMut(u64, u64) -> Result<Box<dyn Read>, String>,
    mut wait: impl FnMut(u32),
) -> Result<(), String> {
    let mut out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(part)
        .map_err(|e| e.to_string())?;
    let mut have = out.metadata().map_err(|e| e.to_string())?.len();
    if have > size {
        out.set_len(0).map_err(|e| e.to_string())?;
        have = 0;
    }
    let mut buffer = vec![0u8; 256 << 10];
    let mut failures = 0;
    while have < size {
        let to = (have + PIECE).min(size);
        let failed = match piece(have, to - 1) {
            Err(e) => Some(e),
            // Never more than was asked for.
            Ok(body) => {
                let mut body = body.take(to - have);
                loop {
                    match body.read(&mut buffer) {
                        Ok(0) => break (have < to).then(|| "the connection was closed".into()),
                        Ok(n) => {
                            // A full disk: no use in trying again.
                            out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
                            have += n as u64;
                            failures = 0;
                        }
                        Err(e) => break Some(e.to_string()),
                    }
                }
            }
        };
        if let Some(e) = failed {
            failures += 1;
            if failures >= TRIES {
                return Err(e);
            }
            wait(failures);
        }
    }
    out.sync_all().map_err(|e| e.to_string())
}

fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buffer)? {
            0 => break,
            n => hash.update(&buffer[..n]),
        }
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The engine's archive has many programs; only the server, what it loads and the licenses are
/// taken.
fn needed(name: &str) -> bool {
    let library = name.ends_with(".dll") && name != "ggml-rpc.dll";
    let of_another = name.ends_with("-impl.dll") && name != "llama-server-impl.dll";
    name == ENGINE_EXE || name.starts_with("LICENSE") || (library && !of_another)
}

fn unpack(zip: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to.join(GPU_FOLDER)).map_err(|e| e.to_string())?;
    let file = File::open(zip).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        // Plain names only: nothing lands outside the folder.
        let name = entry.name().map_err(|e| e.to_string())?.to_string();
        if name.contains(['/', '\\', ':']) || !needed(&name) {
            continue;
        }
        let place = if name == GPU_LIBRARY {
            to.join(GPU_FOLDER).join(&name)
        } else {
            to.join(&name)
        };
        let mut out = File::create(place).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    if to.join(ENGINE_EXE).is_file() {
        Ok(())
    } else {
        Err(format!("no {ENGINE_EXE} in the archive"))
    }
}

/// `1.2` for 1 234 567 890 bytes.
pub fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e9)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kbg-download-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_broken_connection_goes_on_where_it_was() {
        let dir = temp("broken");
        let part = dir.join("part");
        let whole: Vec<u8> = (0..100_000u32).map(|i| i as u8).collect();
        fs::write(&part, &whole[..10]).unwrap();
        let mut asked = Vec::new();
        let mut calls = 0;
        fetch(
            whole.len() as u64,
            &part,
            |from, to| {
                asked.push(from);
                calls += 1;
                if calls % 2 == 0 {
                    return Err("no network".into());
                }
                // Only a part of what was asked for comes.
                let to = (to as usize + 1).min(from as usize + 40_000);
                Ok(Box::new(std::io::Cursor::new(
                    whole[from as usize..to].to_vec(),
                )))
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(fs::read(&part).unwrap(), whole);
        assert_eq!(asked, [10, 40_010, 40_010, 80_010, 80_010]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn it_gives_up_without_a_network_and_keeps_what_it_has() {
        let dir = temp("offline");
        let part = dir.join("part");
        fs::write(&part, "abc").unwrap();
        let mut waits = 0;
        let result = fetch(10, &part, |_, _| Err("offline".into()), |_| waits += 1);
        assert_eq!(result, Err("offline".into()));
        assert_eq!(waits, TRIES - 1);
        assert_eq!(fs::read(&part).unwrap(), b"abc");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_state_follows_the_files() {
        let dir = temp("state");
        let ai = folder(&dir);
        let missing = |have, problem| State::Missing { have, problem };
        assert_eq!(read(&dir, false), missing(0, None));
        fs::create_dir_all(ai.join(ENGINE_FOLDER)).unwrap();
        fs::write(engine(&dir), "").unwrap();
        fs::write(ai.join(MODEL.part), "12345").unwrap();
        let have = ENGINE.size + 5;
        assert_eq!(read(&dir, true), State::Running { have });
        assert_eq!(read(&dir, false), missing(have, None));
        fs::write(ai.join(ERROR), NO_SPACE).unwrap();
        assert_eq!(read(&dir, false), missing(have, Some(Problem::NoSpace)));
        fs::write(model(&dir), "").unwrap();
        assert_eq!(read(&dir, false), State::Ready);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn one_download_for_each_folder() {
        let (dir, other) = (temp("lock"), temp("lock-other"));
        assert!(!running(&dir));
        for d in [&dir, &other] {
            fs::create_dir_all(folder(d)).unwrap();
        }
        let lock = claim(&folder(&dir).join(LOCK)).unwrap();
        assert!(running(&dir));
        assert!(!running(&other));
        assert!(claim(&folder(&dir).join(LOCK)).is_none());
        drop(lock);
        assert!(!running(&dir));
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn only_the_server_is_unpacked() {
        for name in [
            "llama-server.exe",
            "llama-server-impl.dll",
            "llama.dll",
            "ggml-cpu-zen4.dll",
            "libomp.dll",
            "LICENSE-LLVM-OpenMP",
        ] {
            assert!(needed(name), "{name}");
        }
        for name in ["llama-cli.exe", "llama-cli-impl.dll", "ggml-rpc.dll"] {
            assert!(!needed(name), "{name}");
        }
    }

    #[test]
    fn older_engines_go() {
        let ai = temp("engines");
        for name in ["engine-b1", ENGINE_FOLDER] {
            fs::create_dir_all(ai.join(name)).unwrap();
        }
        fs::write(ai.join("engine-b1.part"), "").unwrap();
        fs::write(ai.join(MODEL_FILE), "").unwrap();
        remove_old_engines(&ai);
        assert!(ai.join(ENGINE_FOLDER).is_dir());
        assert!(ai.join(MODEL_FILE).is_file());
        assert_eq!(fs::read_dir(&ai).unwrap().count(), 2);
        fs::remove_dir_all(ai).unwrap();
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!(gigabytes(TOTAL), "2.9");
        assert_eq!(gigabytes(0), "0.0");
    }
}
