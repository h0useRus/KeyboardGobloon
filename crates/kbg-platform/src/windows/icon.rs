//! The tray icon: the current language as two letters or its country's flag, alone or on the
//! logo's keycap (green, or the accent colour the user picked) without face or ears (assets/icon/drafts/tray-en.svg, tray-flag-*.svg),
//! drawn at the size the taskbar wants.
//!
//! Shapes are drawn with anti-aliased edges straight into the pixels; the letters come from
//! GDI (grey-scale anti-aliased) as a coverage mask over the keycap.

use windows::Win32::Foundation::{RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
    DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FF_DONTCARE, FW_HEAVY,
    GetTextExtentPoint32W, HGDIOBJ, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};
use windows::core::w;

use super::flags::{self, Flag};

type Rgb = (u8, u8, u8);

const OUTLINE: Rgb = (0xff, 0xff, 0xff);
/// The Gobloon green key.
const GREEN: KeyColors = KeyColors {
    rim: (0x6f, 0x9a, 0x1c),
    face: (0x9a, 0xcd, 0x32),
    ink: INK,
};
const INK: Rgb = (0x1d, 0x2b, 0x05);
/// Letters without the key, on a dark and on a light taskbar.
const WHITE: Rgb = (0xff, 0xff, 0xff);
const BLACK: Rgb = (0x1a, 0x1a, 0x1a);

/// The keycap's colours.
#[derive(Clone, Copy, Debug, PartialEq)]
struct KeyColors {
    rim: Rgb,
    face: Rgb,
    /// The letters on it.
    ink: Rgb,
}

impl KeyColors {
    /// The key in the picked accent colour, its rim as much darker as the green's; the letters
    /// are white or a very dark shade of it, whichever reads better.
    fn of(accent: Option<[u8; 3]>) -> Self {
        let Some([r, g, b]) = accent else {
            return GREEN;
        };
        let face = (r, g, b);
        let shade = |k: f32| {
            let c = |v: u8| (f32::from(v) * k).round() as u8;
            (c(r), c(g), c(b))
        };
        let dark = shade(0.2);
        let ink = if contrast(face, dark) >= contrast(face, WHITE) {
            dark
        } else {
            WHITE
        };
        Self {
            rim: shade(0.74),
            face,
            ink,
        }
    }
}

