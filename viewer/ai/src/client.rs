//! Talks to a language model: Claude through Anthropic's SDK, everything else through the
//! `/chat/completions` interface that OpenAI, Mistral, xAI, Ollama, LM Studio and llama.cpp share.

use std::net::IpAddr;
use std::time::Duration;

use anthropic::types::messages::{
    JsonOutputFormat, MessageCreateParams, MessageParam, OutputConfig, StopReason,
};
use anthropic::types::models::ModelListParams;
use anthropic::{ApiErrorKind, CallError, StreamError};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::{Host, Url};

use crate::{Error, Result};

const CONNECT: Duration = Duration::from_secs(15);
/// A local model may work on one answer for minutes without sending anything.
const SILENCE: Duration = Duration::from_secs(20 * 60);
const MAX_TOKENS: i64 = 32_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Local,
    Anthropic,
    OpenAi,
    Mistral,
    Xai,
}

impl Kind {
    fn base(self) -> &'static str {
        match self {
            Kind::Local => "",
            Kind::Anthropic => "https://api.anthropic.com",
            Kind::OpenAi => "https://api.openai.com/v1",
            Kind::Mistral => "https://api.mistral.ai/v1",
            Kind::Xai => "https://api.grok.com/v1",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Only for [`Kind::Local`].
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub model: String,
    /// The key itself is kept elsewhere.
    #[serde(default)]
    pub has_key: bool,
}

impl Service {
    /// Whether texts stay on this computer or in the network at home or at work.
    pub fn is_private(&self) -> bool {
        self.kind == Kind::Local && Url::parse(&self.url).is_ok_and(|u| is_private(&u))
    }
}

fn is_private(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => private_ip(ip.into()),
        Some(Host::Ipv6(ip)) => private_ip(ip.into()),
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            const LOCAL: &[&str] = &[".local", ".localhost", ".lan", ".home.arpa", ".internal", ".fritz.box"];
            !name.contains('.') || name == "fritz.box" || LOCAL.iter().any(|end| name.ends_with(end))
        }
        None => false,
    }
}

fn private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Accepts what people type: `localhost:11434`, with or without `/v1`.
pub fn server_url(typed: &str) -> Result<String> {
    let typed = typed.trim().trim_end_matches('/');
    let full = if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("http://{typed}")
    };
    let mut url = Url::parse(&full).map_err(|_| Error::Address)?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err(Error::Address);
    }
    if url.path() == "/" {
        url.set_path("/v1");
    }
    Ok(url.to_string())
}

/// Lengths in characters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Room {
    /// Text to clean up with one question.
    pub clean: usize,
    /// Text to show along with it, so that the model knows what it is about.
    pub around: usize,
    /// Text to compile with one question.
    pub compile: usize,
}

impl Room {
    /// Question and answer share the window. German has three to four characters per token.
    fn local(tokens: usize) -> Self {
        const INSTRUCTIONS: usize = 1_000;
        let all = tokens.saturating_sub(INSTRUCTIONS).max(400) * 3;
        // Small models overlook more in long portions, so these end somewhere even in a large window.
        let clean = (all / 5).min(2_000);
        Self {
            clean,
            // The portion itself is there twice more: as the question and as the answer.
            around: (all - clean * 5 / 2).min(24_000),
            compile: (all * 2 / 5).min(8_000),
        }
    }
}

pub struct Client {
    inner: Inner,
    kind: Kind,
    model: String,
}

enum Inner {
    Claude(anthropic::Client),
    Chat {
        http: reqwest::Client,
        base: String,
        key: Option<String>,
    },
}

impl Client {
    pub fn new(service: &Service, key: Option<String>) -> Result<Self> {
        let base = match service.kind {
            Kind::Local => service.url.trim_end_matches('/'),
            kind => kind.base(),
        };
        Self::at(base, service, key)
    }

