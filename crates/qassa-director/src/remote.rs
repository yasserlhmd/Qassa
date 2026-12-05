//! "Use my own key": the same questions sent to an AI service the person
//! chose (anything that speaks the OpenAI chat format: OpenAI, OpenRouter,
//! Groq, DeepSeek, Gemini's compatible address, or Ollama and LM Studio on
//! this computer). Only the transcript text is sent, never sound or picture.
//! The answer goes through the same checks as the built-in model's.

use crate::llm::ThinkError;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    /// Like `https://api.openai.com/v1` or `http://localhost:11434/v1`.
    pub base_url: String,
    /// Empty for local servers that need none.
    #[serde(skip_serializing, default)]
    pub key: String,
    pub model: String,
}

impl Remote {
    fn url(&self) -> String {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.ends_with("/chat/completions") {
            base.to_owned()
        } else {
            format!("{base}/chat/completions")
        }
    }

    /// Whether the address is on this computer (no key needed, nothing leaves).
    pub fn is_local(&self) -> bool {
        let b = self.base_url.to_ascii_lowercase();
        ["://localhost", "://127.0.0.1", "://[::1]"].iter().any(|h| b.contains(h))
    }

    /// One question; returns the reply text. Asks for JSON, and asks again
    /// without that if the service does not support it.
    pub fn ask(&self, system: &str, user: &str, max_tokens: u32) -> Result<String, ThinkError> {
        if self.base_url.trim().is_empty() || self.model.trim().is_empty() {
            return Err(ThinkError::Model("the address or the model name is missing".into()));
        }
        match self.post(system, user, max_tokens, true) {
            Err(ThinkError::Model(m)) if m.starts_with("400") => self.post(system, user, max_tokens, false),
            other => other,
        }
    }

    fn post(&self, system: &str, user: &str, max_tokens: u32, json_mode: bool) -> Result<String, ThinkError> {
        let mut body = serde_json::json!({
            "model": self.model.trim(),
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
            "temperature": 0.3,
            "max_tokens": max_tokens,
        });
        if json_mode {
            body["response_format"] = serde_json::json!({ "type": "json_object" });
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            // The computer's own certificates too: company networks, local servers.
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(if cfg!(target_os = "android") { ureq::tls::RootCerts::WebPki } else { ureq::tls::RootCerts::PlatformVerifier })
                    .build(),
            )
            .timeout_global(Some(Duration::from_secs(180)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut req = agent.post(&self.url()).header("Content-Type", "application/json");
        if !self.key.trim().is_empty() {
            req = req.header("Authorization", &format!("Bearer {}", self.key.trim()));
        }
        let mut resp = req.send(body.to_string()).map_err(|e| ThinkError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().map_err(|e| ThinkError::Network(e.to_string()))?;
        if status != 200 {
            return Err(ThinkError::Model(format!("{status} {}", explain(status, &text))));
        }
        reply_text(&text).ok_or_else(|| ThinkError::Model("the service answered in a way Qassa could not read".into()))
    }

    /// A tiny question, to check the address, key and model work.
    pub fn check(&self) -> Result<(), ThinkError> {
        let reply = self.ask("You answer with JSON only.", "Reply with {\"ok\": true}", 20)?;
        if reply.contains("ok") {
            Ok(())
        } else {
            Err(ThinkError::Model("the service answered, but not as asked".into()))
        }
    }
}

/// The text of the first choice in an OpenAI-style chat reply.
pub fn reply_text(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("choices")?.get(0)?.get("message")?.get("content")?.as_str().map(str::to_owned)
}

fn explain(status: u16, body: &str) -> String {
    let said = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.get("message").or(Some(e)).and_then(|m| m.as_str().map(str::to_owned))))
        .map(|m| m.chars().take(160).collect::<String>());
    let plain = match status {
        401 | 403 => "the key was refused",
        404 => "the address or the model name was not found",
        429 => "the service is busy or the account is out of credit",
        400 => "the service did not accept the request",
        _ => "the service failed",
    };
    match said {
        Some(s) if !s.is_empty() => format!("{plain} ({s})"),
        _ => plain.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_openai_style_reply() {
        let j = r#"{"id":"x","choices":[{"index":0,"message":{"role":"assistant","content":"{\"moments\":[]}"}}]}"#;
        assert_eq!(reply_text(j).as_deref(), Some("{\"moments\":[]}"));
        assert_eq!(reply_text("{}"), None);
    }

    #[test]
    fn the_address_takes_a_base_or_a_full_path() {
        let r = Remote { base_url: "https://api.groq.com/openai/v1/".into(), key: "k".into(), model: "m".into() };
        assert_eq!(r.url(), "https://api.groq.com/openai/v1/chat/completions");
        let r = Remote { base_url: "http://localhost:11434/v1/chat/completions".into(), ..r };
        assert_eq!(r.url(), "http://localhost:11434/v1/chat/completions");
        assert!(r.is_local());
    }

    #[test]
    fn errors_are_said_plainly() {
        assert_eq!(explain(401, r#"{"error":{"message":"Incorrect API key"}}"#), "the key was refused (Incorrect API key)");
        assert_eq!(explain(404, "nope"), "the address or the model name was not found");
    }

    #[test]
    fn the_key_is_never_written_with_the_settings() {
        let r = Remote { base_url: "u".into(), key: "secret".into(), model: "m".into() };
        assert!(!serde_json::to_string(&r).unwrap().contains("secret"));
    }

    #[test]
    fn a_missing_model_is_refused_before_any_request() {
        let r = Remote { base_url: "http://localhost:1/v1".into(), key: String::new(), model: " ".into() };
        assert!(matches!(r.ask("s", "u", 10), Err(ThinkError::Model(_))));
    }
}