/// The contrast of two colours as WCAG counts it, 1..21.
fn contrast(a: Rgb, b: Rgb) -> f32 {
    let light = |(r, g, b): Rgb| {
        let c = |v: u8| (f32::from(v) / 255.0).powf(2.2);
        0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b) + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// The drawing in the 200-unit box of tray-en.svg (its viewBox moved to the origin).
struct Shape {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
}

const OUTLINE_SHAPE: Shape = Shape {
    left: 3.0,
    top: 3.0,
    right: 197.0,
    bottom: 197.0,
    radius: 45.0,
};
const RIM_SHAPE: Shape = Shape {
    left: 8.0,
    top: 8.0,
    right: 192.0,
    bottom: 192.0,
    radius: 40.0,
};
const FACE_SHAPE: Shape = Shape {
    left: 20.0,
    top: 12.0,
    right: 180.0,
    bottom: 168.0,
    radius: 30.0,
};
/// The flag on the key, a thin margin of it all round.
const FLAG_SHAPE: Shape = Shape {
    left: 31.0,
    top: 44.0,
    right: 169.0,
    bottom: 136.0,
    radius: 9.0,
};
/// The flag without its thin dark border.
const FLAG_INSIDE: Shape = Shape {
    left: 34.0,
    top: 47.0,
    right: 166.0,
    bottom: 133.0,
    radius: 6.0,
};

impl Shape {
    /// How much of the pixel at (`x`, `y`) the rounded rectangle covers, 0..1, at `scale`
    /// pixels per unit.
    fn coverage(&self, x: f32, y: f32, scale: f32) -> f32 {
        let r = self.radius * scale;
        let cx = (self.left + self.right) / 2.0 * scale;
        let cy = (self.top + self.bottom) / 2.0 * scale;
        let hw = (self.right - self.left) / 2.0 * scale - r;
        let hh = (self.bottom - self.top) / 2.0 * scale - r;
        let qx = (x - cx).abs() - hw;
        let qy = (y - cy).abs() - hh;
        let outside = qx.max(0.0).hypot(qy.max(0.0));
        let distance = outside + qx.max(qy).min(0.0) - r;
        (0.5 - distance).clamp(0.0, 1.0)
    }
}

/// `color` over the premultiplied pixel `px` with `alpha` 0..1.
fn over(px: &mut [f32; 4], color: Rgb, alpha: f32) {
    let keep = 1.0 - alpha;
    px[0] = f32::from(color.2) / 255.0 * alpha + px[0] * keep;
    px[1] = f32::from(color.1) / 255.0 * alpha + px[1] * keep;
    px[2] = f32::from(color.0) / 255.0 * alpha + px[2] * keep;
    px[3] = alpha + px[3] * keep;
}

/// Coverage of `letters` drawn in white on black, centered on the keycap face (`key`) or as large
/// as the icon allows, as one byte per pixel (row by row).
fn letters_mask(letters: &str, size: i32, key: bool) -> Option<Vec<u8>> {
    let scale = size as f32 / 200.0;
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: size,
        // Negative: rows from the top.
        biHeight: -size,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let info = BITMAPINFO {
        bmiHeader: header,
        ..Default::default()
    };
    let text: Vec<u16> = letters.encode_utf16().collect();
    // SAFETY: GDI objects created here are selected out and deleted before returning; the bits
    // pointer stays valid while the DIB section lives.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            return None;
        };
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        let font = |height: f32| {
            CreateFontW(
                -height.round() as i32,
                0,
                0,
                0,
                FW_HEAVY.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                FF_DONTCARE.0 as u32,
                w!("Segoe UI"),
            )
        };
        // Two letters fill most of the face; the face is 160 units wide, 156 high.
        let height = if key { 100.0 } else { 150.0 } * scale;
        let mut used = font(height);
        let old_font = SelectObject(dc, HGDIOBJ(used.0));
        if !key {
            // Wide letters (`MK`) get smaller until they fit.
            let mut extent = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &text, &mut extent);
            if extent.cx > size {
                let fitting = font(height * size as f32 / extent.cx as f32);
                SelectObject(dc, HGDIOBJ(fitting.0));
                let _ = DeleteObject(HGDIOBJ(used.0));
                used = fitting;
            }
        }
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, windows::Win32::Foundation::COLORREF(0x00FF_FFFF));
        let mut rect = if key {
            RECT {
                left: (FACE_SHAPE.left * scale).floor() as i32,
                top: (FACE_SHAPE.top * scale).floor() as i32,
                right: (FACE_SHAPE.right * scale).ceil() as i32,
                bottom: (FACE_SHAPE.bottom * scale).ceil() as i32,
            }
        } else {
            RECT {
                left: 0,
                top: 0,
                right: size,
                bottom: size,
            }
        };
        let mut text = text;
        DrawTextW(
            dc,
            &mut text,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
        );
        let pixels = std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize);
        // Grey-scale text: every channel holds the coverage.
        let mask = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[0].max(p[1]).max(p[2]))
            .collect();
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(HGDIOBJ(used.0));
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        Some(mask)
    }
}

/// What the icon shows.
pub struct Look<'a> {
    pub letters: &'a str,
    /// Its flag instead of the letters, when there is one here.
    pub country: Option<&'a str>,
    /// On the key; else the letters or the flag alone, as large as the icon.
    pub key: bool,
    /// The key's colour; none = the Gobloon green.
    pub accent: Option<[u8; 3]>,
    /// False: grey and faded.
    pub enabled: bool,
    /// On a light taskbar.
    pub light: bool,
}

/// The flag alone: the icon's full width, its height a little over 2:3 so that it ends on whole
/// pixels above and below (blurred edges at 16 px look like a smaller flag).
fn full_flag(size: i32) -> (Shape, Shape) {
    let pixel = 200.0 / size as f32;
    let mut rows = (size * 2 + 2) / 3;
    rows += (size - rows) % 2;
    let top = (size - rows) as f32 / 2.0 * pixel;
    let shape = |inset: f32, radius: f32| Shape {
        left: inset,
        top: top + inset,
        right: 200.0 - inset,
        bottom: 200.0 - top - inset,
        radius,
    };
    let border = (pixel * 0.5).max(4.0);
    (shape(0.0, 16.0), shape(border, 16.0 - border))
}

