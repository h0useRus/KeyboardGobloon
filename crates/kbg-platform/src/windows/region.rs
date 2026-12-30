//! A part of the screen, picked by the user: every monitor freezes and darkens, a box drawn with
//! the mouse shows clear, and letting go gives its pixels. Esc, a right click or another program
//! coming to the front cancels. The picture is only ever in memory. And the short notice that
//! says what became of it, a [`Tile`] with text.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BeginPaint, BitBlt, CAPTUREBLT, CLIP_DEFAULT_PRECIS, CreateCompatibleDC,
    CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DeleteDC, DeleteObject, EndPaint,
    ExcludeClipRect, FW_NORMAL, FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, HBITMAP,
    HDC, HFONT, HGDIOBJ, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, ReleaseDC, RestoreDC, SRCCOPY, SaveDC, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
    GetForegroundWindow, GetMessageW, GetSystemMetrics, IDC_CROSS, KillTimer, LoadCursorW, MSG,
    PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, SetForegroundWindow,
    SetTimer, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_TIMER,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::overlay::{BACKGROUND, rounded};
use super::tile::{Picture, Tile, dib};
use super::{activate, cursor, front_window, work_area_at};
use crate::{ScreenPart, ScreenRect};

const CLASS: PCWSTR = w!("KeyboardGobloon.region");
/// Posted to end the message loop, with the box or without.
const WM_DONE: u32 = WM_APP + 1;
/// What is left of the light outside the box, of 256.
const DIM: u32 = 130;
/// A box smaller than this (pixels) was only a click.
const LEAST: i32 = 5;
/// The Gobloon green, as 0x00BBGGRR.
const FRAME: COLORREF = COLORREF(0x002c_c88c);
/// Of the notice and the hint, in points.
const TEXT: f32 = 15.0;
const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 10.0;
const RADIUS: f32 = 12.0;
const GAP: f32 = 8.0;
/// Between a [`Notice`] and the taskbar.
const BOTTOM: f32 = 48.0;
const NOTICE_MS: u32 = 1800;
/// The tile's fade and a little more.
const ESC_TIMER: usize = 1;
const ESC_EVERY_MS: u32 = 30;
const FADE_WAIT: Duration = Duration::from_millis(400);

/// A bitmap in memory with its own DC.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    width: i32,
    height: i32,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Option<Self> {
        // SAFETY: a memory DC and a DIB section, both freed on drop.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let Some((bitmap, bits)) = dib(dc, width, height) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, HGDIOBJ(bitmap.0));
            Some(Self {
                dc,
                bitmap,
                old,
                bits,
                width,
                height,
            })
        }
    }

    /// BGRA rows from the top.
    fn pixels(&mut self) -> &mut [u8] {
        let len = self.width as usize * self.height as usize * 4;
        // SAFETY: the DIB section's own memory, 4 bytes a pixel; GDI is done with it first.
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, len)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: our own objects, the bitmap selected out first.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Picking {
    clear: Canvas,
    dim: Canvas,
    from: Option<(i32, i32)>,
    /// In the window's pixels.
    area: RECT,
    /// Line width of the frame.
    line: i32,
}

thread_local! {
    static PICKING: RefCell<Option<Picking>> = const { RefCell::new(None) };
}

/// Lets the user draw a box on the frozen screens (`hint` says how) and returns what is in it;
/// `None` when they cancel. Blocks until then.
pub fn pick_screen_part(hint: &str) -> Option<ScreenPart> {
    // SAFETY: a process-wide setting before any window exists; a window looked for by its class.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // The hotkey again while the screens are frozen.
        if FindWindowW(CLASS, None).is_ok() {
            return None;
        }
    }
    // SAFETY: plain queries.
    let [x, y, w, h] = unsafe {
        [
            SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
            SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN,
        ]
        .map(|m| GetSystemMetrics(m))
    };
    let clear = capture(x, y, w, h)?;
    let (mx, my) = cursor();
    let (work, scale) = work_area_at(mx, my);
    let mut picking = Picking::new(clear, scale)?;
    if let Some(note) = text_picture(hint, scale, work.w) {
        let at_x = work.x - x + (work.w - note.width) / 2;
        let at_y = work.y - y + (4.0 * GAP * scale) as i32;
        stamp(&mut picking.dim, &note, at_x, at_y);
    }
    let before = front_window();
    PICKING.set(Some(picking));
    let picked = run(x, y, w, h, before);
    let mut picking = PICKING.take()?;
    if picked != Some(Ending::Picked) {
        return None;
    }
    let area = picking.area;
    let place = ScreenRect {
        x: x + area.left,
        y: y + area.top,
        w: area.right - area.left,
        h: area.bottom - area.top,
    };
    Some(ScreenPart {
        place,
        bgra: cut(&mut picking.clear, area),
    })
}

