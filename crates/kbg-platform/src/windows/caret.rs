//! Where the text cursor is on the screen. Programs tell it in three ways: the classic Windows
//! caret, the accessible caret (browsers, Electron), and UI Automation (Windows Terminal, new
//! Windows apps). It may take the program in front a while to answer: never asked on the tray's or
//! the hook's thread.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, CUIAutomation8, IAccessible, IUIAutomation2,
    IUIAutomationTextPattern2, IUIAutomationTextRange, IUIAutomationValuePattern,
    TextUnit_Character, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_TextPattern2Id, UIA_ValuePatternId,
};
use windows::Win32::UI::HiDpi::{
    GetWindowDpiAwarenessContext, LogicalToPhysicalPointForPerMonitorDPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, OBJID_CARET,
};
use windows::core::{BOOL, Interface};

/// The longest wait for UI Automation's answer.
const TIMEOUT_MS: u32 = 300;

/// The text cursor of the window in front, in physical pixels; `None` when the program does not
/// say. Call it on a thread of its own: it starts and ends COM there.
pub fn find() -> Option<RECT> {
    // SAFETY: plain queries; a window that closed meanwhile only fails them.
    let info = unsafe {
        // Its numbers are in the pixels of a program that Windows scales: read as that program
        // sees them ([`classic`] turns them into the screen's).
        let front = GetForegroundWindow();
        let own = SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(front));
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let thread = GetWindowThreadProcessId(front, None);
        let known = thread != 0 && GetGUIThreadInfo(thread, &mut info).is_ok();
        let caret = known.then(|| classic(&info)).flatten();
        if !own.is_invalid() {
            SetThreadDpiAwarenessContext(own);
        }
        if caret.is_some() {
            return caret;
        }
        known.then_some(info)
    }?;
    // SAFETY: COM is started on this thread before its first use and ended after its last object
    // went (both functions drop theirs).
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let found = accessible(info.hwndFocus).or_else(|| automation());
        if com {
            CoUninitialize();
        }
        found
    }
}

/// Whether typing goes into a text field of the window in front: its control says that its text can
/// be changed, or it shows a text cursor and does not say that it cannot. Call it on a thread of its
/// own, as [`find`].
pub fn takes_text() -> bool {
    // SAFETY: COM is started on this thread before its first use and ended after its last object
    // went.
    let changeable = unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let changeable = focused_changeable();
        if com {
            CoUninitialize();
        }
        changeable
    };
    changeable.unwrap_or_else(|| find().is_some())
}

/// Whether the focused control's text can be changed; `None` when it does not say.
///
/// # Safety
/// COM must be started on this thread.
unsafe fn focused_changeable() -> Option<bool> {
    // SAFETY: calls on live COM objects of this thread.
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = automation.SetConnectionTimeout(TIMEOUT_MS);
        let _ = automation.SetTransactionTimeout(TIMEOUT_MS);
        let focused = automation.GetFocusedElement().ok()?;
        let value: IUIAutomationValuePattern =
            focused.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        if value.CurrentIsReadOnly().ok()?.as_bool() {
            return Some(false);
        }
        // Other controls have a value too (a list's item, a link).
        let kind = focused.CurrentControlType().ok()?;
        [
            UIA_EditControlTypeId,
            UIA_DocumentControlTypeId,
            UIA_ComboBoxControlTypeId,
        ]
        .contains(&kind)
        .then_some(true)
    }
}

fn some(rect: RECT) -> Option<RECT> {
    (rect.bottom > rect.top).then_some(rect)
}

/// The classic caret, on a thread that sees the pixels as its window does.
fn classic(info: &GUITHREADINFO) -> Option<RECT> {
    let caret = some(info.rcCaret)?;
    let on_screen = |x, y| {
        let mut at = POINT { x, y };
        // SAFETY: each writes one POINT; the second changes nothing for a window that is not scaled.
        unsafe {
            if !ClientToScreen(info.hwndCaret, &mut at).as_bool() {
                return None;
            }
            let _ = LogicalToPhysicalPointForPerMonitorDPI(Some(info.hwndCaret), &mut at);
        }
        Some(at)
    };
    let top = on_screen(caret.left, caret.top)?;
    let bottom = on_screen(caret.right, caret.bottom)?;
    some(RECT {
        left: top.x,
        top: top.y,
        right: bottom.x,
        bottom: bottom.y,
    })
}

/// # Safety
/// COM must be started on this thread.
unsafe fn accessible(window: HWND) -> Option<RECT> {
    let mut object = std::ptr::null_mut();
    let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
    // SAFETY: the call gives an owned IAccessible or fails; the numbers outlive the second call.
    unsafe {
        AccessibleObjectFromWindow(window, OBJID_CARET.0 as u32, &IAccessible::IID, &mut object)
            .ok()?;
        if object.is_null() {
            return None;
        }
        // CHILDID_SELF
        IAccessible::from_raw(object)
            .accLocation(&mut x, &mut y, &mut w, &mut h, &VARIANT::from(0i32))
            .ok()?;
    }
    // A program without a caret there answers with zeros.
    some(RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    })
    .filter(|r| (r.left, r.top) != (0, 0))
}

/// # Safety
/// COM must be started on this thread.
unsafe fn automation() -> Option<RECT> {
    // SAFETY: calls on live COM objects of this thread.
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = automation.SetConnectionTimeout(TIMEOUT_MS);
        let _ = automation.SetTransactionTimeout(TIMEOUT_MS);
        let pattern: IUIAutomationTextPattern2 = automation
            .GetFocusedElement()
            .ok()?
            .GetCurrentPatternAs(UIA_TextPattern2Id)
            .ok()?;
        let mut active = BOOL::default();
        let range = pattern.GetCaretRange(&mut active).ok()?;
        let place = |range: &IUIAutomationTextRange| {
            let mut rects = std::ptr::null_mut();
            let array = range.GetBoundingRectangles().ok()?;
            let count = automation.SafeArrayToRectNativeArray(array, &mut rects);
            let _ = windows::Win32::System::Ole::SafeArrayDestroy(array);
            let first = (count.ok()? > 0 && !rects.is_null()).then(|| *rects);
            windows::Win32::System::Com::CoTaskMemFree(Some(rects.cast_const().cast()));
            first.and_then(some)
        };
        // An empty range has no rectangle in some programs: the character at the cursor has.
        place(&range).or_else(|| {
            range.ExpandToEnclosingUnit(TextUnit_Character).ok()?;
            place(&range)
        })
    }
}