/// The flag's colour in the pixel whose top left corner is (`x`, `y`): the average of a grid of
/// points, so stripes thinner than a pixel blend instead of flickering in and out.
fn flag_pixel(flag: &Flag, shape: &Shape, x: f32, y: f32, scale: f32) -> Rgb {
    const GRID: usize = 6;
    let width = shape.right - shape.left;
    let height = shape.bottom - shape.top;
    let mut sum = [0u32; 3];
    for i in 0..GRID * GRID {
        let at = |n: usize| (n as f32 + 0.5) / GRID as f32;
        let u = ((x + at(i % GRID)) / scale - shape.left) / width;
        let v = ((y + at(i / GRID)) / scale - shape.top) / height;
        // Points beside the flag take its edge's colour: the shape cuts them off.
        let (r, g, b) = flag.color(
            u.clamp(0.0, 0.999) * flags::WIDTH,
            v.clamp(0.0, 0.999) * flags::HEIGHT,
        );
        for (s, c) in sum.iter_mut().zip([r, g, b]) {
            *s += u32::from(c);
        }
    }
    let [r, g, b] = sum.map(|s| (s / (GRID * GRID) as u32) as u8);
    (r, g, b)
}

/// The icon's pixels (premultiplied BGRA), `size` square.
pub fn pixels(look: &Look, size: i32) -> Option<Vec<u8>> {
    let scale = size as f32 / 200.0;
    let flag = look.country.and_then(flags::find);
    let mask = match flag {
        Some(_) => Vec::new(),
        None => letters_mask(look.letters, size, look.key)?,
    };
    let (flag_shape, flag_inside) = if look.key {
        (FLAG_SHAPE, FLAG_INSIDE)
    } else {
        full_flag(size)
    };
    let colors = KeyColors::of(look.accent);
    let ink = match (look.key, look.light) {
        (true, _) => colors.ink,
        (false, true) => BLACK,
        (false, false) => WHITE,
    };
    let mut bgra = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut px = [0.0f32; 4];
            let mut room = 1.0;
            if look.key {
                over(&mut px, OUTLINE, OUTLINE_SHAPE.coverage(fx, fy, scale));
                over(&mut px, colors.rim, RIM_SHAPE.coverage(fx, fy, scale));
                room = FACE_SHAPE.coverage(fx, fy, scale);
                over(&mut px, colors.face, room);
            }
            if let Some(flag) = &flag {
                let shape = flag_shape.coverage(fx, fy, scale);
                if shape > 0.0 {
                    let color = flag_pixel(flag, &flag_shape, x as f32, y as f32, scale);
                    over(&mut px, color, shape);
                    let border = shape - flag_inside.coverage(fx, fy, scale);
                    over(&mut px, INK, border.max(0.0) * 0.35);
                }
            } else {
                let covered = f32::from(mask[(y * size + x) as usize]) / 255.0;
                over(&mut px, ink, covered * room);
            }
            if !look.enabled {
                // Grey, at 55%: off at a glance.
                let grey = 0.3 * px[2] + 0.59 * px[1] + 0.11 * px[0];
                px = [grey * 0.55, grey * 0.55, grey * 0.55, px[3] * 0.55];
            }
            bgra.extend(px.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8));
        }
    }
    Some(bgra)
}

