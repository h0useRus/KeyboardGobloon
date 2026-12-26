//! A language model of an online service, with the user's own key: OpenAI, Claude, Gemini, or any
//! address that speaks OpenAI's chat completions format (OpenRouter, Ollama, LM Studio). Only the
//! text the user selected and asked to have edited goes there. Nothing here is logged: neither
//! texts, nor keys, nor the services' answers.

use std::io::{BufRead, BufReader};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use kbg_settings::{AiService, Settings};
use serde_json::{Value, json};

/// Claude's own API: its OpenAI-like one is only meant for trying it out.
const CLAUDE_VERSION: &str = "2026-10-21";
/// Room for the answer and for what the model thinks before it (which counts too).
const MAX_TOKENS: usize = 16_000;
/// The same for a custom service, on top of the text: a small model may have little room.
const CUSTOM_TOKENS: usize = 4_000;
/// The longest message of a service that is shown.
const MAX_MESSAGE: usize = 200;

/// What went wrong, for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NoKey,
    WrongKey,
    NoConnection,
    /// No money left, or the user's own spending limit.
    NoCredit,
    /// Too many requests for now, or for the day.
    Limit,
    NoModel,
    /// The service has trouble of its own.
    Busy,
    /// The model would not answer this text.
    Declined,
    /// The answer was longer than it may be.
    TooLong,
    /// A key would go over an open connection.
    Insecure,
    /// The service's own words.
    Other(String),
}

impl Problem {
    /// Its text in the translations.
    pub fn key(&self) -> &'static str {
        match self {
            Problem::NoKey => "online-no-key",
            Problem::WrongKey => "online-wrong-key",
            Problem::NoConnection => "online-no-connection",
            Problem::NoCredit => "online-no-credit",
            Problem::Limit => "online-limit",
            Problem::NoModel => "online-no-model",
            Problem::Busy => "online-busy",
            Problem::Declined => "online-declined",
            Problem::TooLong => "online-too-long",
            Problem::Insecure => "online-insecure",
            Problem::Other(_) => "online-other",
        }
    }

    pub fn text(&self, i18n: &gob_i18n::I18n) -> String {
        match self {
            Problem::Other(message) => i18n.trf(self.key(), &[("error", message.clone().into())]),
            _ => i18n.tr(self.key()),
        }
    }
}

/// The model the wizard suggests.
pub fn suggested(kind: AiService) -> &'static str {
    match kind {
        AiService::OpenAi => "gpt-6-luna",
        AiService::Claude => "claude-opus-5-6",
        // On Gemini's free tier.
        AiService::Gemini => "gemini-helium",
        AiService::Local | AiService::Custom => "",
    }
}

/// Where the user makes a key.
pub fn key_page(kind: AiService) -> Option<&'static str> {
    match kind {
        AiService::OpenAi => Some("https://platform.openai.com/api-keys"),
        AiService::Claude => Some("https://platform.claude.com/settings/keys"),
        AiService::Gemini => Some("https://aistudio.google.com/apikey"),
        AiService::Local | AiService::Custom => None,
    }
}

/// `address` as typed or pasted, without what the requests add themselves.
pub fn tidy_address(address: &str) -> String {
    let address = address.trim().trim_end_matches('/');
    let address = address
        .strip_suffix("/chat/completions")
        .unwrap_or(address)
        .trim_end_matches('/');
    if address.is_empty() || address.contains("://") {
        address.into()
    } else if on_this_computer(address) {
        format!("http://{address}")
    } else {
        format!("https://{address}")
    }
}

