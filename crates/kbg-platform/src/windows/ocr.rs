//! The text in a picture, by Windows' own text recognition (Windows.Media.Ocr): nothing leaves
//! the computer. An engine reads one language (and English next to it), so every installed one
//! that could be meant is asked and the best reading is taken.

use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

/// Languages in letters of their own; the engines of all others read Latin ones.
const OWN_LETTERS: [&str; 9] = ["ru", "uk", "bg", "be", "ar", "el", "ja", "ko", "zh"];
/// This share of a reading in those letters makes it the right one. English read by the Russian
/// engine has some too (`уои`), Russian about computers has many Latin ones.
const SHARE: f32 = 0.3;
/// Lines lower than this (pixels) are read again at twice the size.
const SMALL: f32 = 18.0;
/// The engine finds nothing in a picture lower or narrower than about 40 pixels.
const LEAST: usize = 64;

/// Premultiplied BGRA rows from the top.
struct Bitmap {
    width: usize,
    height: usize,
    bgra: Vec<u8>,
}

/// The lines of text in a `width` x `height` picture (premultiplied BGRA rows from the top),
/// one per line.
pub fn recognize_text(width: u32, height: u32, bgra: &[u8]) -> Result<String, String> {
    // SAFETY: joins this thread to the multithreaded apartment; already joined is fine.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let max = OcrEngine::MaxImageDimension().map_err(|e| e.message())? as usize;
    let (width, height) = (width as usize, height as usize);
    if width > max || height > max {
        return Err(format!("the picture is larger than {max} pixels"));
    }
    if width == 0 || height == 0 || bgra.len() != width * height * 4 {
        return Err("no picture".into());
    }
    let picture = roomy(width, height, bgra);
    let reading = read(&picture)?;
    let small = reading.line_height > 0.0 && reading.line_height < SMALL || reading.text.is_empty();
    if small && picture.width * 2 <= max && picture.height * 2 <= max {
        let larger = read(&doubled(&picture))?;
        if !larger.text.is_empty() {
            return Ok(larger.text);
        }
    }
    Ok(reading.text)
}

#[derive(Default)]
struct Reading {
    text: String,
    /// Of an average line, in pixels.
    line_height: f32,
}

/// The best reading of `picture` by the installed engines.
fn read(picture: &Bitmap) -> Result<Reading, String> {
    let error = |e: windows::core::Error| e.message();
    let buffer = CryptographicBuffer::CreateFromByteArray(&picture.bgra).map_err(error)?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        picture.width as i32,
        picture.height as i32,
        BitmapAlphaMode::Premultiplied,
    )
    .map_err(error)?;
    let mut best: Option<(f32, Reading)> = None;
    for (own, engine) in engines().map_err(error)? {
        let reading = read_with(&engine, &bitmap).map_err(error)?;
        let share = if own { own_share(&reading.text) } else { SHARE };
        // The first of equals: engines come in the order of the user's languages.
        if share >= SHARE && best.as_ref().is_none_or(|(s, _)| share > *s) || best.is_none() {
            best = Some((share, reading));
        }
    }
    best.map(|(_, r)| r)
        .ok_or_else(|| "no language for text recognition is installed".into())
}

/// One engine for each script or language that could be meant, and whether it has letters of its
/// own. Of those for Latin letters only the user's first: they read each other's texts.
fn engines() -> windows::core::Result<Vec<(bool, OcrEngine)>> {
    let mut tags: Vec<String> = Vec::new();
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        tags.push(engine.RecognizerLanguage()?.LanguageTag()?.to_string());
    }
    for language in OcrEngine::AvailableRecognizerLanguages()? {
        tags.push(language.LanguageTag()?.to_string());
    }
    wanted(&tags)
        .into_iter()
        .map(|(own, tag)| {
            let language = Language::CreateLanguage(&tag.into())?;
            Ok((own, OcrEngine::TryCreateFromLanguage(&language)?))
        })
        .collect()
}

fn wanted(tags: &[String]) -> Vec<(bool, &str)> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for tag in tags {
        let main = tag.split('-').next().unwrap_or_default();
        let own = OWN_LETTERS.contains(&main);
        // Chinese has two scripts.
        let kind = match (own, main) {
            (true, "zh") => tag.as_str(),
            (true, _) => main,
            (false, _) => "latin",
        };
        if !seen.contains(&kind) {
            seen.push(kind);
            out.push((own, tag.as_str()));
        }
    }
    out
}

