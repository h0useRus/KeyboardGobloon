//! The user's keys for online services, in Windows' Credential Manager: encrypted for this user,
//! never in settings.gob or the log.

use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

fn target(name: &str) -> HSTRING {
    HSTRING::from(format!("KeyboardGobloon/{name}"))
}

/// Keeps `secret` under `name`, over the one that is there.
pub fn save(name: &str, secret: &str) -> Result<(), String> {
    let target = target(name);
    let mut bytes = secret.as_bytes().to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr().cast_mut()),
        CredentialBlobSize: bytes.len() as u32,
        CredentialBlob: bytes.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: the name and the bytes outlive the call, which only reads them.
    unsafe { CredWriteW(&credential, 0) }.map_err(|e| e.message())
}

pub fn load(name: &str) -> Option<String> {
    let target = target(name);
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: on success `found` is a credential of Windows', read here and then freed once.
    unsafe {
        CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let c = &*found;
        let bytes = if c.CredentialBlob.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
        };
        CredFree(found.cast_const().cast());
        String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
    }
}

pub fn delete(name: &str) {
    let target = target(name);
    // SAFETY: the name outlives the call. One that is not there is fine.
    let _ = unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_comes_back_and_goes() {
        let name = format!("test-{}", std::process::id());
        assert_eq!(load(&name), None);
        save(&name, "one").unwrap();
        save(&name, "ключ-2").unwrap();
        let read = load(&name);
        delete(&name);
        assert_eq!(read.as_deref(), Some("ключ-2"));
        assert_eq!(load(&name), None);
    }
}
