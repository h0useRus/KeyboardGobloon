//! Changing the selected text in any window: copy it with Ctrl+C, change it, type the result
//! over the selection, and put the clipboard's text back as it was. And pasting the clipboard as
//! plain text: only its text for one Ctrl+V, then everything it held back.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;

use super::inject;

/// How long the window may take to put the selection on the clipboard.
const COPY_WAIT: Duration = Duration::from_millis(400);
/// How long the window may take to read the plain text after our Ctrl+V; then the clipboard
/// gets its formatting back.
const PASTE_WAIT: Duration = Duration::from_millis(700);
/// More than this on the clipboard (a large spreadsheet range) is not kept for later: only its
/// text stays.
const MAX_SAVED: usize = 32 << 20;
/// Formats whose data is a GDI handle, not memory (bitmaps, metafiles, palettes, owner
/// display): Windows makes the bitmap from CF_DIB again, the others are left out.
const HANDLE_FORMATS: [u32; 8] = [2, 3, 9, 14, 0x80, 0x82, 0x83, 0x8E];
/// OLE's own formats point into the program that copied: copied bytes would mean nothing.
const OLE_FORMATS: [&str; 2] = ["DataObject", "Ole Private Data"];

/// The clipboard, open for as long as this lives. Other programs may hold it a moment: tries a
/// few times.
struct Clipboard;

impl Clipboard {
    fn open() -> Option<Self> {
        for _ in 0..10 {
            // SAFETY: opening without an owner window is allowed; closed on drop.
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        log::warn!("clipboard busy: selection left alone");
        None
    }

    fn text(&self) -> Option<String> {
        // SAFETY: the clipboard is open; the handle's memory is locked while read and is a
        // null-terminated UTF-16 string for CF_UNICODETEXT.
        unsafe {
            IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT.0)).ok()?;
            let handle = GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()?;
            let memory = HGLOBAL(handle.0);
            let ptr = GlobalLock(memory) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(memory);
            Some(text)
        }
    }

    fn set_text(&self, text: &str) {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: the clipboard is open; the memory is filled before it is handed over, and
        // belongs to the clipboard afterwards.
        unsafe {
            let _ = EmptyClipboard();
            let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) else {
                return;
            };
            let ptr = GlobalLock(memory) as *mut u16;
            if ptr.is_null() {
                return;
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
            let _ = GlobalUnlock(memory);
            let _ = SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0)));
        }
    }
}

impl Clipboard {
    /// Every format's data, rendered; `None` when it is more than `limit` bytes.
    fn save(&self, limit: usize) -> Option<Vec<(u32, Vec<u8>)>> {
        let mut saved = Vec::new();
        let mut total = 0;
        let mut format = 0;
        loop {
            // SAFETY: the clipboard is open; formats are listed one after another.
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                break;
            }
            if HANDLE_FORMATS.contains(&format) || ole_format(format) {
                continue;
            }
            // SAFETY: the clipboard is open; the memory is locked while it is copied.
            let bytes = unsafe {
                let Ok(handle) = GetClipboardData(format) else {
                    continue;
                };
                let memory = HGLOBAL(handle.0);
                let size = GlobalSize(memory);
                let ptr = GlobalLock(memory) as *const u8;
                if ptr.is_null() {
                    continue;
                }
                let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
                let _ = GlobalUnlock(memory);
                bytes
            };
            total += bytes.len();
            if total > limit {
                return None;
            }
            saved.push((format, bytes));
        }
        Some(saved)
    }

    /// Puts `saved` back, all formats.
    fn restore(&self, saved: &[(u32, Vec<u8>)]) {
        // SAFETY: the clipboard is open; each block is filled before it is handed over, and
        // belongs to the clipboard afterwards.
        unsafe {
            let _ = EmptyClipboard();
            for (format, bytes) in saved {
                let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
                    continue;
                };
                let ptr = GlobalLock(memory) as *mut u8;
                if ptr.is_null() {
                    continue;
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
                let _ = GlobalUnlock(memory);
                let _ = SetClipboardData(*format, Some(HANDLE(memory.0)));
            }
        }
    }
}

/// A registered format of OLE's ([`OLE_FORMATS`]).
fn ole_format(format: u32) -> bool {
    let mut name = [0u16; 64];
    // SAFETY: the buffer is as long as the slice says; standard formats have no name.
    let len = unsafe { GetClipboardFormatNameW(format, &mut name) };
    len > 0 && {
        let name = String::from_utf16_lossy(&name[..len as usize]);
        OLE_FORMATS.contains(&name.as_str())
    }
}

/// Pastes the clipboard's text without its formatting: the clipboard holds only the text for one
/// Ctrl+V, then gets everything back, so the next Ctrl+V pastes as before (unless something
/// new was copied meanwhile). Nothing happens when the clipboard holds no text.
pub fn paste_plain() {
    inject::release_modifiers();
    let saved = {
        let Some(clipboard) = Clipboard::open() else {
            return;
        };
        let Some(text) = clipboard.text() else {
            return;
        };
        let saved = clipboard.save(MAX_SAVED);
        if saved.is_none() {
            log::info!("clipboard too large to keep: plain text stays on it");
        }
        clipboard.set_text(&text);
        saved
    };
    // SAFETY: a plain counter.
    let ours = unsafe { GetClipboardSequenceNumber() };
    inject::paste();
    let Some(saved) = saved else { return };
    // Waiting here would hold up typing: the clipboard comes back from a short thread.
    let restore = move || {
        std::thread::sleep(PASTE_WAIT);
        // SAFETY: as above.
        if unsafe { GetClipboardSequenceNumber() } != ours {
            return;
        }
        if let Some(clipboard) = Clipboard::open() {
            clipboard.restore(&saved);
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("kbg-paste".into())
        .spawn(restore)
    {
        log::warn!("clipboard not restored: {e}");
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: we opened it.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Copies the selection, gives it to `change` and types the result over it. Nothing happens
/// when nothing is selected, or `change` returns `None`. The clipboard's text is restored; other
/// clipboard contents (a picture) are replaced by the copied selection.
pub fn transform(change: impl FnOnce(&str) -> Option<String>) {
    inject::release_modifiers();
    let saved = Clipboard::open().map(|c| c.text());
    let Some(saved) = saved else { return };
    // SAFETY: a plain counter.
    let before = unsafe { GetClipboardSequenceNumber() };
    inject::copy();
    let start = Instant::now();
    // SAFETY: as above.
    while unsafe { GetClipboardSequenceNumber() } == before {
        if start.elapsed() > COPY_WAIT {
            // Nothing selected, or the window does not copy.
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let Some(selected) = Clipboard::open().and_then(|c| c.text()) else {
        return;
    };
    if let Some(changed) = change(&selected) {
        inject::type_text(&changed);
    }
    if let Some(clipboard) = Clipboard::open() {
        match &saved {
            Some(text) => clipboard.set_text(text),
            None => log::info!("clipboard held no text before: the copied selection stays on it"),
        }
    }
}