fn read_with(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> windows::core::Result<Reading> {
    let mut lines = Vec::new();
    let mut heights = 0.0;
    for line in engine.RecognizeAsync(bitmap)?.join()?.Lines()? {
        let mut height = 0.0f32;
        for word in line.Words()? {
            height = height.max(word.BoundingRect()?.Height);
        }
        heights += height;
        lines.push(line.Text()?.to_string());
    }
    Ok(Reading {
        line_height: heights / lines.len().max(1) as f32,
        text: lines.join("\n"),
    })
}

/// How many of the letters in `text` are not Latin.
fn own_share(text: &str) -> f32 {
    let letters = text.chars().filter(|c| c.is_alphabetic());
    let (mut own, mut all) = (0, 0);
    for c in letters {
        all += 1;
        own += usize::from(c >= '\u{370}');
    }
    own as f32 / all.max(1) as f32
}

/// The picture with a margin in the colour of its corner when it is too small to be read.
fn roomy(width: usize, height: usize, bgra: &[u8]) -> Bitmap {
    let (w, h) = (width.max(LEAST), height.max(LEAST));
    if (w, h) == (width, height) {
        return Bitmap {
            width,
            height,
            bgra: bgra.to_vec(),
        };
    }
    let mut out = bgra[..4].repeat(w * h);
    let (left, top) = ((w - width) / 2, (h - height) / 2);
    for (y, row) in bgra.chunks_exact(width * 4).enumerate() {
        let at = ((top + y) * w + left) * 4;
        out[at..at + row.len()].copy_from_slice(row);
    }
    Bitmap {
        width: w,
        height: h,
        bgra: out,
    }
}

/// Twice as large, with soft steps between the pixels.
fn doubled(picture: &Bitmap) -> Bitmap {
    let (w, h) = (picture.width, picture.height);
    let mut bgra = Vec::with_capacity(w * h * 16);
    // A new pixel is 3/4 of the nearest old one and 1/4 of the next, in both directions.
    let near = |i: usize, len: usize| {
        let next = if i.is_multiple_of(2) {
            (i / 2).saturating_sub(1)
        } else {
            (i / 2 + 1).min(len - 1)
        };
        (i / 2, next)
    };
    for y in 0..h * 2 {
        let (y0, y1) = near(y, h);
        for x in 0..w * 2 {
            let (x0, x1) = near(x, w);
            for c in 0..4 {
                let at = |x: usize, y: usize| u32::from(picture.bgra[(y * w + x) * 4 + c]);
                let sum = 9 * at(x0, y0) + 3 * at(x1, y0) + 3 * at(x0, y1) + at(x1, y1);
                bgra.push(((sum + 8) / 16) as u8);
            }
        }
    }
    Bitmap {
        width: w * 2,
        height: h * 2,
        bgra,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_engine_for_each_script() {
        let tags = ["en-GB", "en-US", "ru", "de-DE", "zh-Hans", "zh-Hant"].map(String::from);
        assert_eq!(
            wanted(&tags),
            [
                (false, "en-GB"),
                (true, "ru"),
                (true, "zh-Hans"),
                (true, "zh-Hant")
            ]
        );
    }

    #[test]
    fn the_share_tells_russian_from_english_read_as_russian() {
        // Real readings of the Russian engine.
        assert!(own_share("Could уои send the payment Ьу Friday, 15:30?") < SHARE);
        assert!(own_share("Обновите Windows и 0ffice до версии 24Н2.") > SHARE);
        assert_eq!(own_share("15 %"), 0.0);
    }

    #[test]
    fn small_pictures_get_a_margin_and_twice_the_size() {
        let small = roomy(2, 1, &[1, 2, 3, 255, 9, 9, 9, 255]);
        assert_eq!((small.width, small.height), (LEAST, LEAST));
        assert_eq!(small.bgra.len(), LEAST * LEAST * 4);
        assert_eq!(small.bgra[..4], [1, 2, 3, 255]);
        let large = doubled(&Bitmap {
            width: 2,
            height: 1,
            bgra: vec![0, 0, 0, 255, 100, 100, 100, 255],
        });
        assert_eq!((large.width, large.height), (4, 2));
        let row: Vec<u8> = large.bgra[..16].iter().step_by(4).copied().collect();
        assert_eq!(row, [0, 25, 75, 100]);
        assert!(large.bgra.iter().skip(3).step_by(4).all(|&a| a == 255));
    }

    /// Prints the text in the .png files of the folder `KEYBOARD_GOBLOON_PICTURES`.
    #[test]
    #[ignore = "needs pictures"]
    fn read_pictures() {
        let dir = std::env::var("KEYBOARD_GOBLOON_PICTURES").unwrap();
        for file in std::fs::read_dir(dir).unwrap().flatten() {
            let bytes = std::fs::read(file.path()).unwrap();
            let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
            decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
            let mut reader = decoder.read_info().unwrap();
            let mut px = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut px).unwrap();
            px.as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p.swap(0, 2));
            let text = recognize_text(info.width, info.height, &px);
            println!("{:?}\n{}", file.file_name(), text.unwrap_or_else(|e| e));
        }
    }
}
