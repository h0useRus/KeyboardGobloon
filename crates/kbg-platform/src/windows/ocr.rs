//! The text in a picture, by Windows' own text recognition (Windows.Media.Ocr, the languages of
//! the user's profile): nothing leaves the computer.

use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

/// The lines of text in a `width` x `height` picture (premultiplied BGRA rows from the top),
/// one per line.
pub fn recognize_text(width: u32, height: u32, bgra: &[u8]) -> Result<String, String> {
    let error = |e: windows::core::Error| e.message();
    // SAFETY: joins this thread to the multithreaded apartment; already joined is fine.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(error)?;
    let max = OcrEngine::MaxImageDimension().map_err(error)?;
    if width > max || height > max {
        return Err(format!("the picture is larger than {max} pixels"));
    }
    let buffer = CryptographicBuffer::CreateFromByteArray(bgra).map_err(error)?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
        BitmapAlphaMode::Premultiplied,
    )
    .map_err(error)?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(error)?
        .join()
        .map_err(error)?;
    let lines = result.Lines().map_err(error)?;
    let mut text = Vec::new();
    for line in lines {
        text.push(line.Text().map_err(error)?.to_string());
    }
    Ok(text.join("\n"))
}
