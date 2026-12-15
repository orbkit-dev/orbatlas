// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

const ENDPOINT: &str = "https://openrouter.ai/api/v1/chat/completions";
const BODY_LIMIT: u64 = 4 * 1024 * 1024;

/// Only this boundary performs HTTP. A fake returns completion bytes in tests.
pub(super) trait Transport {
    fn complete(&self, request: &Value) -> Result<String, Failure>;
}

#[derive(Debug)]
pub(super) enum Failure {
    Http(u16),
    Connection,
    Body,
    BodySize,
    Timeout(Duration),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(status) => write!(f, "OpenRouter HTTP {status}"),
            Self::Connection => f.write_str("OpenRouter connection failed"),
            Self::Body => f.write_str("OpenRouter response could not be read"),
            Self::BodySize => f.write_str("OpenRouter response exceeds size limit (4 MiB)"),
            Self::Timeout(limit) => write!(
                f,
                "OpenRouter request timed out (limit {} s)",
                limit.as_secs_f64()
            ),
        }
    }
}

// Deliberately no Debug: credentials must never enter a log or a file.
pub(super) struct OpenRouter {
    key: String,
    timeout: Duration,
}

impl OpenRouter {
    pub(super) fn from_env(timeout: Duration) -> Result<Self, String> {
        Self::with_key(std::env::var("OPENROUTER_API_KEY").ok(), timeout)
    }

    fn with_key(key: Option<String>, timeout: Duration) -> Result<Self, String> {
        let key = key
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or("OPENROUTER_API_KEY must be set to a nonempty ASCII token in the environment")?;
        Ok(Self { key, timeout })
    }

    fn authorization(&self) -> ureq::http::HeaderValue {
        let mut header = ureq::http::HeaderValue::from_str(&format!("Bearer {}", self.key))
            .expect("key validated");
        header.set_sensitive(true);
        header
    }
}

impl OpenRouter {
    fn failure(&self, error: ureq::Error, body: bool) -> Failure {
        match error {
            ureq::Error::Timeout(_) => Failure::Timeout(self.timeout),
            ureq::Error::Io(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {
                Failure::Timeout(self.timeout)
            }
            ureq::Error::BodyExceedsLimit(_) => Failure::BodySize,
            ureq::Error::StatusCode(status) => Failure::Http(status),
            _ if body => Failure::Body,
            _ => Failure::Connection,
        }
    }

    fn complete_at(
        &self,
        request: &Value,
        endpoint: &str,
        https_only: bool,
    ) -> Result<String, Failure> {
        let config = ureq::Agent::config_builder()
            .https_only(https_only)
            .max_redirects(0)
            .timeout_global(Some(self.timeout))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let mut response = agent
            .post(endpoint)
            .header("Authorization", self.authorization())
            .send_json(request)
            .map_err(|e| self.failure(e, false))?;
        if !response.status().is_success() {
            return Err(Failure::Http(response.status().as_u16()));
        }
        self.read_body(response.body_mut())
    }

    fn read_body(&self, body: &mut ureq::Body) -> Result<String, Failure> {
        // ureq's limiter errors when exhausted, even for an exactly-limit body.
        // Read one extra byte so the size error really means the limit was exceeded.
        let text = body
            .with_config()
            .limit(BODY_LIMIT + 1)
            .read_to_string()
            .map_err(|e| self.failure(e, true))?;
        if text.len() as u64 > BODY_LIMIT {
            Err(Failure::BodySize)
        } else {
            Ok(text)
        }
    }
}

impl Transport for OpenRouter {
    fn complete(&self, request: &Value) -> Result<String, Failure> {
        self.complete_at(request, ENDPOINT, true)
    }
}

#[derive(Deserialize)]
pub(super) struct Completion {
    choices: Vec<CompletionChoice>,
}
#[derive(Deserialize)]
struct CompletionChoice {
    message: Message,
    finish_reason: String,
}
#[derive(Deserialize)]
struct Message {
    content: Option<String>,
    refusal: Option<String>,
}
#[derive(Deserialize)]
struct Usage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    total_tokens: Option<u64>,
    prompt_tokens_details: Option<Cache>,
}
#[derive(Deserialize)]
struct Cache {
    cached_tokens: Option<u64>,
    cache_write_tokens: Option<u64>,
}

impl Completion {
    pub(super) fn answer(&self) -> Result<&str, String> {
        let [choice] = self.choices.as_slice() else {
            return Err("OpenRouter must return exactly one choice".into());
        };
        if choice.message.refusal.is_some() {
            return Err("model refused the request".into());
        }
        if choice.finish_reason != "stop" {
            return Err(
                "model did not finish normally (truncated, filtered or tool response)".into(),
            );
        }
        choice
            .message
            .content
            .as_deref()
            .ok_or_else(|| "model returned no answer content".into())
    }
}

