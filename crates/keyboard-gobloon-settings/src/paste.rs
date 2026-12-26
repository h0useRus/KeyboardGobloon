//! `KeyboardGobloonSettings.exe --paste <how>`: the ways to paste that need converters the app
//! in the background does not carry, as PowerToys' Advanced Paste (all local). The app starts
//! this without a window when their hotkey is pressed; it reads the clipboard, converts, pastes
//! with one Ctrl+V and puts the clipboard back before it exits. Plain text stays in the app.

use std::path::PathBuf;

use kbg_platform::{ClipboardImage, Pasted};
use kbg_settings::PasteAs;
use serde_json::{Map, Value};

/// The command line flag.
pub const FLAG: &str = "--paste";
/// Pasted files are written here first; an earlier paste's are removed.
const FOLDER: &str = "KeyboardGobloon-paste";

/// Converts the clipboard as `how` says and pastes it; nothing when it holds nothing fitting.
pub fn run(how: &str) {
    let Some(how) = PasteAs::from_id(how) else {
        return;
    };
    // Converted once an earlier paste has put the clipboard back.
    kbg_platform::paste(move || convert(how), true);
}

fn convert(how: PasteAs) -> Option<Pasted> {
    let text = |t: String| Some(Pasted::Text(t));
    match how {
        PasteAs::Plain => text(kbg_platform::clipboard_text()?),
        PasteAs::Markdown => match kbg_platform::clipboard_html().and_then(|h| fragment(&h)) {
            Some(html) => text(htmd::convert(&html).ok()?.trim().to_string()),
            // Text without formatting is Markdown already.
            None => text(kbg_platform::clipboard_text()?),
        },
        PasteAs::Json => text(to_json(&kbg_platform::clipboard_text()?)),
        PasteAs::TextFile => {
            let t = kbg_platform::clipboard_text()?;
            file("txt", t.as_bytes())
        }
        PasteAs::HtmlFile => {
            let page = match kbg_platform::clipboard_html().and_then(|h| fragment(&h)) {
                Some(html) => html,
                None => format!("<pre>{}</pre>", escape(&kbg_platform::clipboard_text()?)),
            };
            file("html", html_page(&page).as_bytes())
        }
        PasteAs::PngFile => {
            let png = match kbg_platform::clipboard_image()? {
                ClipboardImage::Png(png) => png,
                ClipboardImage::Dib(dib) => {
                    let image = from_dib(&dib)?;
                    to_png(&image)?
                }
            };
            file("png", &png)
        }
        PasteAs::ImageText => {
            let image = match kbg_platform::clipboard_image()? {
                ClipboardImage::Png(png) => from_png(&png)?,
                ClipboardImage::Dib(dib) => from_dib(&dib)?,
            };
            let bgra = premultiplied_bgra(&image);
            let recognized = kbg_platform::recognize_text(image.width, image.height, &bgra).ok()?;
            (!recognized.trim().is_empty()).then_some(Pasted::Text(recognized))
        }
    }
}

/// Writes `bytes` to a new file in the paste folder, named after the time (`Clipboard
/// 2026-12-18 103512.png`), to be pasted into a folder.
fn file(extension: &str, bytes: &[u8]) -> Option<Pasted> {
    let dir = std::env::temp_dir().join(FOLDER);
    // Explorer copied the last paste's files long ago.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    let stamp = kbg_platform::local_time();
    // `2026-12-18 10:35:12.512` -> `2026-12-18 103512`
    let stamp: String = stamp.split('.').next().unwrap_or_default().replace(':', "");
    let path: PathBuf = dir.join(format!("Clipboard {stamp}.{extension}"));
    std::fs::write(&path, bytes).ok()?;
    Some(Pasted::Files(vec![path]))
}