    fn at(base: &str, service: &Service, key: Option<String>) -> Result<Self> {
        let setup = |e: &dyn std::fmt::Display| Error::Other(e.to_string());
        let inner = if service.kind == Kind::Anthropic {
            let client = anthropic::Client::builder()
                .api_key(key.ok_or(Error::Key)?)
                .base_url(base)
                .connect_timeout(CONNECT)
                .timeout(SILENCE)
                .build()
                .map_err(|e| setup(&e))?;
            Inner::Claude(client)
        } else {
            let mut http = reqwest::Client::builder()
                .connect_timeout(CONNECT)
                .read_timeout(SILENCE)
                // Texts and keys go to the chosen address only.
                .redirect(reqwest::redirect::Policy::none());
            if service.is_private() {
                http = http.no_proxy();
            }
            Inner::Chat {
                http: http.build().map_err(|e| setup(&e))?,
                base: base.to_owned(),
                key,
            }
        };
        Ok(Self {
            inner,
            kind: service.kind,
            model: service.model.clone(),
        })
    }

    /// How much text fits into one question. Local servers often run with a small context window.
    pub(crate) async fn room(&self) -> Room {
        if self.kind == Kind::Local {
            // The least that Ollama starts with.
            Room::local(self.context().await.unwrap_or(4_096))
        } else {
            Room { clean: 16_000, around: 60_000, compile: 48_000 }
        }
    }

    /// The context window, in tokens, with which a local server runs the model. The common
    /// interface has no word for it, so this asks each server in its own way.
    async fn context(&self) -> Option<usize> {
        let Inner::Chat { http, base, key } = &self.inner else { return None };
        let root = Url::parse(base.strip_suffix("/v1").unwrap_or(base)).ok()?;
        let at = |path: &[&str]| {
            let mut url = root.clone();
            url.path_segments_mut().ok()?.pop_if_empty().extend(path);
            Some(url)
        };
        let get = async |url: Url| send(http.get(url).timeout(CONNECT), key).await.ok();
        let number = |v: &Value| v.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| *n > 0);

        // Ollama tells it for loaded models only.
        let running = async || get(at(&["api", "ps"])?).await?["models"].as_array().cloned();
        if let Some(mut models) = running().await {
            let ours = |m: &&Value| [&m["model"], &m["name"]].contains(&&json!(self.model));
            if !models.iter().any(|m| ours(&m)) {
                let load = http.post(at(&["api", "generate"])?).json(&json!({ "model": self.model, "stream": false }));
                send(load, key).await.ok()?;
                models = running().await?;
            }
            return number(&models.iter().find(ours)?["context_length"]);
        }
        // llama.cpp
        let mut props = at(&["props"])?;
        props.query_pairs_mut().append_pair("model", &self.model);
        if let Some(found) = get(props).await.and_then(|p| number(&p["default_generation_settings"]["n_ctx"])) {
            return Some(found);
        }
        // LM Studio
        let model = get(at(&["api", "v0", "models", &self.model])?).await?;
        number(&model["loaded_context_length"])
    }

    /// Names of the models on offer. Also shows whether address and key are right.
    pub async fn models(&self) -> Result<Vec<String>> {
        match &self.inner {
            Inner::Claude(client) => {
                let mut pages = client.models().list(ModelListParams::new()).auto_pager();
                let mut names = Vec::new();
                while let Some(model) = pages.try_next().await.map_err(claude_error)? {
                    names.push(model.id);
                }
                Ok(names)
            }
            Inner::Chat { http, base, key } => {
                let reply = send(http.get(format!("{base}/models")), key).await?;
                let list = reply["data"].as_array().ok_or(Error::NoModelServer)?;
                let mut names: Vec<String> = list
                    .iter()
                    .filter(|m| m["capabilities"]["completion_chat"] != json!(false))
                    .filter_map(|m| m["id"].as_str())
                    .filter(|id| writes_text(id))
                    .map(str::to_owned)
                    .collect();
                names.sort();
                names.dedup();
                Ok(names)
            }
        }
    }

    /// One question, one answer in the shape of `schema`.
    pub(crate) async fn ask(&self, system: &str, user: &str, schema: &Value) -> Result<Value> {
        let text = match &self.inner {
            Inner::Claude(client) => {
                let format = JsonOutputFormat::new(schema.clone());
                let question = [MessageParam::user(user)];
                let params = MessageCreateParams::new(self.model.as_str(), question, MAX_TOKENS)
                    .system(system)
                    .output_config(OutputConfig::new().format(format));
                let stream = client.messages().create_stream(params).accumulate();
                let message = stream.await.map_err(claude_error)?;
                let message = message.final_message().await.map_err(stream_error)?;
                match &message.stop_reason {
                    Some(StopReason::Refusal) => return Err(Error::Refused),
                    Some(StopReason::MaxTokens) => return Err(Error::CutOff),
                    Some(StopReason::EndTurn) => message.text().to_string(),
                    _ => return Err(Error::Unusable),
                }
            }
            Inner::Chat { http, base, key } => {
                let url = format!("{base}/chat/completions");
                let mut body = json!({
                    "model": self.model,
                    "messages": [
                        { "role": "system", "content": system },
                        { "role": "user", "content": user },
                    ],
                    "response_format": {
                        "type": "json_schema",
                        "json_schema": { "name": "answer", "strict": true, "schema": schema },
                    },
                });
                if self.kind == Kind::Local {
                    // Small tasks: thinking first takes local models many minutes.
                    body["reasoning_effort"] = json!("none");
                    // Servers default to values for chatting: varied, and repetitions punished. Here
                    // most of the words have to come back unchanged.
                    body["temperature"] = json!(0);
                    body["presence_penalty"] = json!(0);
                }
                let mut reply = send(http.post(&url).json(&body), key).await;
                // Not every local server knows these; the prompt asks for JSON as well.
                for field in ["reasoning_effort", "response_format"] {
                    let rejected = matches!(reply, Err(Error::Status { code: 400 | 422 | 501, .. }));
                    if self.kind == Kind::Local && rejected {
                        body.as_object_mut().expect("is an object").remove(field);
                        reply = send(http.post(&url).json(&body), key).await;
                    }
                }
                chat_text(&reply?["choices"][0])?
            }
        };
        json_in(&text).ok_or(Error::Unusable)
    }
}