fn on_this_computer(address: &str) -> bool {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The name a service's key is kept under. A custom one's has its address: a key never goes to
/// another address than the one it was entered for.
pub fn secret_name(kind: AiService, address: &str) -> String {
    match kind {
        AiService::OpenAi => "openai".into(),
        AiService::Claude => "claude".into(),
        AiService::Gemini => "gemini".into(),
        AiService::Local | AiService::Custom => tidy_address(address),
    }
}

#[derive(Clone)]
pub struct Service {
    kind: AiService,
    address: String,
    model: String,
    key: String,
}

impl Service {
    pub fn new(kind: AiService, address: &str, model: &str, key: &str) -> Self {
        let address = match kind {
            AiService::OpenAi => "https://api.openai.com/v1".into(),
            AiService::Claude => "https://api.anthropic.com/v1".into(),
            AiService::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            AiService::Local | AiService::Custom => tidy_address(address),
        };
        Self {
            kind,
            address,
            model: model.trim().into(),
            key: key.trim().into(),
        }
    }

    /// The one the user set up; `None` without one, or when its key is gone.
    pub fn of(settings: &Settings) -> Option<Self> {
        let kind = settings.ai_service.filter(|s| *s != AiService::Local)?;
        let key = kbg_platform::load_secret(&secret_name(kind, &settings.ai_address));
        if key.is_none() && kind != AiService::Custom {
            return None;
        }
        let key = key.unwrap_or_default();
        Some(Self::new(
            kind,
            &settings.ai_address,
            &settings.ai_model,
            &key,
        ))
    }

    /// Whether a request may be sent at all.
    fn allowed(&self) -> Result<(), Problem> {
        if self.key.is_empty() && self.kind != AiService::Custom {
            return Err(Problem::NoKey);
        }
        let open = !self.address.to_ascii_lowercase().starts_with("https://");
        if open && !self.key.is_empty() && !on_this_computer(&self.address) {
            return Err(Problem::Insecure);
        }
        Ok(())
    }

    fn agent(&self) -> ureq::Agent {
        agent(on_this_computer(&self.address))
    }

    /// The name and value of every header.
    fn headers(&self) -> Vec<(&'static str, String)> {
        match self.kind {
            AiService::Claude => vec![
                ("x-api-key", self.key.clone()),
                ("anthropic-version", CLAUDE_VERSION.into()),
            ],
            _ if self.key.is_empty() => Vec::new(),
            _ => vec![("Authorization", format!("Bearer {}", self.key))],
        }
    }

    /// The request for `messages` about a text of `chars` characters. `extras`: also what not every
    /// model knows.
    fn body(&self, messages: &Value, chars: usize, extras: bool) -> Value {
        let mut body = json!({ "model": self.model, "stream": true });
        if self.kind == AiService::Claude {
            // The rules have a place of their own there.
            let (rules, talk): (Vec<&Value>, Vec<&Value>) = messages
                .as_array()
                .into_iter()
                .flatten()
                .partition(|m| m["role"] == "system");
            let rules: Vec<&str> = rules.iter().filter_map(|m| m["content"].as_str()).collect();
            if !rules.is_empty() {
                body["system"] = rules.join("\n\n").into();
            }
            body["messages"] = json!(talk);
        } else {
            body["messages"] = messages.clone();
        }
        match self.kind {
            AiService::Claude => body["max_tokens"] = MAX_TOKENS.into(),
            AiService::OpenAi => body["max_completion_tokens"] = MAX_TOKENS.into(),
            AiService::Gemini => {}
            AiService::Local | AiService::Custom => {
                body["max_tokens"] = (CUSTOM_TOKENS + chars).into();
            }
        }
        if extras {
            // Small edits need little thought, and the user waits for them.
            match self.kind {
                AiService::Claude => body["output_config"] = json!({ "effort": "low" }),
                AiService::OpenAi | AiService::Gemini => body["reasoning_effort"] = "low".into(),
                AiService::Local | AiService::Custom => {}
            }
        }
        body
    }

    /// Asks `messages`, giving every piece of the answer to `piece`; `Ok` only for a whole answer.
    pub fn write(
        &self,
        messages: &Value,
        chars: usize,
        stop: &AtomicBool,
        piece: impl FnMut(&str),
    ) -> Result<(), Problem> {
        self.allowed()?;
        let path = match self.kind {
            AiService::Claude => "messages",
            _ => "chat/completions",
        };
        let url = format!("{}/{path}", self.address);
        let send = |extras| -> Result<Result<Body, (u16, String)>, Problem> {
            let mut request = self
                .agent()
                .post(&url)
                .header("Content-Type", "application/json");
            for (name, value) in self.headers() {
                request = request.header(name, value);
            }
            let response = request
                .send(self.body(messages, chars, extras).to_string())
                .map_err(|_| Problem::NoConnection)?;
            Ok(answered(response))
        };
        let body = match send(true)? {
            Ok(body) => body,
            Err((400, text)) if matches!(problem(400, &text), Problem::Other(_)) => {
                send(false)?.map_err(|(status, text)| problem(status, &text))?
            }
            Err((status, text)) => return Err(problem(status, &text)),
        };
        read(self.kind, BufReader::new(body.into_reader()), stop, piece)
    }

    /// One short request, to see that all of it works.
    pub fn check(&self) -> Result<(), Problem> {
        if self.model.is_empty() {
            return Err(Problem::NoModel);
        }
        let ask = json!([{ "role": "user", "content": "Answer with the word OK." }]);
        self.write(&ask, 0, &AtomicBool::new(false), |_| {})
    }

    /// The models the service offers for text.
    pub fn models(&self) -> Result<Vec<String>, Problem> {
        self.allowed()?;
        let more = match self.kind {
            AiService::Claude => "?limit=1000",
            _ => "",
        };
        let mut request = self.agent().get(format!("{}/models{more}", self.address));
        for (name, value) in self.headers() {
            request = request.header(name, value);
        }
        let response = request.call().map_err(|_| Problem::NoConnection)?;
        let mut body = answered(response).map_err(|(status, text)| problem(status, &text))?;
        let text = body.read_to_string().map_err(|_| Problem::NoConnection)?;
        Ok(model_names(&text))
    }
}

type Body = ureq::Body;

/// The body of a good answer, or the status and text of a bad one.
fn answered(response: ureq::http::Response<Body>) -> Result<Body, (u16, String)> {
    let status = response.status().as_u16();
    let mut body = response.into_body();
    if (200..300).contains(&status) {
        Ok(body)
    } else {
        Err((status, body.read_to_string().unwrap_or_default()))
    }
}

/// `local`: for a service on this computer, which a proxy must not see and could not reach.
fn agent(local: bool) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder();
    let config = if local { config.proxy(None) } else { config };
    config
        .tls_config(tls)
        .user_agent(format!("KeyboardGobloon/{}", crate::VERSION))
        // The services say in the answer what is wrong.
        .http_status_as_error(false)
        // The text and the key go to the address the user chose, nowhere else.
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_global(Some(Duration::from_secs(5 * 60)))
        .build()
        .new_agent()
}

