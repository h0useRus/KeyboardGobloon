//! One running copy per user: a second start finds the named mutex and exits. Its helper makes
//! mutexes that processes with and without administrator rights share.

use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::core::{PCWSTR, w};

/// Debug builds get their own name, so a development build runs next to an installed one.
/// The installer checks the release name (installer/KeyboardGobloon.iss, AppMutex).
const NAME: PCWSTR = if cfg!(debug_assertions) {
    w!("Local\\KeyboardGobloon.debug.instance")
} else {
    w!("Local\\KeyboardGobloon.instance")
};

/// The signed-in user and administrators, at normal rights: else what the app makes with
/// administrator rights is closed to the panel and the installer.
const SHARED: PCWSTR = w!("D:(A;;GA;;;IU)(A;;GA;;;BA)(A;;GA;;;SY)S:(ML;;NW;;;ME)");

/// The mutex `name` of this session, made or opened, and whether it was there.
pub(super) fn shared_mutex(name: PCWSTR) -> windows::core::Result<(HANDLE, bool)> {
    // SAFETY: the attributes live as long as the call.
    shared(|attributes| unsafe { CreateMutexW(Some(attributes), false, name) })
}

/// Calls `make` for a kernel object open to both levels of rights; also whether it was there.
pub(super) fn shared(
    make: impl FnOnce(&SECURITY_ATTRIBUTES) -> windows::core::Result<HANDLE>,
) -> windows::core::Result<(HANDLE, bool)> {
    let mut access = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the descriptor lives until the object is made, then it is freed; the last error is
    // read right after the call that sets it.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            SHARED,
            SDDL_REVISION_1,
            &mut access,
            None,
        )?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: access.0,
            bInheritHandle: false.into(),
        };
        let object = make(&attributes);
        let there = GetLastError() == ERROR_ALREADY_EXISTS;
        let _ = LocalFree(Some(HLOCAL(access.0)));
        object.map(|o| (o, there))
    }
}

/// The mutex [`claim`] holds.
static HELD: AtomicUsize = AtomicUsize::new(0);

/// True for the first instance; the mutex stays open for the life of the process, or until
/// [`release`].
pub fn claim() -> bool {
    match shared_mutex(NAME) {
        Ok((mutex, there)) => {
            if there {
                // SAFETY: owned here; open, it would look like a running app.
                let _ = unsafe { CloseHandle(mutex) };
            } else {
                HELD.store(mutex.0 as usize, Ordering::Relaxed);
            }
            !there
        }
        // Start anyway when the mutex fails, unless it is another one's.
        Err(e) => e.code() != ERROR_ACCESS_DENIED.to_hresult(),
    }
}

/// Whether a copy runs that holds the mutex. Unlike [`claim`] it never gets in the way of one that
/// is starting.
pub fn running() -> bool {
    // SAFETY: plain kernel object calls; the handle is closed.
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, NAME) } {
        Ok(mutex) => {
            // SAFETY: opened above.
            let _ = unsafe { CloseHandle(mutex) };
            true
        }
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

/// Lets another copy take over; [`claim`] again to go on.
pub fn release() {
    let mutex = HELD.swap(0, Ordering::Relaxed);
    if mutex != 0 {
        // SAFETY: the handle `claim` stored, taken once.
        let _ = unsafe { CloseHandle(HANDLE(mutex as _)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mutex_is_found_and_let_go() {
        let name = w!("Local\\KeyboardGobloon.test.shared");
        let (first, there) = shared_mutex(name).unwrap();
        assert!(!there);
        let (second, there) = shared_mutex(name).unwrap();
        assert!(there);
        // SAFETY: both are owned here.
        unsafe {
            CloseHandle(first).unwrap();
            CloseHandle(second).unwrap();
        }
        let (third, there) = shared_mutex(name).unwrap();
        assert!(!there);
        // SAFETY: owned here.
        unsafe { CloseHandle(third).unwrap() };
    }
}