pub(super) fn usage_report(value: &Value) -> String {
    let number = |n: Option<u64>| n.map_or_else(|| "unknown".into(), |n| n.to_string());
    let usage = value
        .get("usage")
        .and_then(|u| serde_json::from_value::<Usage>(u.clone()).ok());
    let u = usage.as_ref();
    let cache = u.and_then(|u| u.prompt_tokens_details.as_ref());
    format!(
        "tokens: prompt={} completion={} total={}; provider cache: hit_tokens={} write_tokens={}",
        number(u.and_then(|u| u.prompt_tokens)),
        number(u.and_then(|u| u.completion_tokens)),
        number(u.and_then(|u| u.total_tokens)),
        number(cache.and_then(|c| c.cached_tokens)),
        number(cache.and_then(|c| c.cache_write_tokens))
    )
}

/// Validate the entire assistant turn before dispatching any calls. Keep its ids
/// and arguments unchanged when replaying it alongside MCP tool results.
pub(super) fn tool_message(value: Value) -> Result<Value, String> {
    let choices = value["choices"]
        .as_array()
        .ok_or("completion has no choices")?;
    let [choice] = choices.as_slice() else {
        return Err("OpenRouter must return exactly one choice".into());
    };
    let message = &choice["message"];
    if !message.is_object()
        || message.get("role").is_some_and(|role| role != "assistant")
        || (!message["content"].is_null() && !message["content"].is_string())
    {
        return Err("malformed assistant tool message".into());
    }
    if !message["refusal"].is_null() {
        return Err("model refused the tool request".into());
    }
    if choice["finish_reason"] != "tool_calls" {
        return Err(
            "escalation must finish with tool calls (no text, truncation or filtering)".into(),
        );
    }
    let calls = message["tool_calls"]
        .as_array()
        .filter(|c| !c.is_empty())
        .ok_or("escalation returned no tool calls")?;
    let mut ids = std::collections::BTreeSet::new();
    for call in calls {
        let id = call["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("tool call has no id")?;
        if !ids.insert(id)
            || call["type"] != "function"
            || call["function"]["name"]
                .as_str()
                .is_none_or(|s| s.is_empty())
            || !call["function"]["arguments"].is_string()
        {
            return Err("malformed or duplicate tool call".into());
        }
    }
    // Providers may require reasoning metadata (for example signed tool reasoning)
    // to accompany the next turn. Replay the assistant message without discarding it.
    let mut message = message.clone();
    message["role"] = "assistant".into();
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_tool_turn_preserves_ids_and_rejects_partial_responses_with_valid_control() {
        let valid = serde_json::json!({"choices":[{"finish_reason":"tool_calls","message":{
            "role":"assistant","content":null,"reasoning_details":[{"type":"reasoning.text","text":"synthetic reasoning"}],"tool_calls":[{"id":"unchanged-id","type":"function",
                "function":{"name":"function_steps","arguments":"{}"}}]}}]});
        let message = tool_message(valid.clone()).unwrap();
        assert_eq!(message, valid["choices"][0]["message"]);
        // The typed-answer path retains its refusal of tool responses.
        assert!(serde_json::from_value::<Completion>(valid.clone())
            .unwrap()
            .answer()
            .is_err());
        for reason in ["stop", "length", "content_filter", "error"] {
            let mut broken = valid.clone();
            broken["choices"][0]["finish_reason"] = reason.into();
            assert!(tool_message(broken).is_err());
        }
        for (key, value) in [
            ("refusal", Value::from("cannot comply")),
            ("role", Value::from("tool")),
            ("content", serde_json::json!({"invalid":"content"})),
            ("tool_calls", Value::Null),
            ("tool_calls", serde_json::json!([])),
        ] {
            let mut broken = valid.clone();
            broken["choices"][0]["message"][key] = value;
            assert!(tool_message(broken).is_err());
        }
        let mut duplicate = valid.clone();
        let call = duplicate["choices"][0]["message"]["tool_calls"][0].clone();
        duplicate["choices"][0]["message"]["tool_calls"]
            .as_array_mut()
            .unwrap()
            .push(call);
        assert!(tool_message(duplicate).is_err());
        let mut malformed = valid;
        malformed["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"] =
            serde_json::json!({});
        assert!(tool_message(malformed).is_err());
    }

    #[test]
    fn body_reader_preserves_timeout_size_and_read_errors_with_success_control() {
        struct FailedRead(bool);
        impl std::io::Read for FailedRead {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(if self.0 {
                    ureq::Error::Timeout(ureq::Timeout::Global).into_io()
                } else {
                    std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "synthetic failure")
                })
            }
        }
        let router =
            OpenRouter::with_key(Some("synthetic-token".into()), Duration::from_secs(900)).unwrap();
        let mut timeout = ureq::Body::builder().reader(FailedRead(true));
        assert_eq!(
            router.read_body(&mut timeout).unwrap_err().to_string(),
            "OpenRouter request timed out (limit 900 s)"
        );
        let mut broken = ureq::Body::builder().reader(FailedRead(false));
        assert_eq!(
            router.read_body(&mut broken).unwrap_err().to_string(),
            "OpenRouter response could not be read"
        );
        let mut oversize = ureq::Body::builder().data(vec![b'x'; 4 * 1024 * 1024 + 1]);
        assert_eq!(
            router.read_body(&mut oversize).unwrap_err().to_string(),
            "OpenRouter response exceeds size limit (4 MiB)"
        );
        // Control: the same body reader accepts small responses and exactly the limit.
        for size in [2, 4 * 1024 * 1024] {
            let mut good = ureq::Body::builder().data(vec![b'x'; size]);
            assert_eq!(router.read_body(&mut good).unwrap().len(), size);
        }
    }

    #[test]
    fn credentials_are_memory_only_and_sensitive_with_controls() {
        let router =
            OpenRouter::with_key(Some("invented-test-token".into()), Duration::from_secs(600))
                .unwrap();
        let header = router.authorization();
        assert_eq!(header.to_str().unwrap(), "Bearer invented-test-token");
        assert!(!format!("{header:?}").contains("invented-test-token"));
        let mut control = header.clone();
        control.set_sensitive(false);
        assert!(format!("{control:?}").contains("invented-test-token"));
        for key in [
            None,
            Some("".into()),
            Some("bad\nkey".into()),
            Some("bad key".into()),
        ] {
            let error = OpenRouter::with_key(key, Duration::from_secs(600))
                .err()
                .unwrap();
            assert!(error.contains("OPENROUTER_API_KEY"));
            assert!(!error.contains("bad"));
        }
        assert_eq!(Failure::Http(401).to_string(), "OpenRouter HTTP 401");
    }
}