/// The copied part of the clipboard's `HTML Format`: between `StartFragment` and `EndFragment`
/// (byte offsets in its header, or the comments that mark them).
fn fragment(clip: &str) -> Option<String> {
    let offset = |key: &str| -> Option<usize> {
        let at = clip.find(key)? + key.len();
        let digits: String = clip[at..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    };
    if let (Some(start), Some(end)) = (offset("StartFragment:"), offset("EndFragment:"))
        && start <= end
        && let Some(part) = clip.get(start..end)
    {
        return Some(part.to_string());
    }
    let start = clip.find("<!--StartFragment-->")? + "<!--StartFragment-->".len();
    let end = clip.find("<!--EndFragment-->")?;
    clip.get(start..end).map(str::to_string)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn html_page(body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html>\n<head><meta charset=\"utf-8\"><title>Clipboard</title></head>\n<body>\n{body}\n</body>\n</html>\n"
    )
}

/// JSON from the text: JSON as it is (laid out), XML as objects, CSV or TSV with a header row
/// as a list of objects; any other text as one JSON string.
pub fn to_json(text: &str) -> String {
    let trimmed = text.trim();
    let value = serde_json::from_str::<Value>(trimmed)
        .ok()
        .or_else(|| {
            trimmed
                .starts_with('<')
                .then(|| from_xml(trimmed))
                .flatten()
        })
        // Tabs at its ends are empty cells.
        .or_else(|| from_table(text.trim_matches(['\r', '\n'])))
        .unwrap_or_else(|| Value::String(text.to_string()));
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

/// XML as JSON: an element is an object of its attributes (`@name`), its children (a list when a
/// name repeats) and its text (`#text`); an element with only text is that text.
fn from_xml(xml: &str) -> Option<Value> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    // Open elements: name, attributes and children so far, text so far.
    let mut stack: Vec<(String, Map<String, Value>, String)> = Vec::new();
    let mut root = None;
    let attributes = |e: &quick_xml::events::BytesStart| -> Option<Map<String, Value>> {
        let mut map = Map::new();
        for a in e.attributes() {
            let a = a.ok()?;
            let value = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()?
                .into_owned();
            map.insert(format!("@{}", a.key.0), Value::String(value));
        }
        Some(map)
    };
    let close = |(name, mut map, text): (String, Map<String, Value>, String)| {
        let text = text.trim().to_string();
        let value = if map.is_empty() {
            Value::String(text)
        } else {
            if !text.is_empty() {
                map.insert("#text".into(), Value::String(text));
            }
            Value::Object(map)
        };
        (name, value)
    };
    let mut add =
        |stack: &mut Vec<(String, Map<String, Value>, String)>, name: String, value: Value| {
            let Some((_, parent, _)) = stack.last_mut() else {
                root = Some(Value::Object(Map::from_iter([(name, value)])));
                return;
            };
            match parent.get_mut(&name) {
                Some(Value::Array(list)) => list.push(value),
                Some(one) => *one = Value::Array(vec![one.take(), value]),
                None => {
                    parent.insert(name, value);
                }
            }
        };
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) => stack.push((e.name().0.to_string(), attributes(&e)?, String::new())),
            Event::Empty(e) => {
                let (name, value) = close((e.name().0.to_string(), attributes(&e)?, String::new()));
                add(&mut stack, name, value);
            }
            Event::End(_) => {
                let (name, value) = close(stack.pop()?);
                add(&mut stack, name, value);
            }
            Event::Text(t) => stack.last_mut()?.2.push_str(&t.xml10_content()),
            Event::CData(t) => stack.last_mut()?.2.push_str(&t.into_inner()),
            Event::GeneralRef(r) => {
                let resolved = match r.resolve_char_ref().ok()? {
                    Some(c) => c.to_string(),
                    None => {
                        let name = r.xml10_content();
                        quick_xml::escape::resolve_predefined_entity(&name)?.to_string()
                    }
                };
                stack.last_mut()?.2.push_str(&resolved);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return None;
    }
    root
}

/// A table with a header row, its columns split by tabs, commas, semicolons or bars (the one
/// that splits every row into the same two or more columns), as a list of objects.
fn from_table(text: &str) -> Option<Value> {
    let text = text.replace("\r\n", "\n");
    let rows = ['\t', ',', ';', '|'].into_iter().find_map(|sep| {
        let rows = split_rows(&text, sep);
        let width = rows.first()?.len();
        (rows.len() >= 2 && width >= 2 && rows.iter().all(|r| r.len() == width)).then_some(rows)
    })?;
    let header = column_names(&rows[0]);
    let list = rows[1..]
        .iter()
        .map(|row| {
            let object = header
                .iter()
                .zip(row)
                .map(|(key, value)| (key.clone(), cell(value)))
                .collect();
            Value::Object(object)
        })
        .collect();
    Some(Value::Array(list))
}

/// A name for every column, each once: a column without one, or with another's, would lose its
/// values in the objects.
fn column_names(header: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (i, name) in header.iter().enumerate() {
        let name = match name.trim() {
            "" => format!("column {}", i + 1),
            name => name.to_string(),
        };
        let taken = |n: &String| names.contains(n) || header[i + 1..].iter().any(|h| h.trim() == n);
        let mut unique = name.clone();
        let mut n = 2;
        while names.contains(&unique) || (unique != name && taken(&unique)) {
            unique = format!("{name} {n}");
            n += 1;
        }
        names.push(unique);
    }
    names
}