/// How the picking ended, as the `wparam` of [`WM_DONE`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ending {
    Picked,
    Cancelled,
    /// Another window came to the front.
    Left,
}

impl Ending {
    fn post(self, window: HWND) {
        // SAFETY: a message to our own window's queue.
        let _ = unsafe { PostMessageW(Some(window), WM_DONE, WPARAM(self as usize), LPARAM(0)) };
    }
}

/// The window over all screens and its message loop.
fn run(x: i32, y: i32, w: i32, h: i32, before: isize) -> Option<Ending> {
    // SAFETY: a window class and a popup of this thread, destroyed before returning.
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module.into(),
            hCursor: LoadCursorW(None, IDC_CROSS).ok()?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            w!("Keyboard Gobloon: screen"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(module.into()),
            None,
        )
        .ok()?;
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        if GetForegroundWindow() != window {
            // Windows kept the other program in front: Esc goes there, so it is looked for here
            // until a click brings this window to the front.
            SetTimer(Some(window), ESC_TIMER, ESC_EVERY_MS, None);
        }
        let mut msg = MSG::default();
        let mut ending = None;
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_DONE {
                ending = [Ending::Picked, Ending::Cancelled, Ending::Left]
                    .into_iter()
                    .find(|e| *e as usize == msg.wParam.0);
                break;
            }
            DispatchMessageW(&msg);
        }
        // Back to the program the user was in, while Windows lets this window choose; another one
        // that came to the front meanwhile stays there.
        if ending != Some(Ending::Left) {
            activate(before);
        }
        let _ = DestroyWindow(window);
        ending
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let at = || {
        (
            i32::from(lparam.0 as i16),
            i32::from((lparam.0 >> 16) as i16),
        )
    };
    // The state is never borrowed while a call may send this window a message.
    // SAFETY: our own window; default handling of every other message.
    unsafe {
        match msg {
            WM_LBUTTONDOWN => {
                SetCapture(window);
                PICKING.with_borrow_mut(|p| {
                    if let Some(p) = p {
                        p.from = Some(at());
                    }
                });
                redraw(window, at());
            }
            WM_MOUSEMOVE => redraw(window, at()),
            WM_LBUTTONUP => {
                redraw(window, at());
                let _ = ReleaseCapture();
                let large = PICKING.with_borrow_mut(|p| {
                    p.as_mut().is_some_and(|p| {
                        let drawn = p.from.take().is_some();
                        let (w, h) = (p.area.right - p.area.left, p.area.bottom - p.area.top);
                        drawn && w >= LEAST && h >= LEAST
                    })
                });
                if large {
                    Ending::Picked.post(window);
                }
            }
            // Alt+F4 too: the window goes only after the loop has ended.
            WM_RBUTTONUP | WM_CLOSE => Ending::Cancelled.post(window),
            WM_TIMER => {
                if GetForegroundWindow() == window {
                    let _ = KillTimer(Some(window), ESC_TIMER);
                } else if GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0 {
                    Ending::Cancelled.post(window);
                }
            }
            WM_DESTROY => PostQuitMessage(0),
            WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => Ending::Cancelled.post(window),
            WM_ACTIVATE if (wparam.0 & 0xffff) as u32 == WA_INACTIVE => Ending::Left.post(window),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut ps);
                PICKING.with_borrow(|p| {
                    if let Some(p) = p {
                        p.paint(dc, ps.rcPaint);
                    }
                });
                let _ = EndPaint(window, &ps);
            }
            _ => return DefWindowProcW(window, msg, wparam, lparam),
        }
    }
    LRESULT(0)
}

/// Draws the box to `to`, when one is being drawn.
fn redraw(window: HWND, to: (i32, i32)) {
    let changed = PICKING.with_borrow_mut(|p| p.as_mut()?.stretch(to));
    if let Some(changed) = changed {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(window), Some(&changed), false) };
    }
}

impl Picking {
    fn new(mut clear: Canvas, scale: f32) -> Option<Self> {
        let mut dim = Canvas::new(clear.width, clear.height)?;
        for (to, from) in dim.pixels().iter_mut().zip(clear.pixels()) {
            *to = (u32::from(*from) * DIM / 256) as u8;
        }
        Some(Self {
            clear,
            dim,
            from: None,
            area: RECT::default(),
            line: (2.0 * scale).round().max(1.0) as i32,
        })
    }

