//! The language model on this computer: llama.cpp's server as a helper process that only this
//! process can reach (this computer's address, a random port and key). It starts with the
//! popup and ends with it, so its memory is taken only while it is needed. Texts go nowhere else
//! and are never logged.

use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui;
use kbg_platform::Helper;
use serde_json::{Value, json};

const MODEL: &str = "gemma-4-E2B-it-Q4_0.gguf";
/// How long the model may take to load (a slow disk, a busy computer).
const LOAD_WAIT: Duration = Duration::from_secs(90);
/// Tokens for the text and its result together.
const CONTEXT: &str = "8192";

/// The engine's program and the model's file.
struct Files {
    engine: PathBuf,
    model: PathBuf,
}

impl Files {
    /// In the data folder; debug builds also take the ones of tools/prompt-eval in target/ai.
    fn find(dir: Option<&Path>) -> Option<Self> {
        let installed = dir.map(|d| Self {
            engine: d.join("ai/engine/llama-server.exe"),
            model: d.join("ai").join(MODEL),
        });
        let dev = cfg!(debug_assertions).then(|| {
            let ai = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ai");
            Self {
                engine: ai.join("cpu/llama-server.exe"),
                model: ai.join("models/gemma/m.gguf"),
            }
        });
        [installed, dev]
            .into_iter()
            .flatten()
            .find(|f| f.engine.is_file() && f.model.is_file())
    }
}

/// The running engine.
pub struct Model {
    helper: Arc<Mutex<Helper>>,
    address: String,
    key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The model loads, or reads the text.
    Waiting,
    /// Words come in.
    Writing,
    Done,
    Failed,
}

struct Shared {
    text: String,
    state: State,
}

/// An answer as it is written; dropping it stops the writing.
pub struct Answer {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

impl Answer {
    pub fn state(&self) -> State {
        lock(&self.shared).state
    }

    pub fn text(&self) -> String {
        lock(&self.shared).text.clone()
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Model {
    /// Starts loading the model; `None` when it is not on this computer or does not start.
    pub fn start(dir: Option<&Path>) -> Option<Self> {
        let files = Files::find(dir)?;
        // A free port: the listener is gone before the engine takes it.
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .ok()?
            .port();
        // Other programs on this computer must not read what is being edited. RandomState takes
        // its keys from the system's random numbers.
        let random = || RandomState::new().hash_one(port);
        let key = format!("{:016x}{:016x}", random(), random());
        let mut command = Command::new(&files.engine);
        command
            .arg("-m")
            .arg(&files.model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["-c", CONTEXT, "-np", "1", "-ngl", "0"])
            .args(["--no-ui", "--no-slots", "--offline"])
            // Not on the command line, which other programs can read.
            .env("LLAMA_API_KEY", &key);
        let helper = Helper::start(command).ok()?;
        Some(Self {
            helper: Arc::new(Mutex::new(helper)),
            address: format!("http://127.0.0.1:{port}"),
            key,
        })
    }

    /// Asks for `text` edited as `rule` says; the answer grows while the model writes, and `ctx`
    /// repaints with it.
    pub fn ask(&self, rule: &str, text: &str, ctx: &egui::Context) -> Answer {
        let shared = Arc::new(Mutex::new(Shared {
            text: String::new(),
            state: State::Waiting,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let answer = Answer {
            shared: shared.clone(),
            stop: stop.clone(),
        };
        let request = json!({
            "messages": [
                { "role": "system", "content": rule },
                { "role": "user", "content": format!("<text>\n{text}\n</text>") },
            ],
            "stream": true,
            "temperature": 0.1,
            "top_k": 50,
            "seed": 1,
            // No result is much longer than its text: a model that repeats itself is stopped.
            "max_tokens": 300 + text.chars().count(),
            "chat_template_kwargs": { "enable_thinking": false },
        });
        let (helper, address, key) = (
            self.helper.clone(),
            self.address.clone(),
            format!("Bearer {}", self.key),
        );
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let whole = wait_loaded(&helper, &address, &stop).and_then(|()| {
                write(&address, &key, &request, &stop, |piece| {
                    let mut s = lock(&shared);
                    s.text.push_str(piece);
                    s.state = State::Writing;
                    ctx.request_repaint();
                })
            });
            lock(&shared).state = if whole.is_some() {
                State::Done
            } else {
                State::Failed
            };
            ctx.request_repaint();
        });
        answer
    }
}

/// Returns once the engine answers; `None` when it ended, took too long or is not needed.
fn wait_loaded(helper: &Mutex<Helper>, address: &str, stop: &AtomicBool) -> Option<()> {
    let start = Instant::now();
    let url = format!("{address}/health");
    while start.elapsed() < LOAD_WAIT && !stop.load(Ordering::Relaxed) {
        if ureq::get(&url).call().is_ok() {
            return Some(());
        }
        if !lock(helper).running() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Gives every piece of the answer to `piece`; `Some` only when the model finished it: a part of
/// a text must never replace the whole.
fn write(
    address: &str,
    key: &str,
    request: &Value,
    stop: &AtomicBool,
    mut piece: impl FnMut(&str),
) -> Option<()> {
    let response = ureq::post(format!("{address}/v1/chat/completions"))
        .header("Authorization", key)
        .header("Content-Type", "application/json")
        .send(request.to_string())
        .ok()?;
    for line in BufReader::new(response.into_body().into_reader()).lines() {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let line = line.ok()?;
        let Some(data) = line.strip_prefix("data: ") else {
            continue;
        };
        // `[DONE]` is not JSON.
        let Ok(data) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        let choice = &data["choices"][0];
        if let Some(text) = choice["delta"]["content"]
            .as_str()
            .filter(|t| !t.is_empty())
        {
            piece(text);
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            return (reason == "stop").then_some(());
        }
    }
    None
}