/// OpenAI lists models for speech, pictures and search next to those for text.
fn writes_text(id: &str) -> bool {
    const OTHER: &[&str] = &[
        "embed", "whisper", "tts", "image", "dall-e", "moderation", "realtime", "audio", "transcribe",
        "ocr", "sora", "video", "rerank",
    ];
    let id = id.to_lowercase();
    !OTHER.iter().any(|o| id.contains(o))
}

async fn send(request: reqwest::RequestBuilder, key: &Option<String>) -> Result<Value> {
    let request = match key {
        Some(key) => request.bearer_auth(key),
        None => request,
    };
    let reply = request.send().await.map_err(http_error)?;
    let status = reply.status();
    let body = reply.text().await.map_err(http_error)?;
    if status.is_success() {
        return serde_json::from_str(&body).map_err(|_| Error::NoModelServer);
    }
    if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
        return Err(Error::Key);
    }
    let parsed: Value = serde_json::from_str(&body).unwrap_or_default();
    let message = [&parsed["error"]["message"], &parsed["error"], &parsed["message"]]
        .into_iter()
        .find_map(Value::as_str)
        .unwrap_or(status.canonical_reason().unwrap_or_default());
    if status == StatusCode::BAD_REQUEST && message.contains("context") && message.contains("exceed") {
        return Err(Error::CutOff);
    }
    Err(Error::Status {
        code: status.as_u16(),
        message: message.chars().take(300).collect(),
    })
}

fn http_error(e: reqwest::Error) -> Error {
    if e.is_timeout() || e.is_connect() || e.is_request() || e.is_body() {
        Error::Unreachable
    } else {
        Error::Other(e.without_url().to_string())
    }
}

fn claude_error(e: CallError) -> Error {
    match e {
        CallError::Timeout(_) | CallError::Connection(_) => Error::Unreachable,
        CallError::Api(e) if matches!(e.kind(), ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied) => {
            Error::Key
        }
        e => Error::Other(e.to_string()),
    }
}

fn stream_error(e: StreamError) -> Error {
    match e {
        StreamError::Timeout(_) | StreamError::Connection(_) => Error::Unreachable,
        e => Error::Other(e.to_string()),
    }
}