/// The rows of CSV text that are not blank: fields in double quotes may hold the separator, line
/// breaks and `""` for a quote.
fn split_rows(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if field.trim().is_empty() => {
                quoted = true;
                field.clear();
            }
            c if c == sep && !quoted => fields.push(std::mem::take(&mut field)),
            '\n' if !quoted => {
                fields.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut fields));
            }
            c => field.push(c),
        }
    }
    fields.push(field);
    rows.push(fields);
    rows.retain(|row| row.iter().any(|f| !f.trim().is_empty()));
    rows
}

/// A cell: numbers and true/false as such, the rest as text.
fn cell(text: &str) -> Value {
    let t = text.trim();
    // Phone numbers, postcodes and long ids are text: `+61...`, `0200`, more digits than a number
    // in JSON keeps.
    let digits = t.trim_start_matches('-').as_bytes();
    let code = t.starts_with('+')
        || matches!(digits, [b'0', b'0'..=b'9', ..])
        || digits.iter().filter(|b| b.is_ascii_digit()).count() > 15
        // `12E5` is a part number rather than 1200000.
        || t.contains(['e', 'E']);
    if !code {
        if let Ok(n) = t.parse::<i64>() {
            return Value::from(n);
        }
        if let Ok(n) = t.parse::<f64>()
            && n.is_finite()
        {
            return Value::from(n);
        }
    }
    match t {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => Value::String(t.to_string()),
    }
}

/// A picture: straight RGBA rows from the top.
struct Image {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// A device-independent bitmap (24 or 32 bits a pixel, uncompressed or with BGRA masks).
fn from_dib(dib: &[u8]) -> Option<Image> {
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?))
    };
    let header = u32_at(0)? as usize;
    let width = i32::try_from(u32_at(4)?).ok()?;
    let height = u32_at(8)? as i32;
    let bits = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?);
    let compression = u32_at(16)?;
    let colors = u32_at(32)? as usize;
    if width <= 0 || height == 0 || !matches!(bits, 24 | 32) || !matches!(compression, 0 | 3) {
        return None;
    }
    // BI_BITFIELDS after a plain header: three masks before the pixels.
    let masks = if compression == 3 && header == 40 {
        12
    } else {
        0
    };
    let start = header
        .checked_add(masks)?
        .checked_add(colors.checked_mul(4)?)?;
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    let stride = w
        .checked_mul(usize::from(bits))?
        .div_ceil(32)
        .checked_mul(4)?;
    let pixels = dib.get(start..start.checked_add(stride.checked_mul(h)?)?)?;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        // Bottom-up unless the height is negative.
        let row = if height > 0 { h - 1 - y } else { y };
        let line = &pixels[row * stride..];
        for x in 0..w {
            let p = &line[x * usize::from(bits) / 8..];
            let alpha = if bits == 32 { p[3] } else { 255 };
            rgba.extend([p[2], p[1], p[0], alpha]);
        }
    }
    // Many programs leave the alpha of 32-bit bitmaps at 0: then it means nothing.
    if bits == 32 && rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        rgba.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p[3] = 255);
    }
    Some(Image {
        width: w as u32,
        height: h as u32,
        rgba,
    })
}

fn from_png(bytes: &[u8]) -> Option<Image> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let pixels = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(Image {
        width: info.width,
        height: info.height,
        rgba,
    })
}

fn to_png(image: &Image) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .ok()?
        .write_image_data(&image.rgba)
        .ok()?;
    Some(out)
}

