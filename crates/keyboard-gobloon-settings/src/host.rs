//! The engine kept running between two uses, when the user wants that (`Settings::ai_keep`): a
//! process of its own without a window (`KeyboardGobloonSettings.exe --host-model`) holds it and
//! ends some minutes after the last window with a text closed. Without that setting the window
//! has the engine itself and nothing stays.
//!
//! Three files in `<data>\ai\`: `host` has the engine's port and key, `host.lock` is locked while
//! the process lives (a port left over from one that was killed may belong to another program by
//! now), and `use.lock` while a window needs it. A `stop` file ends it, as it pauses a download:
//! the installer writes it, and [`release`].

use std::fs::{self, File};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::download::{self, STOP};
use crate::engine::{Address, Engine};

/// The command line flag, then the minutes to stay, then `gpu` for the graphics card.
pub const FLAG: &str = "--host-model";
const GPU: &str = "gpu";

const FILE: &str = "host";
const LOCK: &str = "host.lock";
const USE: &str = "use.lock";
/// How long the process gets to start, and to end.
const PATIENCE: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(200);

/// The window's hold on the kept engine.
pub struct Hold {
    /// Locked until the window closes.
    _used: File,
    lock: std::path::PathBuf,
    started: Instant,
}

impl Hold {
    /// The process lives, or has not had the time to start.
    pub fn alive(&self) -> bool {
        self.started.elapsed() < PATIENCE || download::locked(&self.lock)
    }
}

/// The kept engine: the one that runs, or a new one.
pub fn hold(dir: &Path, minutes: u32, gpu: bool) -> Option<(Address, Hold)> {
    let ai = download::folder(dir);
    let used = File::create(ai.join(USE)).ok()?;
    // Waits for a process that is just ending; from here on it stays.
    used.lock_shared().ok()?;
    let lock = ai.join(LOCK);
    let running = download::locked(&lock)
        .then(|| fs::read_to_string(ai.join(FILE)).ok())
        .flatten()
        .and_then(|text| Address::parse(&text));
    let address = match running {
        Some(address) => address,
        None => {
            let _ = fs::remove_file(ai.join(STOP));
            let address = Address::new()?;
            fs::write(ai.join(FILE), address.to_text()).ok()?;
            let mut command = Command::new(std::env::current_exe().ok()?);
            command.arg(FLAG).arg(minutes.to_string());
            if gpu {
                command.arg(GPU);
            }
            command.spawn().ok()?;
            address
        }
    };
    let hold = Hold {
        _used: used,
        lock,
        started: Instant::now(),
    };
    Some((address, hold))
}

/// Ends the kept engine, if there is one: its settings changed, or its files are to be deleted.
pub fn release(dir: &Path) {
    let ai = download::folder(dir);
    let lock = ai.join(LOCK);
    if !download::locked(&lock) {
        return;
    }
    let _ = fs::write(ai.join(STOP), "");
    let start = Instant::now();
    while download::locked(&lock) && start.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(25));
    }
    let _ = fs::remove_file(ai.join(STOP));
}

/// The process of `--host-model`; `args` follow the flag.
pub fn run(args: &[String]) {
    let Some(dir) = kbg_settings::data_dir(kbg_platform::default_data_dir) else {
        return;
    };
    let keep = args.first().and_then(|m| m.parse().ok()).unwrap_or(0);
    let keep = Duration::from_secs(60 * keep);
    let gpu = args.get(1).is_some_and(|a| a == GPU);
    let ai = download::folder(dir);
    let Some(lock) = download::claim(&ai.join(LOCK)) else {
        return;
    };
    // The installer stops it as it does a download.
    kbg_platform::mark_download();
    let Some(address) = fs::read_to_string(ai.join(FILE))
        .ok()
        .and_then(|text| Address::parse(&text))
    else {
        return;
    };
    let Ok(used) = File::create(ai.join(USE)) else {
        return;
    };
    let Some(mut engine) = Engine::start(dir, &address, gpu) else {
        return;
    };
    let mut last = Instant::now();
    while engine.tend() && !ai.join(STOP).exists() {
        if used.try_lock().is_err() {
            last = Instant::now();
        } else if last.elapsed() >= keep {
            // Still locked: a window that opens now waits until all is gone, then starts anew.
            break;
        } else {
            let _ = used.unlock();
        }
        std::thread::sleep(STEP);
    }
    drop(engine);
    let _ = fs::remove_file(ai.join(FILE));
    drop(lock);
}