/// The tray icon, `size` pixels square.
pub fn language_icon(look: &Look, size: i32) -> Option<HICON> {
    let bgra = pixels(look, size)?;
    // SAFETY: the bitmaps are created from our buffer and deleted after the icon copied them.
    unsafe {
        let color = CreateBitmap(size, size, 1, 32, Some(bgra.as_ptr().cast()));
        let blank = vec![0u8; (((size + 15) / 16) * 2 * size) as usize];
        let mono = CreateBitmap(size, size, 1, 1, Some(blank.as_ptr().cast()));
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mono,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mono.0));
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(country: Option<&str>, key: bool, light: bool, size: i32) -> Vec<u8> {
        let look = Look {
            letters: "EN",
            country,
            key,
            accent: None,
            enabled: true,
            light,
        };
        pixels(&look, size).unwrap()
    }

    #[test]
    fn the_key_takes_the_accent_with_readable_letters() {
        assert_eq!(KeyColors::of(None), GREEN);
        assert_eq!(KeyColors::of(Some([0, 0, 0])).ink, WHITE);
        assert_eq!(KeyColors::of(Some([0x10, 0x20, 0x80])).ink, WHITE);
        assert_eq!(KeyColors::of(Some([255, 255, 255])).ink, (51, 51, 51));
        for accent in [
            [0x2f, 0x8c, 0xcc],
            [0x87, 0x70, 0x40],
            [255, 220, 0],
            [128; 3],
        ] {
            let k = KeyColors::of(Some(accent));
            assert!(contrast(k.face, k.ink) > 3.0, "{accent:?}: {k:?}");
        }
    }

    #[test]
    fn letters_without_a_flag() {
        for key in [false, true] {
            let letters = draw(None, key, false, 16);
            assert_eq!(draw(Some("XX"), key, false, 16), letters);
            assert_ne!(draw(Some("AU"), key, false, 16), letters);
        }
    }

    #[test]
    fn a_flag_alone_fills_the_width_with_sharp_edges() {
        for size in [16, 20, 24, 32, 40] {
            let alpha: Vec<u8> = draw(Some("RU"), false, false, size)
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3])
                .collect();
            let n = size as usize;
            let middle = n / 2;
            assert_eq!((alpha[middle * n], alpha[middle * n + n - 1]), (255, 255));
            let column: Vec<u8> = (0..n).map(|y| alpha[y * n + middle]).collect();
            assert!(column.iter().all(|a| [0, 255].contains(a)), "{column:?}");
            let rows = column.iter().filter(|a| **a == 255).count();
            assert!(rows * 3 >= n * 2 && rows < n, "{rows} of {n}");
        }
    }

    #[test]
    fn letters_alone_follow_the_taskbar() {
        let brightest = |light| {
            draw(None, false, light, 32)
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[0])
                .max()
        };
        assert_eq!(brightest(false), Some(255));
        assert!(brightest(true) < Some(40));
        assert_eq!(draw(None, true, true, 32), draw(None, true, false, 32));
    }

    /// Every flag alone and on the key, at 16, 20 and 32 px, on a dark and a light taskbar:
    /// `cargo test -p kbg-platform flag_sheet -- --ignored`, then target/tray-flags.png.
    #[test]
    #[ignore = "writes a picture to look at"]
    fn flag_sheet() {
        let codes: Vec<String> = (b'A'..=b'Z')
            .flat_map(|a| (b'A'..=b'Z').map(move |b| String::from_utf8(vec![a, b]).unwrap()))
            .filter(|c| flags::find(c).is_some())
            .chain(["".into()])
            .collect();
        const COLUMNS: usize = 6;
        const CELL: (usize, usize) = (156, 38);
        let (width, height) = (CELL.0 * COLUMNS, CELL.1 * codes.len().div_ceil(COLUMNS) * 2);
        let mut sheet = vec![0u8; width * height * 3];
        for (i, px) in sheet.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            *px = [if i / width < height / 2 { 0x20 } else { 0xee }; 3];
        }
        for half in 0..2 {
            for (i, code) in codes.iter().enumerate() {
                let left = i % COLUMNS * CELL.0 + 4;
                let top = i / COLUMNS * CELL.1 + 4 + half * height / 2;
                let mut x0 = left;
                for (size, key) in [16usize, 20, 32]
                    .into_iter()
                    .flat_map(|s| [(s, false), (s, true)])
                {
                    let icon = draw(Some(code), key, half == 1, size as i32);
                    for (n, p) in icon.as_chunks::<4>().0.iter().enumerate() {
                        let at = ((top + n / size) * width + x0 + n % size) * 3;
                        for c in 0..3 {
                            let below = u32::from(sheet[at + c]) * (255 - u32::from(p[3])) / 255;
                            sheet[at + c] = (u32::from(p[2 - c]) + below).min(255) as u8;
                        }
                    }
                    x0 += size + 2;
                }
            }
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/tray-flags.png");
        let file = std::fs::File::create(path).unwrap();
        let mut png = png::Encoder::new(file, width as u32, height as u32);
        png.set_color(png::ColorType::Rgb);
        png.write_header()
            .unwrap()
            .write_image_data(&sheet)
            .unwrap();
    }
}