    /// The box now ends at `to`; returns what to paint again.
    fn stretch(&mut self, to: (i32, i32)) -> Option<RECT> {
        let from = self.from?;
        let old = self.area;
        let inside = |v: i32, most: i32| v.clamp(0, most);
        let (x0, x1) = (from.0.min(to.0), from.0.max(to.0));
        let (y0, y1) = (from.1.min(to.1), from.1.max(to.1));
        self.area = RECT {
            left: inside(x0, self.clear.width),
            top: inside(y0, self.clear.height),
            right: inside(x1, self.clear.width),
            bottom: inside(y1, self.clear.height),
        };
        let new = self.area;
        Some(RECT {
            left: old.left.min(new.left) - self.line,
            top: old.top.min(new.top) - self.line,
            right: old.right.max(new.right) + self.line,
            bottom: old.bottom.max(new.bottom) + self.line,
        })
    }

    /// The part `r` of the window: dark, the box clear with a frame around it.
    fn paint(&self, dc: HDC, r: RECT) {
        let b = self.area;
        let copy = |from: &Canvas, r: RECT| {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            // SAFETY: both DCs are valid while this runs.
            let _ = unsafe {
                BitBlt(
                    dc,
                    r.left,
                    r.top,
                    w,
                    h,
                    Some(from.dc),
                    r.left,
                    r.top,
                    SRCCOPY,
                )
            };
        };
        if b.right <= b.left || b.bottom <= b.top {
            copy(&self.dim, r);
            return;
        }
        let l = self.line;
        let frame = [
            RECT {
                left: b.left - l,
                top: b.top - l,
                right: b.right + l,
                bottom: b.top,
            },
            RECT {
                left: b.left - l,
                top: b.bottom,
                right: b.right + l,
                bottom: b.bottom + l,
            },
            RECT {
                left: b.left - l,
                top: b.top,
                right: b.left,
                bottom: b.bottom,
            },
            RECT {
                left: b.right,
                top: b.top,
                right: b.right + l,
                bottom: b.bottom,
            },
        ];
        copy(&self.clear, b);
        // SAFETY: a valid DC, its clipping put back; the brush is deleted.
        unsafe {
            let brush = CreateSolidBrush(FRAME);
            for side in &frame {
                FillRect(dc, side, brush);
            }
            let _ = DeleteObject(HGDIOBJ(brush.0));
            // What is painted already is left out, so nothing flickers.
            let saved = SaveDC(dc);
            ExcludeClipRect(dc, b.left - l, b.top - l, b.right + l, b.bottom + l);
            copy(&self.dim, r);
            let _ = RestoreDC(dc, saved);
        }
    }
}

