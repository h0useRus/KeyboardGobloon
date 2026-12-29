//! The text in a picture, by Windows' own text recognition (Windows.Media.Ocr): nothing leaves
//! the computer. An engine reads one language (and English next to it), so every installed one
//! that could be meant is asked and the best reading is taken.

use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

/// Which letters are a language's own.
type Letters = fn(char) -> bool;

/// The letters of the language `tag` when they are not Latin; the engines of all others read
/// each other's texts.
fn own_letters(tag: &str) -> Option<Letters> {
    let main = tag.split('-').next().unwrap_or_default();
    match main {
        "ru" | "uk" | "bg" | "be" | "mk" => Some(|c| ('\u{400}'..='\u{52f}').contains(&c)),
        // Serbian is written in both.
        _ if tag.contains("-Cyrl") => Some(|c| ('\u{400}'..='\u{52f}').contains(&c)),
        "el" => Some(|c| ('\u{370}'..='\u{3ff}').contains(&c)),
        "ar" => Some(|c| ('\u{600}'..='\u{6ff}').contains(&c)),
        "ja" | "ko" | "zh" => Some(is_east_asian),
        _ => None,
    }
}

fn is_east_asian(c: char) -> bool {
    ('\u{2e80}'..='\u{d7ff}').contains(&c) || ('\u{f900}'..='\u{ffef}').contains(&c)
}

/// This share of a reading in those letters makes it the right one. English read by the Russian
/// engine has some too (`уои`), Russian about computers has many Latin ones.
const SHARE: f32 = 0.3;
/// A reading must have this much more of its own letters than one in a language the user has
/// higher on the list: Russian and Ukrainian engines read each other's texts, with mistakes.
const CLEARLY: f32 = 0.1;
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
        // The first reading stays when this one fails.
        if let Ok(larger) = read(&doubled(&picture))
            && !larger.text.is_empty()
        {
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
    let mut readings = Vec::new();
    let mut problem = "no language for text recognition is installed".to_string();
    // A damaged language does not stop the others.
    for (own, engine) in engines().map_err(error)? {
        match read_with(&engine, &bitmap) {
            Ok(reading) => {
                let share = own.map_or(SHARE, |own| own_share(&reading.text, own));
                readings.push((share, reading));
            }
            Err(e) => problem = error(e),
        }
    }
    let shares: Vec<f32> = readings.iter().map(|r| r.0).collect();
    match best(&shares) {
        Some(i) => Ok(readings.swap_remove(i).1),
        None => Err(problem),
    }
}

/// Which reading to take, by their shares (in the order of the user's languages; Latin ones have
/// [`SHARE`]).
fn best(shares: &[f32]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, &share) in shares.iter().enumerate() {
        let better = |b: usize| {
            let before = shares[b];
            // Against Latin letters the limit alone decides.
            let clearly = if before > SHARE { CLEARLY } else { 0.0 };
            share >= SHARE && share > before + clearly
        };
        if best.is_none_or(better) {
            best = Some(i);
        }
    }
    best
}

/// One engine for each script or language that could be meant, and whether it has letters of its
/// own. Of those for Latin letters only the user's first: they read each other's texts.
fn engines() -> windows::core::Result<Vec<(Option<Letters>, OcrEngine)>> {
    let mut tags: Vec<String> = Vec::new();
    let first = OcrEngine::TryCreateFromUserProfileLanguages()
        .and_then(|e| e.RecognizerLanguage())
        .and_then(|l| l.LanguageTag());
    tags.extend(first.ok().map(|t| t.to_string()));
    for language in OcrEngine::AvailableRecognizerLanguages()? {
        tags.push(language.LanguageTag()?.to_string());
    }
    let create = |tag: &str| {
        let language = Language::CreateLanguage(&tag.into())?;
        OcrEngine::TryCreateFromLanguage(&language)
    };
    let engines = wanted(&tags)
        .into_iter()
        .filter_map(|tag| Some((own_letters(tag), create(tag).ok()?)));
    Ok(engines.collect())
}

fn wanted(tags: &[String]) -> Vec<&str> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for tag in tags {
        let main = tag.split('-').next().unwrap_or_default();
        let kind = match own_letters(tag) {
            // Chinese has two scripts.
            Some(_) if main == "zh" => tag.as_str(),
            Some(_) => main,
            None => "latin",
        };
        if !seen.contains(&kind) {
            seen.push(kind);
            out.push(tag.as_str());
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
        lines.push(without_gaps(&line.Text()?.to_string()));
    }
    Ok(Reading {
        line_height: heights / lines.len().max(1) as f32,
        text: lines.join("\n"),
    })
}

/// Chinese and Japanese have no spaces; the engine puts one after each character.
fn without_gaps(line: &str) -> String {
    let joined = |c: Option<char>| {
        c.is_some_and(|c| is_east_asian(c) && !('\u{ac00}'..='\u{d7ff}').contains(&c))
    };
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != ' ' || !joined(out.chars().next_back()) || !joined(chars.peek().copied()) {
            out.push(c);
        }
    }
    out
}

/// How many of the letters in `text` are the language's `own`.
fn own_share(text: &str, own_letter: Letters) -> f32 {
    let letters = text.chars().filter(|c| c.is_alphabetic());
    let (mut own, mut all) = (0, 0);
    for c in letters {
        all += 1;
        own += usize::from(own_letter(c));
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
        let tags = [
            "en-GB",
            "en-US",
            "ru",
            "de-DE",
            "sr-Latn-RS",
            "sr-Cyrl-RS",
            "zh-Hans",
            "zh-Hant",
        ]
        .map(String::from);
        assert_eq!(
            wanted(&tags),
            ["en-GB", "ru", "sr-Cyrl-RS", "zh-Hans", "zh-Hant"]
        );
    }

    #[test]
    fn the_right_reading_is_taken() {
        assert_eq!(best(&[]), None);
        // English first: its text, then a Russian one.
        assert_eq!(best(&[SHARE, 0.1]), Some(0));
        assert_eq!(best(&[SHARE, 0.35]), Some(1));
        // Russian first, an English text.
        assert_eq!(best(&[0.1, SHARE]), Some(1));
        // Russian, then Ukrainian with a little more of its letters by mistake.
        assert_eq!(best(&[SHARE, 0.80, 0.85]), Some(1));
        assert_eq!(best(&[0.80, 0.85, SHARE]), Some(0));
        // Greek letters are not Russian ones.
        assert_eq!(own_share("Ωραίο", own_letters("ru").unwrap()), 0.0);
    }

    #[test]
    fn japanese_and_chinese_lose_their_gaps() {
        assert_eq!(without_gaps("日 本 語 の 文 字 。"), "日本語の文字。");
        assert_eq!(without_gaps("Windows 11 の 設 定"), "Windows 11 の設定");
        assert_eq!(without_gaps("한국어 글자"), "한국어 글자");
        assert_eq!(without_gaps("Счёт за март"), "Счёт за март");
    }

    #[test]
    fn the_share_tells_russian_from_english_read_as_russian() {
        let own_share = |t: &str| own_share(t, own_letters("ru").unwrap());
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
