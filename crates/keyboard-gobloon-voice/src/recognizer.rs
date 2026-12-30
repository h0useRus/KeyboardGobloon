//! Speech to text with tinyasr (`vendor/tinyasr`), on a thread of its own while the user still speaks:
//! when they stop, only the last sentence is left to write down.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

/// Silence before and after the audio, 0.5 s each: a word cut close to its first or last sound is
/// misheard more often without it.
static PADDING: [f32; 8_000] = [0.0; 8_000];
/// Silero VAD (MIT), which tinyasr finds the speech in the audio with.
const VAD: &[u8] = include_bytes!("silero_vad.onnx.gz");
/// The most threads a decode takes: more hardly make it faster.
const THREADS: usize = 4;

/// Writes down the audio from `audio` (16 kHz mono) until its sender is gone.
pub fn start(
    model: PathBuf,
    language: String,
    audio: Receiver<Vec<f32>>,
) -> std::io::Result<JoinHandle<Result<String, String>>> {
    std::thread::Builder::new()
        .name("kbg-speech".into())
        .spawn(move || recognize(&model, &language, audio))
}

fn recognize(model: &Path, language: &str, audio: Receiver<Vec<f32>>) -> Result<String, String> {
    let models = load(model)?;
    let mut speech = tinyasr::Transcription::new(&models, language, tinyasr::DEFAULT_BEAM)?;
    let mut text = String::new();
    speech.push(&PADDING);
    while let Ok(samples) = audio.recv() {
        speech.push(&samples);
        // What came in while the last sentence was written down.
        while let Ok(more) = audio.try_recv() {
            speech.push(&more);
        }
        speech.by_ref().for_each(|words| add(&mut text, &words));
    }
    speech.push(&PADDING);
    speech.finish();
    speech.for_each(|words| add(&mut text, &words));
    Ok(text)
}

fn load(model: &Path) -> Result<tinyasr::Models, String> {
    let asr = std::fs::read(model).map_err(|e| e.to_string())?;
    let mut vad = Vec::new();
    flate2::read::GzDecoder::new(VAD)
        .read_to_end(&mut vad)
        .map_err(|e| e.to_string())?;
    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: &asr,
        vad: &vad,
    })?;
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    models.set_threads((cores / 2).clamp(1, THREADS));
    Ok(models)
}

fn add(text: &mut String, words: &[tinyasr::Word]) {
    for word in words {
        if !word.join && !text.is_empty() {
            text.push(' ');
        }
        // One line: a line break typed into a chat would send it.
        text.extend(word.text.chars().filter(|c| !c.is_control()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> tinyasr::Word {
        tinyasr::Word {
            text: text.into(),
            start: 0.0,
            end: 0.0,
            join,
        }
    }

    #[test]
    fn words_become_one_line() {
        let mut text = String::new();
        add(&mut text, &[word("Hello,", false), word("world.\n", false)]);
        add(&mut text, &[word("你", false), word("好", true)]);
        assert_eq!(text, "Hello, world. 你好");
    }

    #[test]
    fn a_broken_model_is_an_error() {
        let path = std::env::temp_dir().join(format!("kbg-voice-{}.tzf", std::process::id()));
        assert!(load(&path).is_err());
        std::fs::write(&path, "not a model").unwrap();
        assert!(load(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    /// `KEYBOARD_GOBLOON_WAV` (16 kHz mono 16-bit), `KEYBOARD_GOBLOON_MODEL` and
    /// `KEYBOARD_GOBLOON_SPEECH` (its language): prints what is heard, and how long the wait after
    /// the last word is.
    #[test]
    #[ignore = "needs a recording and a model"]
    fn measure_a_recording() {
        let var = |name: &str| std::env::var(name).expect(name);
        let wav = std::fs::read(var("KEYBOARD_GOBLOON_WAV")).unwrap();
        let samples: Vec<f32> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
            .collect();
        let (tx, rx) = std::sync::mpsc::channel();
        let model = var("KEYBOARD_GOBLOON_MODEL").into();
        let thread = start(model, var("KEYBOARD_GOBLOON_SPEECH"), rx).unwrap();
        // As fast as it is spoken.
        for block in samples.chunks(1600) {
            tx.send(block.to_vec()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        drop(tx);
        let end = std::time::Instant::now();
        let text = thread.join().unwrap().unwrap();
        println!("{:?} after the end: {text}", end.elapsed());
        assert!(!text.is_empty());
    }
}
