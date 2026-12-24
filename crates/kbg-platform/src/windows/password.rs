//! Whether the user is typing into a password box: words there are never fixed by themselves (the
//! dots would hide the change). Asked only when a word is about to be retyped, not for every key.

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Accessibility::{CUIAutomation8, IUIAutomation2};
use windows::Win32::UI::WindowsAndMessaging::{
    ES_PASSWORD, GUITHREADINFO, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowLongW, GetWindowThreadProcessId,
};

/// The longest wait for the program in front. After that the user has typed on, and retyping the
/// word would be wrong anyway.
const TIMEOUT_MS: u32 = 300;

/// Asks about the focused control; made, used and dropped on one thread.
pub struct PasswordFields {
    automation: Option<IUIAutomation2>,
    /// COM was started here and must be ended here.
    com: bool,
}

impl PasswordFields {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        // SAFETY: COM is started on this thread before its first use and ended in drop.
        unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let automation: Option<IUIAutomation2> =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok();
            match &automation {
                Some(a) => {
                    let _ = a.SetConnectionTimeout(TIMEOUT_MS);
                    let _ = a.SetTransactionTimeout(TIMEOUT_MS);
                }
                None => log::error!("UI Automation could not be started: words are not fixed"),
            }
            Self { automation, com }
        }
    }

    /// True in a password box, and when the program in front does not say: a word left wrong is
    /// better than a password changed unseen. Also when another window came to the front during
    /// the check: the word is not there.
    pub fn focused(&self) -> bool {
        // SAFETY: no arguments, returns a handle value only.
        let before = unsafe { GetForegroundWindow() };
        let password = self.ask();
        // SAFETY: as above.
        password || unsafe { GetForegroundWindow() } != before
    }

    fn ask(&self) -> bool {
        if password_edit() {
            return true;
        }
        let Some(automation) = &self.automation else {
            return true;
        };
        // SAFETY: calls on a live COM object, on the thread that made it.
        unsafe {
            match automation
                .GetFocusedElement()
                .and_then(|e| e.CurrentIsPassword())
            {
                Ok(password) => password.as_bool(),
                Err(e) => {
                    log::info!("the focused control is unknown: {}", e.code());
                    true
                }
            }
        }
    }
}

impl Drop for PasswordFields {
    fn drop(&mut self) {
        self.automation = None;
        if self.com {
            // SAFETY: pairs the CoInitializeEx in new, after the last COM object went.
            unsafe { CoUninitialize() };
        }
    }
}

/// A classic Windows edit box with the password style: known without asking the program.
fn password_edit() -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain queries; a window that closed meanwhile only fails them.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        if thread == 0 || GetGUIThreadInfo(thread, &mut info).is_err() {
            return false;
        }
        let mut class = [0u16; 128];
        let len = GetClassNameW(info.hwndFocus, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(class.get(..len).unwrap_or(&[]));
        // `Edit`, `RichEdit20W`, `WindowsForms10.EDIT.app...`: the style's bit means something
        // else in other classes.
        class.to_lowercase().contains("edit")
            && GetWindowLongW(info.hwndFocus, GWL_STYLE) & ES_PASSWORD != 0
    }
}