/// What Windows' text recognition takes.
fn premultiplied_bgra(image: &Image) -> Vec<u8> {
    image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let a = u16::from(p[3]);
            let m = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
            [m(p[2]), m(p[1]), m(p[0]), p[3]]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_stays_json() {
        assert_eq!(to_json("{\"a\":1}"), "{\n  \"a\": 1\n}");
        // The order of names and long numbers are kept.
        assert_eq!(
            to_json("{\"b\":12345678901234567890123,\"a\":1.10}"),
            "{\n  \"b\": 12345678901234567890123,\n  \"a\": 1.10\n}"
        );
        assert_eq!(
            to_json("name,age\nAnna,31"),
            "[\n  {\n    \"name\": \"Anna\",\n    \"age\": 31\n  }\n]"
        );
    }

    #[test]
    fn xml_becomes_objects() {
        let json: Value = serde_json::from_str(&to_json(
            "<books><book id=\"1\">Dune &amp; more</book><book id=\"2\"><title>Emma</title></book><shelf/></books>",
        ))
        .unwrap();
        assert_eq!(json["books"]["book"][0]["@id"], "1");
        assert_eq!(json["books"]["book"][0]["#text"], "Dune & more");
        assert_eq!(json["books"]["book"][1]["title"], "Emma");
        assert_eq!(json["books"]["shelf"], "");
    }

    #[test]
    fn tables_become_lists() {
        let json: Value = serde_json::from_str(&to_json(
            "name,age,city\nAnna,31,\"Riga, LV\"\nOleg,40.5,Kyiv\n",
        ))
        .unwrap();
        assert_eq!(json[0]["name"], "Anna");
        assert_eq!(json[0]["age"], 31);
        assert_eq!(json[0]["city"], "Riga, LV");
        assert_eq!(json[1]["age"], 40.5);
        // Tab-separated, as spreadsheets copy.
        let json: Value = serde_json::from_str(&to_json("a\tb\n1\ttrue")).unwrap();
        assert_eq!(json[0]["b"], true);
        // Columns without a name or with the same one all stay.
        let json: Value =
            serde_json::from_str(&to_json("n\tn\t\t\n1\t2\t3\t4\n5\t6\t7\t8")).unwrap();
        assert_eq!(json[0]["n"], 1);
        assert_eq!(json[0]["n 2"], 2);
        assert_eq!(json[0]["column 3"], 3);
        assert_eq!(json[1]["column 4"], 8);
        // Codes keep every character.
        let json: Value = serde_json::from_str(&to_json(
            "zip,phone,card,n\n0200,+61412345678,1234567890123456789,-0.5",
        ))
        .unwrap();
        assert_eq!(json[0]["zip"], "0200");
        assert_eq!(json[0]["phone"], "+61412345678");
        assert_eq!(json[0]["card"], "1234567890123456789");
        assert_eq!(json[0]["n"], -0.5);
    }

    #[test]
    fn tables_from_spreadsheets() {
        let table = |text: &str| serde_json::from_str::<Value>(&to_json(text)).unwrap();
        // Empty cells at the end and at the start.
        assert_eq!(table("a\tb\r\n1\t\r\n")[0]["b"], "");
        assert_eq!(table("\tb\r\n1\t2\r\n")[0]["b"], 2);
        // A cell of two lines.
        let json = table("name\tnote\r\nAnna\t\"line 1\nline 2\"\r\n");
        assert_eq!(json[0]["note"], "line 1\nline 2");
        assert_eq!(table("code\tqty\n12E5\t3")[0]["code"], "12E5");
    }

    #[test]
    fn other_text_is_a_string() {
        assert_eq!(to_json("hello \"world\""), "\"hello \\\"world\\\"\"");
        assert_eq!(to_json("<not xml"), "\"<not xml\"");
    }

    #[test]
    fn html_format_gives_its_fragment() {
        let body = "<html><body><!--StartFragment--><b>Hi</b><!--EndFragment--></body></html>";
        let header = "Version:0.9\r\nStartHTML:0000000105\r\nEndHTML:0000000178\r\nStartFragment:0000000137\r\nEndFragment:0000000146\r\n";
        let clip = format!("{header}{body}");
        assert_eq!(header.len(), 105);
        assert_eq!(&clip[137..146], "<b>Hi</b>");
        assert_eq!(fragment(&clip).as_deref(), Some("<b>Hi</b>"));
        // Wrong offsets: the comments.
        let broken = clip.replace("0000000137", "0000009999");
        assert_eq!(fragment(&broken).as_deref(), Some("<b>Hi</b>"));
        assert_eq!(
            htmd::convert("<b>Hi</b> <a href=\"https://x.org\">x</a>").unwrap(),
            "**Hi** [x](https://x.org)"
        );
    }

    #[test]
    fn bitmaps_become_pictures() {
        // 2 x 2, 24 bits, bottom-up: rows padded to 8 bytes.
        let mut dib = vec![0u8; 40];
        dib[0] = 40;
        dib[4] = 2;
        dib[8] = 2;
        dib[12] = 1;
        dib[14] = 24;
        // Bottom row: blue, green; top row: red, white.
        dib.extend([255, 0, 0, 0, 255, 0, 0, 0]);
        dib.extend([0, 0, 255, 255, 255, 255, 0, 0]);
        let image = from_dib(&dib).unwrap();
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(&image.rgba[..8], &[255, 0, 0, 255, 255, 255, 255, 255]);
        assert_eq!(&image.rgba[8..], &[0, 0, 255, 255, 0, 255, 0, 255]);
        let png = to_png(&image).unwrap();
        assert_eq!(from_png(&png).unwrap().rgba, image.rgba);
        assert_eq!(&premultiplied_bgra(&image)[..4], &[0, 0, 255, 255]);
    }
}
