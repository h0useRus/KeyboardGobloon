//! Technical log `KeyboardGobloon.log` next to the settings (`data_dir`). By default only errors
//! and crashes (panics) go there; `debug_log = true` in settings.gob adds events and timings.
//! With administrator rights it lies in the administrator copy's folder.
//! Debug builds log everything next to their exe (`target/debug`), never in the data folder.
//! The file is made at the first line written, so a normal run touches the disk not at all; the
//! previous run's log is kept as `KeyboardGobloon.old.log`. Messages are English, not translated,
//! and never contain typed text.

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use log::{Level, LevelFilter, Log, Metadata, Record};

/// The file, opened at the first line (`None` before, or when it could not be made).
struct FileLog(Mutex<Option<File>>);

impl Log for FileLog {
    fn enabled(&self, metadata: &Metadata) -> bool {
        // Our crates at the chosen level, libraries only when something is wrong.
        let target = metadata.target();
        let ours = target.starts_with("kbg_") || target.starts_with("KeyboardGobloon");
        metadata.level() <= log::max_level() && (ours || metadata.level() <= Level::Warn)
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} {}: {}\r\n",
            kbg_platform::local_time(),
            record.level(),
            record.target(),
            record.args()
        );
        // A panic while this thread holds the lock (opening the file) logs again from the panic
        // hook: a second lock() on the same thread would hang the process instead of ending it.
        thread_local!(static WRITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        if WRITING.replace(true) {
            return;
        }
        if let Ok(mut file) = self.0.lock() {
            if file.is_none() {
                *file = open();
            }
            if let Some(f) = file.as_mut() {
                let _ = f.write_all(line.as_bytes());
            }
        }
        WRITING.set(false);
    }

    fn flush(&self) {
        if let Ok(mut file) = self.0.lock()
            && let Some(f) = file.as_mut()
        {
            let _ = f.flush();
        }
    }
}

fn path() -> Option<PathBuf> {
    let dir = if cfg!(debug_assertions) {
        kbg_settings::home_dir()?.to_path_buf()
    } else if kbg_platform::AdminStep::asked().is_some() {
        kbg_platform::admin_folder()?
    } else if let Some(copy) = kbg_settings::admin_copy_dir() {
        // Not into a folder that any program could lead elsewhere.
        copy.to_path_buf()
    } else {
        crate::data_dir()?.to_path_buf()
    };
    Some(dir.join("KeyboardGobloon.log"))
}

/// Starts this run's log file, the last run's kept as `.old.log`.
fn open() -> Option<File> {
    let path = path()?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::rename(&path, path.with_extension("old.log"));
    let mut file = File::create(&path).ok()?;
    let _ = write!(
        file,
        "{} {} {}\r\n",
        kbg_platform::local_time(),
        crate::APP_NAME,
        crate::VERSION
    );
    Some(file)
}

/// Installs the logger (errors only) and writes panics to it before the process ends.
pub fn init() {
    if log::set_boxed_logger(Box::new(FileLog(Mutex::new(None)))).is_err() {
        return;
    }
    log::set_max_level(LevelFilter::Error);
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Only where: a panic's message can quote a string, which may be typed text.
        match info.location() {
            Some(at) => log::error!("crash at {}:{}", at.file(), at.line()),
            None => log::error!("crash"),
        }
        log::logger().flush();
        default_hook(info);
    }));
}

/// Errors only, or everything from our crates (settings `debug_log`, always in debug builds); again
/// on every reload.
pub fn set_debug(debug: bool) {
    log::set_max_level(if debug || cfg!(debug_assertions) {
        LevelFilter::Debug
    } else {
        LevelFilter::Error
    });
    log::info!("{} {} debug log on", crate::APP_NAME, crate::VERSION);
}
