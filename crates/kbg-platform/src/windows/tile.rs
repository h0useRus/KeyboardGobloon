//! A picture shown on screen for a moment, then faded out: the lock keys box and the language
//! mark. A layered window of the tray thread that never takes clicks or the focus; it is made at
//! its first use, and timers run only while it shows.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HDC,
    HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, HWND_TOPMOST, KillTimer,
    RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};
use windows::core::w;

const FADE_MS: u32 = 200;
const FADE_STEP_MS: u32 = 16;
const TIMER_HOLD: usize = 1;
const TIMER_FADE: usize = 2;

/// The window, once it was needed.
#[derive(Default)]
pub struct Tile(Option<HWND>);

impl Tile {
    /// Shows `picture` as [`Tile::show`] does, until something else is shown.
    pub fn keep(&mut self, picture: &Picture, x: i32, y: i32) {
        self.put(picture, x, y, None);
    }

    /// Shows `picture` with its top left corner at (`x`, `y`) for `hold_ms`, then fades it.
    pub fn show(&mut self, picture: &Picture, x: i32, y: i32, hold_ms: u32) {
        self.put(picture, x, y, Some(hold_ms));
    }

    fn put(&mut self, picture: &Picture, x: i32, y: i32, hold_ms: Option<u32>) {
        let Some(window) = self.0.or_else(create) else {
            return;
        };
        self.0 = Some(window);
        if !present(window, picture, x, y) {
            return;
        }
        // SAFETY: our own window and timers; showing it never activates it.
        unsafe {
            // The fade's current opacity, 0..255.
            SetWindowLongPtrW(window, GWLP_USERDATA, 255);
            let _ = KillTimer(Some(window), TIMER_FADE);
            let _ = KillTimer(Some(window), TIMER_HOLD);
            if let Some(ms) = hold_ms {
                let _ = SetTimer(Some(window), TIMER_HOLD, ms, None);
            }
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            // Above windows that went topmost after ours.
            let _ = SetWindowPos(
                window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

fn create() -> Option<HWND> {
    let class = w!("KeyboardGobloon.overlay");
    // SAFETY: a window class (registered again it only fails) and a popup window of this thread.
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class,
            w!("Keyboard Gobloon overlay"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: our own timers on our own window; default handling of every other message.
    unsafe {
        match (msg, wparam.0) {
            (WM_TIMER, TIMER_HOLD) => {
                let _ = KillTimer(Some(window), TIMER_HOLD);
                let _ = SetTimer(Some(window), TIMER_FADE, FADE_STEP_MS, None);
            }
            (WM_TIMER, TIMER_FADE) => {
                let step = (255 * FADE_STEP_MS / FADE_MS) as isize;
                let alpha = (GetWindowLongPtrW(window, GWLP_USERDATA) - step).max(0);
                SetWindowLongPtrW(window, GWLP_USERDATA, alpha);
                set_alpha(window, alpha as u8);
                if alpha == 0 {
                    let _ = KillTimer(Some(window), TIMER_FADE);
                    let _ = ShowWindow(window, SW_HIDE);
                }
            }
            _ => return DefWindowProcW(window, msg, wparam, lparam),
        }
    }
    LRESULT(0)
}

fn set_alpha(window: HWND, alpha: u8) {
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: only the opacity changes, the window keeps its picture.
    let _ = unsafe {
        UpdateLayeredWindow(
            window,
            None,
            None,
            None,
            None,
            None,
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    };
}

/// Premultiplied BGRA pixels, rows from the top.
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
}

/// Puts `picture` on the layered window at (`x`, `y`), fully opaque.
fn present(window: HWND, picture: &Picture, x: i32, y: i32) -> bool {
    // SAFETY: a memory DC with a DIB section holding a copy of the picture; every GDI object is
    // selected out and deleted before returning.
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let Some((bitmap, bits)) = dib(dc, picture.width, picture.height) else {
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            return false;
        };
        std::ptr::copy_nonoverlapping(picture.bgra.as_ptr(), bits, picture.bgra.len());
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let at = POINT { x, y };
        let size = SIZE {
            cx: picture.width,
            cy: picture.height,
        };
        let from = POINT::default();
        let done = UpdateLayeredWindow(
            window,
            Some(screen),
            Some(&at),
            Some(&size),
            Some(dc),
            Some(&from),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
        .is_ok();
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        done
    }
}

/// A 32-bit top-down DIB section selected nowhere yet, and its bits.
///
/// # Safety
/// `dc` must be a valid memory DC; the caller deletes the bitmap.
pub(super) unsafe fn dib(
    dc: HDC,
    width: i32,
    height: i32,
) -> Option<(windows::Win32::Graphics::Gdi::HBITMAP, *mut u8)> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: as the caller promises.
    let bitmap =
        unsafe { CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    Some((bitmap, bits.cast()))
}