fn chat_text(choice: &Value) -> Result<String> {
    match choice["finish_reason"].as_str() {
        Some("length" | "model_length") => return Err(Error::CutOff),
        Some("content_filter") => return Err(Error::Refused),
        _ => {}
    }
    let message = &choice["message"];
    if message["refusal"].as_str().is_some_and(|r| !r.is_empty()) {
        return Err(Error::Refused);
    }
    match &message["content"] {
        Value::String(text) => Ok(text.clone()),
        // Mistral's reasoning models answer in parts.
        Value::Array(parts) => Ok(parts.iter().filter_map(|p| p["text"].as_str()).collect()),
        _ => Err(Error::Unusable),
    }
}

/// Finds the JSON object in an answer that may also hold thoughts or a code fence.
fn json_in(text: &str) -> Option<Value> {
    let text = text.rsplit_once("</think>").map_or(text, |(_, answer)| answer);
    let object = text.get(text.find('{')?..=text.rfind('}')?)?;
    serde_json::from_str(object).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    pub fn service(kind: Kind, url: &str) -> Service {
        Service {
            id: "s".into(),
            name: "S".into(),
            kind,
            url: url.into(),
            model: "m".into(),
            has_key: false,
        }
    }

    pub type Requests = Arc<Mutex<Vec<String>>>;

    /// A server that gives each request the next of these answers.
    pub async fn server(answers: Vec<(u16, &'static str, String)>) -> (String, Requests) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = Requests::default();
        let log = seen.clone();
        tokio::spawn(async move {
            for (status, kind, body) in answers {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut raw = Vec::new();
                let mut buf = [0; 4096];
                loop {
                    let n = socket.read(&mut buf).await.unwrap();
                    raw.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&raw).into_owned();
                    let Some((head, sent)) = text.split_once("\r\n\r\n") else { continue };
                    let length = head.lines().find_map(|l| {
                        let (name, value) = l.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
                    });
                    if n == 0 || sent.len() >= length.unwrap_or(0) {
                        log.lock().unwrap().push(text);
                        break;
                    }
                }
                let head = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                socket.write_all((head + &body).as_bytes()).await.unwrap();
            }
        });
        (base, seen)
    }

    pub fn chat(content: &str) -> (u16, &'static str, String) {
        let body = json!({"choices":[{"finish_reason":"stop","message":{"content":content}}]});
        (200, "application/json", body.to_string())
    }

    #[test]
    fn tells_private_addresses_from_public_ones() {
        for url in ["http://localhost:1234/v1", "http://192.168.1.5/v1", "http://[::1]/v1", "http://keller:80", "http://mac.local", "http://nas.fritz.box"] {
            assert!(service(Kind::Local, url).is_private(), "{url}");
        }
        for url in ["https://api.example.com/v1", "http://8.8.8.8/v1", "http://notlocal.com", "http://localhost.evil.com", ""] {
            assert!(!service(Kind::Local, url).is_private(), "{url}");
        }
        assert!(!service(Kind::OpenAi, "http://localhost").is_private());
    }

    #[test]
    fn completes_typed_addresses() {
        assert_eq!(server_url(" localhost:11434 ").unwrap(), "http://localhost:11434/v1");
        assert_eq!(server_url("http://nas:8080/v1/").unwrap(), "http://nas:8080/v1");
        assert_eq!(server_url("https://x.de/api").unwrap(), "https://x.de/api");
        assert!(server_url("").is_err() && server_url("ftp://x").is_err());
    }

    #[test]
    fn finds_json_between_thoughts_and_fences() {
        let answer = "<think>{hm}</think>\n```json\n{\"a\": 1}\n```";
        assert_eq!(json_in(answer), Some(json!({"a": 1})));
        assert_eq!(json_in("Gern!"), None);
    }

    #[tokio::test]
    async fn lists_text_models_and_reports_a_wrong_key() {
        let list = r#"{"data":[{"id":"b"},{"id":"text-embedding-3"},{"id":"a"},{"id":"c","capabilities":{"completion_chat":false}}]}"#;
        let (base, seen) = server(vec![
            (200, "application/json", list.into()),
            (401, "application/json", "{}".into()),
        ])
        .await;
        let client = Client::at(&base, &service(Kind::Mistral, ""), Some("k1".into())).unwrap();
        assert_eq!(client.models().await.unwrap(), ["a", "b"]);
        assert!(seen.lock().unwrap()[0].to_lowercase().contains("authorization: bearer k1"));
        assert!(matches!(client.models().await, Err(Error::Key)));
        let gone = Client::new(&service(Kind::Local, "http://127.0.0.1:1/v1"), None).unwrap();
        assert!(matches!(gone.models().await, Err(Error::Unreachable)));
    }

    #[tokio::test]
    async fn asks_again_without_extras_that_a_local_server_rejects() {
        let (base, seen) = server(vec![
            (400, "application/json", "{}".into()),
            (400, "application/json", "{}".into()),
            chat("{\"x\":1}"),
        ])
        .await;
        let client = Client::new(&service(Kind::Local, &base), None).unwrap();
        assert_eq!(client.ask("s", "u", &json!({})).await.unwrap(), json!({"x": 1}));
        let seen = seen.lock().unwrap();
        let has = |i: usize, field: &str| seen[i].contains(field);
        assert!(has(0, "reasoning_effort") && has(0, "response_format"));
        assert!(!has(1, "reasoning_effort") && has(1, "response_format"));
        assert!(!has(2, "response_format"));
    }

    #[tokio::test]
    async fn asks_local_servers_for_their_context_window() {
        let json = |body: &str| (200, "application/json", body.to_owned());
        let none = || (404, "text/plain", "not found".to_owned());
        let at = async |answers| {
            let (base, seen) = server(answers).await;
            let found = Client::new(&service(Kind::Local, &base), None).unwrap().context().await;
            let asked: Vec<String> = seen.lock().unwrap().iter().map(|r| r.lines().next().unwrap().to_owned()).collect();
            (found, asked)
        };
        // Ollama, with the model not loaded yet.
        let loaded = r#"{"models":[{"model":"other","context_length":1},{"model":"m","name":"m","context_length":8192}]}"#;
        let (found, asked) = at(vec![json(r#"{"models":[]}"#), json("{}"), json(loaded)]).await;
        assert_eq!(found, Some(8192));
        assert_eq!(asked, ["GET /api/ps HTTP/1.1", "POST /api/generate HTTP/1.1", "GET /api/ps HTTP/1.1"]);
        // llama.cpp
        let (found, asked) = at(vec![none(), json(r#"{"default_generation_settings":{"n_ctx":32768}}"#)]).await;
        assert_eq!((found, asked[1].as_str()), (Some(32768), "GET /props?model=m HTTP/1.1"));
        // LM Studio
        let (found, _) = at(vec![none(), none(), json(r#"{"loaded_context_length":16384}"#)]).await;
        assert_eq!(found, Some(16384));
        assert_eq!(at(vec![none(), none(), none()]).await.0, None);
    }

    #[test]
    fn question_and_answer_fit_into_the_window() {
        for tokens in [2_048, 4_096, 8_192, 32_768] {
            let room = Room::local(tokens);
            let budget = (tokens - 1_000) * 3;
            assert!(room.clean >= 600 && room.around >= room.clean);
            assert!(room.around + room.clean * 5 / 2 <= budget && room.compile * 5 / 2 <= budget);
        }
        assert_eq!(Room::local(32_768), Room { clean: 2_000, around: 24_000, compile: 8_000 });
    }

    #[tokio::test]
    async fn asks_claude() {
        let events = [
            json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"m","content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":1,"output_tokens":1}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"{\"x\":2}"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":5}}),
            json!({"type":"message_stop"}),
        ];
        let body: String = events
            .iter()
            .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
            .collect();
        let (base, seen) = server(vec![(200, "text/event-stream", body)]).await;
        let base = base.trim_end_matches("/v1");
        let client = Client::at(base, &service(Kind::Anthropic, ""), Some("k2".into())).unwrap();
        assert_eq!(client.ask("s", "u", &json!({"type":"object"})).await.unwrap(), json!({"x": 2}));
        let seen = seen.lock().unwrap();
        assert!(seen[0].starts_with("POST /v1/messages ") && seen[0].contains("authorization: Bearer k2"));
        assert!(seen[0].contains("json_schema"));
    }
}