#[cfg(test)]
mod http_tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    enum Response {
        Good,
        BeforeHeaders,
        DuringBody,
        Oversize,
        BrokenBody,
    }

    fn server(response: Response) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut size = 0;
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    size = value.trim().parse::<usize>().unwrap();
                }
            }
            reader.read_exact(&mut vec![0; size]).unwrap();
            drop(reader);
            if matches!(response, Response::BeforeHeaders) {
                thread::sleep(Duration::from_millis(1500));
                return;
            }
            let body = if matches!(response, Response::Oversize) {
                "x".repeat(4 * 1024 * 1024 + 1)
            } else {
                "{}".into()
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.flush().unwrap();
            if matches!(response, Response::DuringBody) {
                thread::sleep(Duration::from_millis(1500));
                return;
            }
            if matches!(response, Response::BrokenBody) {
                return;
            }
            // A limit failure may close the socket before all oversize bytes are sent.
            let _ = stream.write_all(body.as_bytes());
        });
        (endpoint, handle)
    }

    #[test]
    fn stalled_headers_and_body_name_timeout_limit_with_in_time_control() {
        for response in [Response::BeforeHeaders, Response::DuringBody] {
            let (endpoint, server) = server(response);
            let router =
                OpenRouter::with_key(Some("synthetic-token".into()), Duration::from_secs(1))
                    .unwrap();
            let error = router
                .complete_at(&serde_json::json!({}), &endpoint, false)
                .unwrap_err();
            assert!(matches!(error, Failure::Timeout(_)), "{error}");
            assert_eq!(
                error.to_string(),
                "OpenRouter request timed out (limit 1 s)"
            );
            server.join().unwrap();
        }
        let (endpoint, server) = server(Response::Good);
        let router =
            OpenRouter::with_key(Some("synthetic-token".into()), Duration::from_secs(1)).unwrap();
        assert_eq!(
            router
                .complete_at(&serde_json::json!({}), &endpoint, false)
                .unwrap(),
            "{}"
        );
        server.join().unwrap();
    }

    #[test]
    fn oversize_and_broken_bodies_have_distinct_errors_with_small_body_control() {
        let router =
            OpenRouter::with_key(Some("synthetic-token".into()), Duration::from_secs(5)).unwrap();
        for (response, expected) in [
            (
                Response::Oversize,
                "OpenRouter response exceeds size limit (4 MiB)",
            ),
            (
                Response::BrokenBody,
                "OpenRouter response could not be read",
            ),
        ] {
            let (endpoint, server) = server(response);
            let error = router
                .complete_at(&serde_json::json!({}), &endpoint, false)
                .unwrap_err();
            assert_eq!(error.to_string(), expected);
            server.join().unwrap();
        }
        let (endpoint, server) = server(Response::Good);
        assert_eq!(
            router
                .complete_at(&serde_json::json!({}), &endpoint, false)
                .unwrap(),
            "{}"
        );
        server.join().unwrap();
    }
}