/// What the screens show now.
fn capture(x: i32, y: i32, w: i32, h: i32) -> Option<Canvas> {
    let canvas = Canvas::new(w, h)?;
    // SAFETY: the screen's DC is released; the copy goes into our own bitmap of that size.
    unsafe {
        let screen = GetDC(None);
        let done = BitBlt(
            canvas.dc,
            0,
            0,
            w,
            h,
            Some(screen),
            x,
            y,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(None, screen);
        done.ok()?;
    }
    Some(canvas)
}

/// The pixels in `area`, opaque (a screen copy has no alpha).
fn cut(canvas: &mut Canvas, area: RECT) -> Vec<u8> {
    let stride = canvas.width as usize * 4;
    let (left, right) = (area.left as usize * 4, area.right as usize * 4);
    let mut out: Vec<u8> = canvas
        .pixels()
        .chunks_exact(stride)
        .skip(area.top as usize)
        .take((area.bottom - area.top) as usize)
        .flat_map(|row| &row[left..right])
        .copied()
        .collect();
    out.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    out
}

/// Puts `picture` on `canvas` with its top left corner at (`x`, `y`).
fn stamp(canvas: &mut Canvas, picture: &Picture, x: i32, y: i32) {
    let (w, h) = (canvas.width, canvas.height);
    let pixels = canvas.pixels();
    for (i, from) in picture.bgra.as_chunks::<4>().0.iter().enumerate() {
        let (px, py) = (x + i as i32 % picture.width, y + i as i32 / picture.width);
        if (0..w).contains(&px) && (0..h).contains(&py) {
            let to = &mut pixels[(py * w + px) as usize * 4..][..4];
            let keep = 255 - u32::from(from[3]);
            for (to, from) in to.iter_mut().zip(from) {
                *to = (u32::from(*from) + u32::from(*to) * keep / 255).min(255) as u8;
            }
        }
    }
}

/// Shows `text` for a moment under `near` (over it at the bottom of the screen). Blocks until it
/// is gone: this process has nothing else to do.
pub fn show_notice(text: &str, near: ScreenRect) {
    let (work, scale) = work_area_at(near.x + near.w / 2, near.y + near.h / 2);
    let Some(picture) = text_picture(text, scale, work.w) else {
        return;
    };
    let (x, y) = beside(
        near,
        work,
        (picture.width, picture.height),
        (GAP * scale) as i32,
    );
    let mut tile = Tile::default();
    tile.show(&picture, x, y, NOTICE_MS);
    pump(Duration::from_millis(NOTICE_MS.into()) + FADE_WAIT);
}

/// A line of text that stays at the bottom of the screen the user types on while something goes on.
/// Its thread calls [`Notice::wait`] in between, which keeps the window alive.
#[derive(Default)]
pub struct Notice(Tile);

impl Notice {
    /// Shows `text` until the next one.
    pub fn show(&mut self, text: &str) {
        self.put(text, None);
    }

    /// Shows `text` for a moment. Blocks until it is gone.
    pub fn finish(mut self, text: &str) {
        self.put(text, Some(NOTICE_MS));
        self.wait(Duration::from_millis(NOTICE_MS.into()) + FADE_WAIT);
    }

    fn put(&mut self, text: &str, hold_ms: Option<u32>) {
        let (work, scale) = typing_screen();
        let Some(picture) = text_picture(text, scale, work.w) else {
            return;
        };
        let x = work.x + (work.w - picture.width) / 2;
        let y = work.y + work.h - picture.height - (BOTTOM * scale) as i32;
        match hold_ms {
            Some(ms) => self.0.show(&picture, x, y, ms),
            None => self.0.keep(&picture, x, y),
        }
    }

    /// Waits this long, the window's messages handled meanwhile.
    pub fn wait(&self, time: Duration) {
        pump(time);
    }
}

/// The work area and scale of the screen with the window in front: the mouse may be on another one.
fn typing_screen() -> (ScreenRect, f32) {
    // First: it makes this process see real pixels.
    let at = cursor();
    let mouse = work_area_at(at.0, at.1);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain window and monitor queries; the struct has its size.
    let found = unsafe {
        let front = GetForegroundWindow();
        !front.is_invalid()
            && GetMonitorInfoW(
                MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST),
                &mut info,
            )
            .as_bool()
    };
    if !found {
        return mouse;
    }
    let r = info.rcMonitor;
    work_area_at((r.left + r.right) / 2, (r.top + r.bottom) / 2)
}

