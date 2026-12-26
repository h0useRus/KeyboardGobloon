//! The language model on this computer, asked through its engine (engine.rs). It loads with the
//! window and ends with it, or some minutes later when the user wants that (host.rs), so its
//! memory is taken only while it is needed. Texts go nowhere else and are never logged.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui;
use kbg_settings::Settings;
use serde_json::{Value, json};

use crate::engine::{Address, Engine};
use crate::host::{self, Hold};

/// How long the model may take to load (a slow disk, a busy computer).
const LOAD_WAIT: Duration = Duration::from_secs(90);

/// The running engine.
pub struct Model {
    owner: Arc<Mutex<Owner>>,
    address: Address,
}

/// Who has the engine.
enum Owner {
    /// This process: it ends with the window.
    Window(Engine),
    /// The process that keeps it for the next time.
    Host(Hold),
}

impl Owner {
    /// Whether there is an engine to wait for.
    fn tend(&mut self) -> bool {
        match self {
            Owner::Window(engine) => engine.tend(),
            Owner::Host(hold) => hold.alive(),
        }
    }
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
    /// Starts loading the downloaded model of the data folder `dir`, or takes the one that was
    /// kept; `None` when that fails.
    pub fn start(dir: &Path, settings: &Settings) -> Option<Self> {
        let gpu = settings.ai_gpu;
        let (address, owner) = if settings.ai_keep > 0 {
            let (address, hold) = host::hold(dir, settings.ai_keep, gpu)?;
            (address, Owner::Host(hold))
        } else {
            let address = Address::new()?;
            let engine = Engine::start(dir, &address, gpu)?;
            (address, Owner::Window(engine))
        };
        Some(Self {
            owner: Arc::new(Mutex::new(owner)),
            address,
        })
    }

    /// Asks for `text` edited as `rule` says.
    pub fn ask(&self, rule: &str, text: &str, ctx: &egui::Context) -> Answer {
        let messages = json!([
            { "role": "system", "content": rule },
            { "role": "user", "content": format!("<text>\n{text}\n</text>") },
        ]);
        self.ask_messages(messages, text, ctx)
    }

    /// Asks `messages` about `text`; the answer grows while the model writes, and `ctx` repaints
    /// with it.
    pub fn ask_messages(&self, messages: Value, text: &str, ctx: &egui::Context) -> Answer {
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
            "messages": messages,
            "stream": true,
            "temperature": 0.1,
            "top_k": 50,
            "seed": 1,
            // No result is much longer than its text: a model that repeats itself is stopped.
            "max_tokens": 300 + text.chars().count(),
            "chat_template_kwargs": { "enable_thinking": false },
        });
        let (owner, address, key) = (
            self.owner.clone(),
            self.address.url(),
            format!("Bearer {}", self.address.key),
        );
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let whole = wait_loaded(&owner, &address, &stop).and_then(|()| {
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
fn wait_loaded(owner: &Mutex<Owner>, address: &str, stop: &AtomicBool) -> Option<()> {
    let start = Instant::now();
    let url = format!("{address}/health");
    while start.elapsed() < LOAD_WAIT && !stop.load(Ordering::Relaxed) {
        if ureq::get(&url).call().is_ok() {
            return Some(());
        }
        if !lock(owner).tend() {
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
