// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use serde::Deserialize;
use serde_json::Value;

const ENDPOINT: &str = "https://openrouter.ai/api/v1/chat/completions";

/// Only this boundary performs HTTP. A fake returns completion bytes in tests.
pub(super) trait Transport {
    fn complete(&self, request: &Value) -> Result<String, Failure>;
}

#[derive(Debug)]
pub(super) enum Failure {
    Http(u16),
    Connection,
    Body,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(status) => write!(f, "OpenRouter HTTP {status}"),
            Self::Connection => f.write_str("OpenRouter connection failed"),
            Self::Body => f.write_str("OpenRouter response could not be read (limit 4 MiB)"),
        }
    }
}

// Deliberately no Debug: credentials must never enter a log or a file.
pub(super) struct OpenRouter {
    key: String,
}

impl OpenRouter {
    pub(super) fn from_env() -> Result<Self, String> {
        Self::with_key(std::env::var("OPENROUTER_API_KEY").ok())
    }

    fn with_key(key: Option<String>) -> Result<Self, String> {
        let key = key
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or("OPENROUTER_API_KEY must be set to a nonempty ASCII token in the environment")?;
        Ok(Self { key })
    }

    fn authorization(&self) -> ureq::http::HeaderValue {
        let mut header = ureq::http::HeaderValue::from_str(&format!("Bearer {}", self.key))
            .expect("key validated");
        header.set_sensitive(true);
        header
    }
}

impl Transport for OpenRouter {
    fn complete(&self, request: &Value) -> Result<String, Failure> {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(std::time::Duration::from_secs(180)))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let mut response = agent
            .post(ENDPOINT)
            .header("Authorization", self.authorization())
            .send_json(request)
            .map_err(|e| match e {
                ureq::Error::StatusCode(status) => Failure::Http(status),
                _ => Failure::Connection,
            })?;
        if !response.status().is_success() {
            return Err(Failure::Http(response.status().as_u16()));
        }
        response
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_string()
            .map_err(|_| Failure::Body)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_are_memory_only_and_sensitive_with_controls() {
        let router = OpenRouter::with_key(Some("invented-test-token".into())).unwrap();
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
            let error = OpenRouter::with_key(key).err().unwrap();
            assert!(error.contains("OPENROUTER_API_KEY"));
            assert!(!error.contains("bad"));
        }
        assert_eq!(Failure::Http(401).to_string(), "OpenRouter HTTP 401");
    }
}
