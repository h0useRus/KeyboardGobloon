//! Changing the selected text in any window: copy it with Ctrl+C, change it, type the result
//! over the selection, and put the clipboard's text back as it was. And pasting the clipboard as
//! plain text: only its text for one Ctrl+V, then everything it held back.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HGLOBAL, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Threading::{ReleaseMutex, WaitForSingleObject};

use std::os::windows::ffi::OsStrExt;

use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::core::{PCWSTR, w};

use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};

use super::inject;
use crate::{ClipboardImage, Pasted};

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
/// Window classes of terminals: Windows' console, Windows Terminal, mintty (Git Bash), PuTTY, ConEmu.
const TERMINALS: [&str; 5] = [
    "ConsoleWindowClass",
    "CASCADIA_HOSTING_WINDOW_CLASS",
    "mintty",
    "PuTTY",
    "VirtualConsoleClass",
];
/// In what VS Code adds to a copy made without a selection (the whole line).
const EMPTY_SELECTION: &str = "\"isFromEmptySelection\":true";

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

    fn set_text(&self, text: &str) -> bool {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: the clipboard is open; the memory is filled before it is handed over, and
        // belongs to the clipboard afterwards.
        unsafe {
            let _ = EmptyClipboard();
            let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) else {
                return false;
            };
            let ptr = GlobalLock(memory) as *mut u16;
            if ptr.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0))).is_err() {
                return false;
            }
        }
        self.keep_private();
        true
    }

    /// Keeps what we put there out of the clipboard history (Win+V) and its cloud sync: it is a
    /// copy of what was there, maybe a password whose program had asked for the same.
    fn keep_private(&self) {
        if let Some(format) = registered(w!("ExcludeClipboardContentFromMonitorProcessing")) {
            self.put(format, &0u32.to_le_bytes());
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
            let Some(bytes) = self.bytes(format) else {
                continue;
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
        // SAFETY: the clipboard is open.
        unsafe {
            let _ = EmptyClipboard();
        }
        for (format, bytes) in saved {
            self.put(*format, bytes);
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

/// Pastes the clipboard's text without its formatting ([`paste`] with its own text). Nothing
/// happens when the clipboard holds no text.
pub fn paste_plain() {
    paste(|| clipboard_text().map(Pasted::Text), false);
}

/// Puts `text` on the clipboard; false when another program holds it.
pub fn copy_text(text: &str) -> bool {
    Clipboard::open().is_some_and(|clipboard| clipboard.set_text(text))
}

/// The clipboard's text.
pub fn clipboard_text() -> Option<String> {
    Clipboard::open()?.text()
}

/// The clipboard's formatted text, as the `HTML Format` Windows programs share (a header with
/// offsets, then the page; UTF-8).
pub fn clipboard_html() -> Option<String> {
    let clipboard = Clipboard::open()?;
    let bytes = clipboard.bytes(registered(w!("HTML Format"))?)?;
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    Some(String::from_utf8_lossy(&bytes[..end]).into_owned())
}

/// The clipboard's picture: the PNG browsers and many programs put there, else the bitmap.
pub fn clipboard_image() -> Option<ClipboardImage> {
    let clipboard = Clipboard::open()?;
    if let Some(png) = registered(w!("PNG")).and_then(|f| clipboard.bytes(f)) {
        return Some(ClipboardImage::Png(png));
    }
    // CF_DIBV5, then CF_DIB (Windows makes each from the other).
    [17, 8]
        .into_iter()
        .find_map(|f| clipboard.bytes(f))
        .map(ClipboardImage::Dib)
}

/// A registered clipboard format's number.
fn registered(name: PCWSTR) -> Option<u32> {
    // SAFETY: a constant name.
    let format = unsafe { RegisterClipboardFormatW(name) };
    (format != 0).then_some(format)
}

/// Pastes what `content` makes into the window in front: the clipboard holds only it for one
/// Ctrl+V, then gets everything back, so the next Ctrl+V pastes as before (unless something new
/// was copied meanwhile). `content` runs once the previous paste (of this or another process) has
/// put the clipboard back, so a quick second paste never keeps the first one's content for good.
/// `wait`: return once the clipboard is back (a process about to exit); else all of it happens on
/// a short thread, not to hold up typing.
pub fn paste(content: impl FnOnce() -> Option<Pasted> + Send + 'static, wait: bool) {
    if wait {
        paste_now(content);
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("kbg-paste".into())
        .spawn(move || paste_now(content));
    if let Err(e) = spawned {
        log::warn!("paste thread not started: {e}");
    }
}

fn paste_now(content: impl FnOnce() -> Option<Pasted>) {
    // SAFETY: no arguments, returns a handle value only.
    let front = || unsafe { GetForegroundWindow() };
    let window = front();
    let _lock = PasteLock::take();
    let Some(content) = content() else { return };
    if front() != window {
        log::info!("another window came to the front: nothing pasted");
        return;
    }
    inject::release_modifiers();
    let saved = {
        let Some(clipboard) = Clipboard::open() else {
            return;
        };
        let saved = clipboard.save(MAX_SAVED);
        if saved.is_none() {
            log::info!("clipboard too large to keep: the pasted content stays on it");
        }
        match &content {
            Pasted::Text(text) => {
                clipboard.set_text(text);
            }
            Pasted::Files(files) => clipboard.set_files(files),
        }
        saved
    };
    // SAFETY: a plain counter.
    let ours = unsafe { GetClipboardSequenceNumber() };
    inject::paste();
    let Some(saved) = saved else { return };
    std::thread::sleep(PASTE_WAIT);
    // SAFETY: as above.
    if unsafe { GetClipboardSequenceNumber() } != ours {
        return;
    }
    if let Some(clipboard) = Clipboard::open() {
        clipboard.restore(&saved);
    }
}

/// One paste at a time across the app and the panel's `--paste` processes: held from reading the
/// clipboard until it is back.
struct PasteLock(HANDLE);

impl PasteLock {
    fn take() -> Option<Self> {
        // SAFETY: plain kernel object calls; the handle is closed on drop.
        unsafe {
            let (mutex, _) =
                super::instance::shared_mutex(w!("Local\\KeyboardGobloon.paste")).ok()?;
            // A paste that hangs longer than this is not waited for.
            let wait = WaitForSingleObject(mutex, 5000);
            if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
                Some(Self(mutex))
            } else {
                let _ = CloseHandle(mutex);
                None
            }
        }
    }
}

impl Drop for PasteLock {
    fn drop(&mut self) {
        // SAFETY: owned by this thread since `take`.
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

impl Clipboard {
    /// One format's data, when it is memory.
    fn bytes(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open; the memory is locked while it is copied.
        unsafe {
            IsClipboardFormatAvailable(format).ok()?;
            let handle = GetClipboardData(format).ok()?;
            let memory = HGLOBAL(handle.0);
            let size = GlobalSize(memory);
            let ptr = GlobalLock(memory) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    /// Files to paste into a folder (as Explorer copies them): CF_HDROP, copied not moved.
    fn set_files(&self, files: &[std::path::PathBuf]) {
        // DROPFILES: offset of the list, a point, two flags (the last: wide names).
        let mut block: Vec<u8> = Vec::new();
        block.extend(20u32.to_le_bytes());
        block.extend([0u8; 8]);
        block.extend(0u32.to_le_bytes());
        block.extend(1u32.to_le_bytes());
        for file in files {
            for unit in file.as_os_str().encode_wide().chain([0]) {
                block.extend(unit.to_le_bytes());
            }
        }
        block.extend([0u8, 0]);
        // SAFETY: the clipboard is open (see `put`).
        unsafe {
            let _ = EmptyClipboard();
        }
        self.put(15, &block);
        if let Some(effect) = registered(w!("Preferred DropEffect")) {
            // DROPEFFECT_COPY
            self.put(effect, &1u32.to_le_bytes());
        }
        self.keep_private();
    }

    /// Adds one format's data.
    fn put(&self, format: u32, bytes: &[u8]) {
        // SAFETY: the clipboard is open; the block is filled before it is handed over, and
        // belongs to the clipboard afterwards.
        unsafe {
            let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
                return;
            };
            let ptr = GlobalLock(memory) as *mut u8;
            if ptr.is_null() {
                return;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
            let _ = GlobalUnlock(memory);
            let _ = SetClipboardData(format, Some(HANDLE(memory.0)));
        }
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: we opened it.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Whether the window in front is a terminal.
fn terminal_in_front() -> bool {
    let mut class = [0u16; 128];
    // SAFETY: the buffer is as long as the slice says; no window gives no name.
    let len = unsafe { GetClassNameW(GetForegroundWindow(), &mut class) }.max(0) as usize;
    let class = String::from_utf16_lossy(class.get(..len).unwrap_or(&[]));
    TERMINALS.contains(&class.as_str())
}

/// Whether VS Code's data for a copy (UTF-16 text somewhere in it) says nothing was selected.
fn from_empty_selection(data: &[u8]) -> bool {
    let mark: Vec<u8> = EMPTY_SELECTION
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    data.windows(mark.len()).any(|part| part == mark)
}

impl Clipboard {
    /// The copied text is the line of the caret, which editors copy when nothing is selected (VS
    /// Code and Visual Studio say so): typed over nothing, it would be there twice.
    fn is_whole_line(&self) -> bool {
        let bytes = |name| registered(name).and_then(|f| self.bytes(f));
        bytes(w!("Chromium Web Custom MIME Data Format")).is_some_and(|b| from_empty_selection(&b))
            || registered(w!("VisualStudioEditorOperationsLineCutCopyClipboardTag"))
                // SAFETY: a plain query.
                .is_some_and(|f| unsafe { IsClipboardFormatAvailable(f) }.is_ok())
    }
}

/// Copies the selection, gives it to `change` and types the result over it (pastes it when it has
/// several lines). Nothing happens
/// when nothing is selected, or `change` returns `None`. The clipboard's text is restored; other
/// clipboard contents (a picture) are replaced by the copied selection.
pub fn transform(change: impl FnOnce(&str) -> Option<String>) {
    // A paste still putting the clipboard back would look like the copied selection.
    let _lock = PasteLock::take();
    inject::release_modifiers();
    let saved = Clipboard::open().map(|c| c.text());
    let Some(saved) = saved else { return };
    // SAFETY: a plain counter.
    let before = unsafe { GetClipboardSequenceNumber() };
    inject::copy(terminal_in_front());
    let start = Instant::now();
    // SAFETY: as above.
    while unsafe { GetClipboardSequenceNumber() } == before {
        if start.elapsed() > COPY_WAIT {
            // Nothing selected, or the window does not copy.
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // No text (files, a picture): nothing to type, but the clipboard still gets its text back.
    // Nor for a line copied without a selection.
    let selected = Clipboard::open()
        .filter(|c| !c.is_whole_line())
        .and_then(|c| c.text());
    if let Some(changed) = selected.as_deref().and_then(change) {
        if changed.contains('\n') {
            // Pasted: typed line breaks are Enter keys, which send a message in a chat.
            if let Some(clipboard) = Clipboard::open() {
                clipboard.set_text(&changed);
                drop(clipboard);
                // SAFETY: as above.
                let ours = unsafe { GetClipboardSequenceNumber() };
                inject::paste();
                std::thread::sleep(PASTE_WAIT);
                // SAFETY: as above.
                if unsafe { GetClipboardSequenceNumber() } != ours {
                    // Something new was copied meanwhile: it stays.
                    return;
                }
            }
        } else {
            inject::type_text(&changed);
        }
    }
    if let Some(clipboard) = Clipboard::open() {
        match &saved {
            Some(text) => {
                clipboard.set_text(text);
            }
            None => log::info!("clipboard held no text before: the copied selection stays on it"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_copied_without_a_selection_is_known() {
        let data = |json: &str| -> Vec<u8> {
            let text = format!("vscode-editor-data{json}");
            let units = text.encode_utf16().flat_map(u16::to_le_bytes);
            [1u8, 0, 0].into_iter().chain(units).collect()
        };
        assert!(from_empty_selection(&data(
            r#"{"version":1,"isFromEmptySelection":true,"mode":"rust"}"#
        )));
        assert!(!from_empty_selection(&data(
            r#"{"version":1,"isFromEmptySelection":false,"mode":"rust"}"#
        )));
        assert!(!from_empty_selection(&[]));
    }
}