/// Handles this thread's window messages for `time`.
fn pump(time: Duration) {
    let end = Instant::now() + time;
    loop {
        let mut msg = MSG::default();
        // SAFETY: this thread's message queue (the tile's timers).
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        if Instant::now() >= end {
            return;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

/// Where something of `size` goes: centred under `near`, or over it, always inside `work`.
fn beside(near: ScreenRect, work: ScreenRect, size: (i32, i32), gap: i32) -> (i32, i32) {
    let x = near.x + (near.w - size.0) / 2;
    let x = x.min(work.x + work.w - size.0).max(work.x);
    let under = near.y + near.h + gap;
    let y = if under + size.1 <= work.y + work.h {
        under
    } else {
        (near.y - gap - size.1).max(work.y)
    };
    (x, y)
}

/// `text` on one line, white on the dark tile of the lock keys box, cut to `most` pixels.
fn text_picture(text: &str, scale: f32, most: i32) -> Option<Picture> {
    let (pad_x, pad_y) = ((PAD_X * scale) as i32, (PAD_Y * scale) as i32);
    let height = -(TEXT * scale).round() as i32;
    // SAFETY: a font deleted below; the text's length goes with it.
    unsafe {
        let font = CreateFontW(
            height,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let picture = draw_text(text, font, (pad_x, pad_y), RADIUS * scale, most);
        let _ = DeleteObject(HGDIOBJ(font.0));
        picture
    }
}

fn draw_text(
    text: &str,
    font: HFONT,
    (pad_x, pad_y): (i32, i32),
    radius: f32,
    most: i32,
) -> Option<Picture> {
    let text: Vec<u16> = text.encode_utf16().collect();
    let measure = Canvas::new(1, 1)?;
    let mut size = SIZE::default();
    // SAFETY: the font is valid for the caller; each DC gets its old font back.
    unsafe {
        let old = SelectObject(measure.dc, HGDIOBJ(font.0));
        let _ = GetTextExtentPoint32W(measure.dc, &text, &mut size);
        SelectObject(measure.dc, old);
    }
    let width = (size.cx + 2 * pad_x).min(most);
    let height = size.cy + 2 * pad_y;
    let mut canvas = Canvas::new(width, height)?;
    // SAFETY: as above.
    unsafe {
        let old = SelectObject(canvas.dc, HGDIOBJ(font.0));
        SetBkMode(canvas.dc, TRANSPARENT);
        SetTextColor(canvas.dc, COLORREF(0x00ff_ffff));
        let _ = TextOutW(canvas.dc, pad_x, pad_y, &text);
        SelectObject(canvas.dc, old);
    }
    // White on black: a pixel's light is how much of it the letters cover.
    let (w, h) = (width as f32, height as f32);
    let mut bgra = canvas.pixels().to_vec();
    for (i, px) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as i32 % width, i as i32 / width);
        let letter = f32::from(px[1]) / 255.0;
        let a = BACKGROUND.3 * rounded(x as f32 + 0.5, y as f32 + 0.5, w, h, radius);
        let over = |back: f32| ((letter + back * a * (1.0 - letter)) * 255.0).round() as u8;
        px.copy_from_slice(&[
            over(BACKGROUND.2),
            over(BACKGROUND.1),
            over(BACKGROUND.0),
            over(1.0),
        ]);
    }
    Some(Picture {
        width,
        height,
        bgra,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Picking {
        let mut clear = Canvas::new(900, 300).unwrap();
        for (i, px) in clear.pixels().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i % 900, i / 900);
            px.copy_from_slice(&[200, (y / 2) as u8 + 60, (x / 5) as u8 + 60, 0]);
        }
        Picking::new(clear, 1.0).unwrap()
    }

    /// The notice in target/notice.png.
    #[test]
    #[ignore = "writes a picture to look at"]
    fn notice_picture() {
        let text = "● Speak. Let go of Pause, or press it again, to finish";
        let picture = text_picture(text, 1.0, 3440).unwrap();
        let rgba: Vec<u8> = picture
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/notice.png");
        let file = std::fs::File::create(path).unwrap();
        let (width, height) = (picture.width as u32, picture.height as u32);
        let mut png = png::Encoder::new(file, width, height);
        png.set_color(png::ColorType::Rgba);
        let mut png = png.write_header().unwrap();
        png.write_image_data(&rgba).unwrap();
    }

    #[test]
    fn a_box_drawn_in_any_direction_gives_its_pixels() {
        let mut p = sample();
        assert!(p.stretch((5, 5)).is_none(), "no button down");
        p.from = Some((100, 80));
        let changed = p.stretch((40, 20)).unwrap();
        let area = p.area;
        assert_eq!(
            (area.left, area.top, area.right, area.bottom),
            (40, 20, 100, 80)
        );
        assert!(changed.left < 40 && changed.bottom > 80);
        let part = cut(&mut p.clear, area);
        assert_eq!(part.len(), 60 * 60 * 4);
        assert_eq!(part[..4], [200, 70, 68, 255]);
        // Past the edge of the screens.
        p.stretch((5000, -20));
        assert_eq!((p.area.top, p.area.right), (0, 900));
    }

    #[test]
    fn the_notice_stays_on_the_screen() {
        let work = ScreenRect {
            x: -1920,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let near = |x, y| ScreenRect {
            x,
            y,
            w: 100,
            h: 50,
        };
        assert_eq!(beside(near(-1000, 100), work, (300, 40), 8), (-1100, 158));
        assert_eq!(beside(near(-1900, 1000), work, (300, 40), 8), (-1920, 952));
    }

    /// Copies a little of the real screen, only to see that Windows gives it.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_screen_can_be_copied() {
        let mut c = capture(0, 0, 64, 64).unwrap();
        assert_eq!(c.pixels().len(), 64 * 64 * 4);
    }

    /// The frozen screen with a box, and the notice: a look at the drawing without a window.
    #[test]
    #[ignore = "writes target/screen-text.png to look at"]
    fn picture() {
        let mut p = sample();
        let hint = text_picture("Draw a box around the text. Esc cancels.", 1.0, 900).unwrap();
        stamp(&mut p.dim, &hint, 280, 20);
        p.from = Some((200, 100));
        p.stretch((520, 200));
        let mut out = Canvas::new(900, 300).unwrap();
        p.paint(
            out.dc,
            RECT {
                left: 0,
                top: 0,
                right: 900,
                bottom: 300,
            },
        );
        let notice = text_picture("Скопировано: Счёт за март ещё не оплачен…", 1.0, 900).unwrap();
        stamp(&mut out, &notice, 200, 220);
        let mut rgb = Vec::new();
        for px in out.pixels().as_chunks::<4>().0.iter() {
            rgb.extend([px[2], px[1], px[0]]);
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/screen-text.png");
        let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), 900, 300);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&rgb)
            .unwrap();
    }
}
