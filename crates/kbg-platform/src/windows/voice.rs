//! Voice typing between two processes: the hook starts and stops a recording, KeyboardGobloonVoice.exe
//! makes it. An event says stop; a mutex is there while the microphone is open.

use std::sync::OnceLock;

use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, OpenMutexW, ResetEvent, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
    WaitForSingleObject,
};
use windows::core::{PCWSTR, w};

use super::instance::{shared, shared_mutex};

/// Debug builds have their own, next to an installed copy.
const STOP: PCWSTR = if cfg!(test) {
    w!("Local\\KeyboardGobloon.test.voice-stop")
} else if cfg!(debug_assertions) {
    w!("Local\\KeyboardGobloon.debug.voice-stop")
} else {
    w!("Local\\KeyboardGobloon.voice-stop")
};
const RECORDING: PCWSTR = if cfg!(test) {
    w!("Local\\KeyboardGobloon.test.voice")
} else if cfg!(debug_assertions) {
    w!("Local\\KeyboardGobloon.debug.voice")
} else {
    w!("Local\\KeyboardGobloon.voice")
};

/// The stop event, open for the life of the process: set before the other process has it, it is
/// still set when that one looks. It stays set until [`prepare`].
fn stop_event() -> Option<HANDLE> {
    static EVENT: OnceLock<Option<usize>> = OnceLock::new();
    // SAFETY: the attributes live as long as the call.
    let make = || shared(|a| unsafe { CreateEventW(Some(a), true, false, STOP) });
    EVENT
        .get_or_init(|| make().ok().map(|(event, _)| event.0 as usize))
        .map(|event| HANDLE(event as _))
}

/// Before the recording process starts.
pub(super) fn prepare() {
    if let Some(event) = stop_event() {
        // SAFETY: our own event, never closed.
        let _ = unsafe { ResetEvent(event) };
    }
}

/// Ends the recording.
pub(super) fn stop() {
    if let Some(event) = stop_event() {
        // SAFETY: as above.
        let _ = unsafe { SetEvent(event) };
    }
}

/// Whether a process is recording.
pub(super) fn recording() -> bool {
    // SAFETY: plain kernel object calls; the handle is closed.
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, RECORDING) } {
        Ok(mutex) => {
            // SAFETY: opened above.
            let _ = unsafe { CloseHandle(mutex) };
            true
        }
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

/// The recording of this process, until dropped.
pub struct Recording(HANDLE);

impl Recording {
    /// `None` while another process records.
    pub fn start() -> Option<Self> {
        let (mutex, there) = shared_mutex(RECORDING).ok()?;
        let recording = Self(mutex);
        (!there).then_some(recording)
    }

    /// The user pressed the keys again, or let them go.
    pub fn stopped(&self) -> bool {
        // SAFETY: our own event, never closed.
        stop_event().is_none_or(|e| unsafe { WaitForSingleObject(e, 0) } == WAIT_OBJECT_0)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // SAFETY: opened in `start`.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The hotkeys and the recording are the process's: one test at a time uses them.
#[cfg(test)]
pub(super) fn alone() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_seen_and_stopped() {
        let _one = alone();
        prepare();
        assert!(!recording());
        let one = Recording::start().unwrap();
        assert!(recording());
        assert!(Recording::start().is_none(), "one at a time");
        assert!(!one.stopped());
        stop();
        assert!(one.stopped());
        drop(one);
        assert!(!recording());
        // The next one starts afresh.
        prepare();
        assert!(!Recording::start().unwrap().stopped());
    }
}
