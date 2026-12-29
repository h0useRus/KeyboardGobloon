//! The Caps Lock / Num Lock overlay: for a moment after the key, a tile near a corner of the
//! screen with the key's icon (padlock closed = on, open = off), in Joystick Gobloon's overlay
//! style (dark, 80 % opaque, rounded), on a [`Tile`] of the tray thread. Drawn once per change into a
//! bitmap (no UI library).

use std::cell::RefCell;

use kbg_settings::Corner;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VK_NUMLOCK};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::tile::{Picture, Tile};

/// How long the box stays before it fades.
const HOLD_MS: u32 = 1500;

/// Sizes in pixels at 96 DPI: a 64 px icon on a tile.
const ICON: f32 = 64.0;
const PAD: f32 = 10.0;
const RADIUS: f32 = 12.0;
/// From the edges of the work area.
const MARGIN: f32 = 24.0;

/// Joystick Gobloon's overlay background (#1b1d22 at 80 %).
pub(super) const BACKGROUND: (f32, f32, f32, f32) = (27.0 / 255.0, 29.0 / 255.0, 34.0 / 255.0, 0.8);

const CAPS_ON: &[u8] = include_bytes!("../../../../assets/icon/lock/caps-on.png");
const CAPS_OFF: &[u8] = include_bytes!("../../../../assets/icon/lock/caps-off.png");
const NUM_ON: &[u8] = include_bytes!("../../../../assets/icon/lock/num-on.png");
const NUM_OFF: &[u8] = include_bytes!("../../../../assets/icon/lock/num-off.png");

struct Overlay {
    on: bool,
    corner: Corner,
    /// The lock states last seen: only a change shows the box.
    caps: bool,
    num: bool,
    tile: Tile,
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
}

fn locks() -> (bool, bool) {
    // SAFETY: plain key state queries.
    unsafe {
        (
            GetKeyState(i32::from(VK_CAPITAL.0)) & 1 != 0,
            GetKeyState(i32::from(VK_NUMLOCK.0)) & 1 != 0,
        )
    }
}

/// Turns the overlay on or off and where it shows. Call it on the tray thread.
pub fn configure(on: bool, corner: Corner) {
    let (caps, num) = locks();
    OVERLAY.with_borrow_mut(|o| match o {
        Some(o) => {
            o.on = on;
            o.corner = corner;
        }
        None => {
            *o = Some(Overlay {
                on,
                corner,
                caps,
                num,
                tile: Tile::default(),
            });
        }
    });
}

/// Caps Lock or Num Lock was released: shows the box when a state changed. Tray thread.
pub fn lock_key_released() {
    let (caps, num) = locks();
    let shown = OVERLAY.with_borrow_mut(|o| {
        let o = o.as_mut()?;
        let what = if caps != o.caps {
            Some((true, caps))
        } else if num != o.num {
            Some((false, num))
        } else {
            None
        };
        o.caps = caps;
        o.num = num;
        if !o.on {
            return None;
        }
        let (is_caps, on) = what?;
        Some((icon(is_caps, on), o.corner))
    });
    if let Some((icon, corner)) = shown {
        show(icon, corner);
    }
}

fn icon(caps: bool, on: bool) -> &'static [u8] {
    match (caps, on) {
        (true, true) => CAPS_ON,
        (true, false) => CAPS_OFF,
        (false, true) => NUM_ON,
        (false, false) => NUM_OFF,
    }
}

/// Shows the tile for the current Caps Lock state, as a sample (a corner picked in the panel).
pub fn preview() {
    let (caps, _) = locks();
    if let Some(corner) = OVERLAY.with_borrow(|o| o.as_ref().map(|o| o.corner)) {
        show(icon(true, caps), corner);
    }
}

/// Shows one state's tile, for checking the drawing (example `lock_overlay`).
#[doc(hidden)]
pub fn sample(caps: bool, on: bool, corner: Corner) {
    show(icon(caps, on), corner);
}

/// The work area and scale of the screen in front.
fn screen() -> (windows::Win32::Foundation::RECT, f32) {
    // SAFETY: plain queries.
    unsafe {
        let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (info.rcWork, dx as f32 / 96.0)
    }
}