/// The names in a service's list, without models that do something else than write.
fn model_names(list: &str) -> Vec<String> {
    const OTHERS: [&str; 17] = [
        "embed",
        "tts",
        "whisper",
        "image",
        "imagen",
        "audio",
        "realtime",
        "live",
        "transcribe",
        "moderation",
        "dall-e",
        "sora",
        "veo",
        "omni",
        "robotics",
        "computer-use",
        "translate",
    ];
    let list: Value = serde_json::from_str(list).unwrap_or_default();
    let mut names: Vec<String> = list["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str())
        .map(|id| id.strip_prefix("models/").unwrap_or(id).to_string())
        .filter(|id| !OTHERS.iter().any(|o| id.to_lowercase().contains(o)))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// What a service means by an answer that is not 200.
fn problem(status: u16, body: &str) -> Problem {
    let low = body.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    match status {
        401 => Problem::WrongKey,
        400 | 403 if has(&["api key", "api_key", "x-api-key"]) => Problem::WrongKey,
        402 => Problem::NoCredit,
        400 | 403 | 429 if has(&["credit", "insufficient_quota", "spend_limit"]) => {
            Problem::NoCredit
        }
        404 => Problem::NoModel,
        400 if low.contains("model") && has(&["not found", "not_found", "does not exist"]) => {
            Problem::NoModel
        }
        429 => Problem::Limit,
        500.. => Problem::Busy,
        _ => Problem::Other(message(body).unwrap_or_else(|| format!("HTTP {status}"))),
    }
}

/// The service's own words in an error, shortened.
fn message(body: &str) -> Option<String> {
    let body: Value = serde_json::from_str(body).ok()?;
    // Gemini wraps it in a list.
    let body = body.get(0).unwrap_or(&body);
    let text = body["error"]["message"]
        .as_str()
        .or_else(|| body["error"].as_str())
        .or_else(|| body["message"].as_str())?;
    Some(text.chars().take(MAX_MESSAGE).collect())
}

/// Reads a streamed answer; `Ok` only when the model finished it: a part of a text must never
/// replace the whole.
fn read(
    kind: AiService,
    stream: impl BufRead,
    stop: &AtomicBool,
    mut piece: impl FnMut(&str),
) -> Result<(), Problem> {
    for line in stream.lines() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let line = line.map_err(|_| Problem::NoConnection)?;
        // `[DONE]` is not JSON.
        let Some(data) = line
            .strip_prefix("data:")
            .and_then(|d| serde_json::from_str::<Value>(d.trim()).ok())
        else {
            continue;
        };
        if !data["error"].is_null() {
            let busy = data["error"]["type"] == "overloaded_error";
            return Err(if busy {
                Problem::Busy
            } else {
                Problem::Other(message(&data.to_string()).unwrap_or_default())
            });
        }
        let (text, end) = if kind == AiService::Claude {
            // Its thinking comes as deltas of another type.
            let delta = &data["delta"];
            let text = (delta["type"] == "text_delta").then(|| &delta["text"]);
            (text, &delta["stop_reason"])
        } else {
            let choice = &data["choices"][0];
            (Some(&choice["delta"]["content"]), &choice["finish_reason"])
        };
        if let Some(text) = text.and_then(Value::as_str).filter(|t| !t.is_empty()) {
            piece(text);
        }
        match end.as_str() {
            None => {}
            Some("stop" | "end_turn") => return Ok(()),
            Some("length" | "max_tokens") => return Err(Problem::TooLong),
            Some("refusal" | "content_filter") => return Err(Problem::Declined),
            Some(other) => return Err(Problem::Other(other.into())),
        }
    }
    Err(Problem::NoConnection)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    fn answer(kind: AiService, stream: &str) -> (String, Result<(), Problem>) {
        let mut text = String::new();
        let end = read(kind, stream.as_bytes(), &AtomicBool::new(false), |p| {
            text.push_str(p);
        });
        (text, end)
    }

    #[test]
    fn answers_are_read_whole_or_not_at_all() {
        let chat = |end: &str| {
            format!(
                ": hi\n\ndata: {{\"choices\":[{{\"delta\":{{\"content\":\"He\"}},\"finish_reason\":null}}]}}\n\n\
                 data:{{\"choices\":[{{\"delta\":{{\"content\":\"y\"}}}}]}}\n\n{end}data: [DONE]\n"
            )
        };
        let end = |r: &str| {
            chat(&format!(
                "data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"{r}\"}}]}}\n\n"
            ))
        };
        let gemini = AiService::Gemini;
        assert_eq!(answer(gemini, &end("stop")), ("Hey".into(), Ok(())));
        assert_eq!(answer(gemini, &end("length")).1, Err(Problem::TooLong));
        assert_eq!(
            answer(gemini, &end("content_filter")).1,
            Err(Problem::Declined)
        );
        // The connection broke off.
        assert_eq!(answer(gemini, &chat("")).1, Err(Problem::NoConnection));

        let claude = |r: &str| {
            format!(
                "event: message_start\ndata: {{\"type\":\"message_start\",\"message\":{{}}}}\n\n\
                 data: {{\"type\":\"content_block_delta\",\"delta\":{{\"type\":\"thinking_delta\",\"thinking\":\"hm\"}}}}\n\n\
                 data: {{\"type\":\"content_block_delta\",\"delta\":{{\"type\":\"text_delta\",\"text\":\"Hey\"}}}}\n\n\
                 data: {{\"type\":\"message_delta\",\"delta\":{{\"stop_reason\":\"{r}\"}}}}\n\n"
            )
        };
        let kind = AiService::Claude;
        assert_eq!(answer(kind, &claude("end_turn")), ("Hey".into(), Ok(())));
        assert_eq!(answer(kind, &claude("refusal")).1, Err(Problem::Declined));
        let busy = "data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"x\"}}\n";
        assert_eq!(answer(kind, busy).1, Err(Problem::Busy));
    }

    #[test]
    fn errors_are_told_apart() {
        assert_eq!(problem(401, ""), Problem::WrongKey);
        let gemini = r#"[{"error":{"code":400,"message":"API key not valid."}}]"#;
        assert_eq!(problem(400, gemini), Problem::WrongKey);
        assert_eq!(
            problem(429, r#"{"error":{"code":"credit_balance_exhausted"}}"#),
            Problem::NoCredit
        );
        // Gemini's daily free limit names billing too.
        let limit =
            r#"{"error":{"message":"Quota exceeded, check your plan and billing details"}}"#;
        assert_eq!(problem(429, limit), Problem::Limit);
        assert_eq!(problem(404, ""), Problem::NoModel);
        assert_eq!(problem(529, ""), Problem::Busy);
        assert_eq!(
            problem(400, r#"{"error":{"message":"bad field"}}"#),
            Problem::Other("bad field".into())
        );
        assert_eq!(problem(418, "<html>"), Problem::Other("HTTP 418".into()));
    }

    #[test]
    fn a_key_never_goes_over_an_open_connection() {
        let allowed = |address, key| Service::new(AiService::Custom, address, "m", key).allowed();
        assert_eq!(allowed("https://example.com/v1", "k"), Ok(()));
        assert_eq!(allowed("http://localhost:11434/v1", "k"), Ok(()));
        assert_eq!(allowed("http://127.0.0.1:1234", "k"), Ok(()));
        assert_eq!(allowed("http://[::1]:1234/v1", "k"), Ok(()));
        assert_eq!(allowed("http://192.168.0.5/v1", ""), Ok(()));
        for address in [
            "http://192.168.0.5/v1",
            "http://localhost.example.com/v1",
            "http://localhost@example.com/v1",
            "http://example.com/localhost",
        ] {
            assert_eq!(allowed(address, "k"), Err(Problem::Insecure), "{address}");
        }
        let openai = Service::new(AiService::OpenAi, "http://example.com", "m", "");
        assert_eq!(openai.allowed(), Err(Problem::NoKey));
        assert!(openai.address.starts_with("https://api.openai.com"));
    }

    #[test]
    fn addresses_are_tidied() {
        for (typed, address) in [
            (" https://a.b/v1/ ", "https://a.b/v1"),
            ("https://a.b/v1/chat/completions", "https://a.b/v1"),
            ("localhost:11434/v1", "http://localhost:11434/v1"),
            ("openrouter.ai/api/v1", "https://openrouter.ai/api/v1"),
            ("", ""),
        ] {
            assert_eq!(tidy_address(typed), address);
        }
        let name = |a| secret_name(AiService::Custom, a);
        assert_eq!(name("https://a.b/v1/"), name("https://a.b/v1"));
        assert_ne!(name("https://a.b/v1"), name("https://a.c/v1"));
    }

    #[test]
    fn every_service_gets_its_own_request() {
        let messages = json!([
            { "role": "system", "content": "Rules" },
            { "role": "user", "content": "Text" },
        ]);
        let body = |kind, extras| Service::new(kind, "", "m", "k").body(&messages, 5, extras);
        let claude = body(AiService::Claude, true);
        assert_eq!(claude["system"], "Rules");
        assert_eq!(claude["messages"].as_array().unwrap().len(), 1);
        assert_eq!(claude["output_config"]["effort"], "low");
        assert!(claude["max_tokens"].is_number());
        let openai = body(AiService::OpenAi, true);
        assert_eq!(openai["messages"].as_array().unwrap().len(), 2);
        assert_eq!(openai["reasoning_effort"], "low");
        assert!(openai["max_tokens"].is_null());
        assert!(body(AiService::OpenAi, false)["reasoning_effort"].is_null());
        assert_eq!(body(AiService::Custom, true)["max_tokens"], 4_005);
    }

    #[test]
    fn only_models_that_write_are_offered() {
        let list = r#"{"data":[{"id":"models/gemini-b"},{"id":"text-embedding-3"},{"id":"a-1"},{"id":"gpt-image-2"}]}"#;
        assert_eq!(model_names(list), ["a-1", "gemini-b"]);
        assert!(model_names("<html>").is_empty());
    }

    /// A service on this computer that gives these answers, one a connection; the requests it got.
    fn serve(answers: Vec<(u16, &'static str)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut got = Vec::new();
                let mut part = [0; 4096];
                loop {
                    let n = stream.read(&mut part).unwrap();
                    got.extend_from_slice(&part[..n]);
                    let text = String::from_utf8_lossy(&got).to_string();
                    let Some((head, rest)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length = head
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")?
                                .trim()
                                .parse()
                                .ok()
                        })
                        .unwrap_or(0);
                    if n == 0 || rest.len() >= length {
                        break;
                    }
                }
                requests.push(String::from_utf8_lossy(&got).to_string());
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nLocation: http://127.0.0.1:9/\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all((head + body).as_bytes()).unwrap();
            }
            requests
        });
        (address, thread)
    }

    const OK: &str =
        "data: {\"choices\":[{\"delta\":{\"content\":\"OK\"},\"finish_reason\":\"stop\"}]}\n\n";

    #[test]
    fn a_service_is_asked_over_http() {
        let (address, server) = serve(vec![(200, OK), (200, r#"{"data":[{"id":"m"}]}"#)]);
        let service = Service::new(AiService::Custom, &address, "m", "secret");
        assert_eq!(service.check(), Ok(()));
        assert_eq!(service.models(), Ok(vec!["m".to_string()]));
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("POST /v1/chat/completions "));
        assert!(
            requests[0]
                .to_lowercase()
                .contains("authorization: bearer secret")
        );
        assert!(requests[1].starts_with("GET /v1/models "));
    }

    #[test]
    fn a_model_that_refuses_the_extras_is_asked_without() {
        let refused = r#"{"error":{"message":"Unknown parameter: reasoning_effort"}}"#;
        let (address, server) = serve(vec![(400, refused), (200, OK)]);
        let mut service = Service::new(AiService::OpenAi, "", "m", "k");
        service.address = address;
        assert_eq!(service.check(), Ok(()));
        let requests = server.join().unwrap();
        assert!(requests[0].contains("reasoning_effort"));
        assert!(!requests[1].contains("reasoning_effort"));
    }

    #[test]
    fn redirects_are_not_followed() {
        let (address, server) = serve(vec![(307, "")]);
        let service = Service::new(AiService::Custom, &address, "m", "k");
        assert!(service.check().is_err());
        assert_eq!(server.join().unwrap().len(), 1);
    }
}
