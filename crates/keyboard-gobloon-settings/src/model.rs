//! The language model the user chose. The one on this computer is asked through its engine
//! (engine.rs): it loads with the window and ends with it, or some minutes later when the user wants
//! that (host.rs), so its memory is taken only while it is needed, and texts go nowhere else. One of
//! an online service is asked over the network (online.rs). Texts are never logged.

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
use crate::online::{Problem, Service};

/// How long the model may take to load (a slow disk, a busy computer).
const LOAD_WAIT: Duration = Duration::from_secs(90);

pub enum Model {
    /// The running engine.
    Local {
        owner: Arc<Mutex<Owner>>,
        address: Address,
    },
    Online(Service),
}

/// Who has the engine.
pub enum Owner {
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
    problem: Option<Problem>,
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
        without_thoughts(&lock(&self.shared).text).into()
    }

    /// Why an online service did not answer.
    pub fn problem(&self) -> Option<Problem> {
        lock(&self.shared).problem.clone()
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Some models of a custom service write down what they think before the answer.
fn without_thoughts(text: &str) -> &str {
    match text.trim_start().strip_prefix("<think>") {
        Some(rest) => rest.split_once("</think>").map_or("", |(_, answer)| answer),
        None => text,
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
        Some(Self::Local {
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
            problem: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let answer = Answer {
            shared: shared.clone(),
            stop: stop.clone(),
        };
        let ctx = ctx.clone();
        let write_piece = {
            let (shared, ctx) = (shared.clone(), ctx.clone());
            move |piece: &str| {
                let mut s = lock(&shared);
                s.text.push_str(piece);
                s.state = State::Writing;
                ctx.request_repaint();
            }
        };
        let chars = text.chars().count();
        let (owner, address) = match self {
            Self::Local { owner, address } => (owner.clone(), address),
            Self::Online(service) => {
                let service = service.clone();
                std::thread::spawn(move || {
                    let end = service.write(&messages, chars, &stop, write_piece);
                    let mut s = lock(&shared);
                    s.state = if end.is_ok() {
                        State::Done
                    } else {
                        State::Failed
                    };
                    s.problem = end.err();
                    drop(s);
                    ctx.request_repaint();
                });
                return answer;
            }
        };
        let request = json!({
            "messages": messages,
            "stream": true,
            "temperature": 0.1,
            "top_k": 50,
            "seed": 1,
            // No result is much longer than its text: a model that repeats itself is stopped.
            "max_tokens": 300 + chars,
            "chat_template_kwargs": { "enable_thinking": false },
        });
        let (address, key) = (address.url(), format!("Bearer {}", address.key));
        std::thread::spawn(move || {
            let whole = wait_loaded(&owner, &address, &stop)
                .and_then(|()| write(&address, &key, &request, &stop, write_piece));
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

/// For the engine on this computer: never through a proxy from the environment, which would get the text.
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .build()
        .new_agent()
}

/// Returns once the engine answers; `None` when it ended, took too long or is not needed.
fn wait_loaded(owner: &Mutex<Owner>, address: &str, stop: &AtomicBool) -> Option<()> {
    let start = Instant::now();
    let url = format!("{address}/health");
    let agent = agent();
    while start.elapsed() < LOAD_WAIT && !stop.load(Ordering::Relaxed) {
        if agent.get(&url).call().is_ok() {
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
    let response = agent()
        .post(format!("{address}/v1/chat/completions"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thoughts_are_not_the_answer() {
        assert_eq!(without_thoughts("Hello"), "Hello");
        assert_eq!(without_thoughts("<think>\nhm"), "");
        assert_eq!(without_thoughts("<think>hm</think>\nHello"), "\nHello");
    }
}