fn show(icon: &[u8], corner: Corner) {
    let (work, scale) = screen();
    let Some(picture) = draw(icon, scale) else {
        return;
    };
    let margin = (MARGIN * scale).round() as i32;
    let (w, h) = (picture.width, picture.height);
    let (left, right) = (work.left + margin, work.right - margin - w);
    let (top, bottom) = (work.top + margin, work.bottom - margin - h);
    let center = work.left + (work.right - work.left - w) / 2;
    let (x, y) = match corner {
        Corner::TopLeft => (left, top),
        Corner::TopCenter => (center, top),
        Corner::TopRight => (right, top),
        Corner::BottomLeft => (left, bottom),
        Corner::BottomCenter => (center, bottom),
        Corner::BottomRight => (right, bottom),
    };
    OVERLAY.with_borrow_mut(|o| {
        if let Some(o) = o {
            o.tile.show(&picture, x, y, HOLD_MS);
        }
    });
}

/// The icon PNG as straight RGBA, scaled to `size` pixels square by averaging (box filter).
fn icon_pixels(png_bytes: &[u8], size: usize) -> Option<Vec<[f32; 4]>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let src = info.width as usize;
    let mut out = vec![[0.0f32; 4]; size * size];
    for (i, px) in out.iter_mut().enumerate() {
        let (ox, oy) = (i % size, i / size);
        let (x0, x1) = (ox * src / size, ((ox + 1) * src).div_ceil(size));
        let (y0, y1) = (oy * src / size, ((oy + 1) * src).div_ceil(size));
        let mut sum = [0.0f32; 4];
        for y in y0..y1 {
            for x in x0..x1 {
                let p = &buf[(y * src + x) * 4..][..4];
                let a = f32::from(p[3]) / 255.0;
                // Averaged premultiplied, so transparent pixels add no colour.
                sum[0] += f32::from(p[0]) / 255.0 * a;
                sum[1] += f32::from(p[1]) / 255.0 * a;
                sum[2] += f32::from(p[2]) / 255.0 * a;
                sum[3] += a;
            }
        }
        let n = ((x1 - x0) * (y1 - y0)).max(1) as f32;
        *px = sum.map(|v| v / n);
    }
    Some(out)
}

/// How much of the pixel (`x`, `y`) a rounded rectangle of `w` x `h` at the origin covers.
pub(super) fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let qx = (x - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (y - h / 2.0).abs() - (h / 2.0 - r);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let distance = outside + qx.max(qy).min(0.0) - r;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// The tile with the icon, at `scale` (1.0 = 96 DPI).
fn draw(icon: &[u8], scale: f32) -> Option<Picture> {
    let icon_size = (ICON * scale).round() as i32;
    let pad = (PAD * scale).round() as i32;
    let size = icon_size + 2 * pad;
    let icon = icon_pixels(icon, icon_size as usize)?;
    let (f, r) = (size as f32, RADIUS * scale);
    let mut bgra = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let a = BACKGROUND.3 * rounded(x as f32 + 0.5, y as f32 + 0.5, f, f, r);
            // Premultiplied red, green, blue, alpha.
            let mut px = [BACKGROUND.0 * a, BACKGROUND.1 * a, BACKGROUND.2 * a, a];
            let (ix, iy) = (x - pad, y - pad);
            if (0..icon_size).contains(&ix) && (0..icon_size).contains(&iy) {
                let p = icon[(iy * icon_size + ix) as usize];
                let keep = 1.0 - p[3];
                px = [
                    p[0] + px[0] * keep,
                    p[1] + px[1] * keep,
                    p[2] + px[2] * keep,
                    p[3] + px[3] * keep,
                ];
            }
            let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
            bgra.extend([byte(px[2]), byte(px[1]), byte(px[0]), byte(px[3])]);
        }
    }
    Some(Picture {
        width: size,
        height: size,
        bgra,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_decode_and_scale() {
        for png in [CAPS_ON, CAPS_OFF, NUM_ON, NUM_OFF] {
            let px = icon_pixels(png, 40).expect("an RGBA PNG");
            assert_eq!(px.len(), 40 * 40);
            assert!(px.iter().any(|p| p[3] > 0.9), "something opaque");
            assert!(px.iter().all(|p| p[0] <= p[3] + 1e-4), "premultiplied");
        }
    }

    #[test]
    fn rounded_corners_are_clear() {
        assert_eq!(rounded(0.5, 0.5, 100.0, 40.0, 8.0), 0.0);
        assert_eq!(rounded(50.0, 20.0, 100.0, 40.0, 8.0), 1.0);
    }
}
