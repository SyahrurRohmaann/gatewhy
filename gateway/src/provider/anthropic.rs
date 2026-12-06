//! Anthropic Messages adapter (5a: non-streaming; 5b: streaming).
//!
//! Translates our OpenAI-shaped chat body into Messages form and
//! back. Deliberately a small, honest subset:
//! - system messages are extracted into the top-level `system` field;
//! - user/assistant messages keep string content verbatim or text
//!   parts only — other content parts are rejected by the caller
//!   through `translate_chat_request` returning Err below (via the
//!   `unsupported_content` marker checked by the proxy);
//! - `max_tokens` is required by Messages: client
//!   `max_completion_tokens` wins, then `max_tokens`, else 1024;
//! - `temperature`/`top_p`/`stop` pass through when present;
//! - tools/images/response_format are NOT translated in 5a/5b.
//! - streaming events (`message_start`, `text_delta`, `message_delta`,
//!   `message_stop`) are translated into OpenAI chunks by
//!   `StreamTranslator`; `thinking_delta` and unknown events are
//!   dropped without a chunk (OpenAI surface carries no thinking in
//!   5b, stated rather than silently mangled).
//!
//! The Anthropic version header is pinned so behavior does not drift
//! with upstream defaults.

use serde_json::{json, Map, Value};

use super::{BuiltRequest, Provider};
use crate::config::ResolvedDeployment;
use crate::secret::SecretString;

pub const ANTHROPIC_VERSION: &str = "2023-06-01";

pub struct AnthropicProvider;

/// Incremental translator for Anthropic Messages SSE events (5b):
/// carries just enough state across events (message id, model seen,
/// input-token count from `message_start`) to emit OpenAI chunks.
/// `translate` returns `None` for events that produce no chunk
/// (thinking deltas, keep-alives, unknown shapes) — those are dropped
/// by the relay, never forwarded as foreign dialect fragments.
#[derive(Debug, Default)]
pub struct StreamTranslator {
    id: Option<Value>,
    model: Option<Value>,
    input_tokens: Option<u64>,
}

fn map_finish_reason(stop_reason: Option<&str>) -> &'static str {
    match stop_reason {
        Some("max_tokens") => "length",
        Some("tool_use") => "tool_calls",
        _ => "stop",
    }
}

impl StreamTranslator {
    pub fn new() -> Self {
        Self::default()
    }

    fn chunk(&self, delta: Value, finish_reason: Option<&str>, usage: Option<Value>) -> Value {
        let mut out = Map::new();
        out.insert("id".to_string(), self.id.clone().unwrap_or(Value::Null));
        out.insert("object".to_string(), json!("chat.completion.chunk"));
        out.insert(
            "model".to_string(),
            self.model.clone().unwrap_or(Value::Null),
        );
        let mut choice = Map::new();
        choice.insert("index".to_string(), json!(0));
        choice.insert("delta".to_string(), delta);
        choice.insert(
            "finish_reason".to_string(),
            finish_reason.map(Value::from).unwrap_or(Value::Null),
        );
        out.insert(
            "choices".to_string(),
            Value::Array(vec![Value::Object(choice)]),
        );
        if let Some(u) = usage {
            out.insert("usage".to_string(), u);
        }
        Value::Object(out)
    }

    /// One Messages event -> one OpenAI chunk (or None to drop).
    /// `message_stop` yields the legacy `Some(Value::Null)` sentinel
    /// (relay emits `[DONE]`); since gemini-adapter (5d) the relay
    /// also closes translated streams itself on normal upstream
    /// end, so the sentinel is now belt-and-braces, not load-bearing.
    pub fn translate(&mut self, event: &Value) -> Option<Value> {
        match event.get("type").and_then(Value::as_str) {
            Some("message_start") => {
                let message = event.get("message");
                self.id = message.and_then(|m| m.get("id")).cloned();
                self.model = message.and_then(|m| m.get("model")).cloned();
                self.input_tokens = message
                    .and_then(|m| m.get("usage"))
                    .and_then(|u| u.get("input_tokens"))
                    .and_then(Value::as_u64);
                Some(self.chunk(json!({}), None, None))
            }
            Some("content_block_delta") => {
                let delta = event.get("delta")?;
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => {
                        let text = delta.get("text").and_then(Value::as_str)?;
                        Some(self.chunk(json!({"content": text}), None, None))
                    }
                    // thinking_delta / signature_delta / citation_delta:
                    // no OpenAI-surface representation in 5b — dropped.
                    _ => None,
                }
            }
            Some("message_delta") => {
                let delta = event.get("delta").cloned().unwrap_or(json!({}));
                let finish = map_finish_reason(delta.get("stop_reason").and_then(Value::as_str));
                let usage_event = event.get("usage").cloned();
                let output_tokens = usage_event
                    .as_ref()
                    .and_then(|u| u.get("output_tokens"))
                    .and_then(Value::as_u64);
                let input_tokens = usage_event
                    .as_ref()
                    .and_then(|u| u.get("input_tokens"))
                    .and_then(Value::as_u64)
                    .or(self.input_tokens);
                let usage = match (input_tokens, output_tokens) {
                    (Some(p), Some(c)) => Some(json!({
                        "prompt_tokens": p,
                        "completion_tokens": c,
                        "total_tokens": p + c,
                    })),
                    (Some(p), None) => Some(json!({
                        "prompt_tokens": p,
                        "completion_tokens": 0,
                        "total_tokens": p,
                    })),
                    (None, Some(c)) => Some(json!({
                        "prompt_tokens": 0,
                        "completion_tokens": c,
                        "total_tokens": c,
                    })),
                    (None, None) => None,
                };
                Some(self.chunk(json!({}), Some(finish), usage))
            }
            Some("message_stop") => Some(Value::Null),
            _ => None,
        }
    }
}

/// Error marker returned inside a translated body when the client used
/// content parts this change does not translate. The proxy detects the
/// sentinel key and answers 400 `unsupported_content` before upstream.
pub const UNSUPPORTED_CONTENT_KEY: &str = "__unsupported_content__";

fn text_content(content: &Value) -> Option<String> {
    match content {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => {
            let mut out = String::new();
            for part in parts {
                match part.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        out.push_str(part.get("text").and_then(Value::as_str)?);
                    }
                    _ => return None,
                }
            }
            Some(out)
        }
        _ => None,
    }
}

/// Why a chat body could not be translated (anthropic-adapter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslateError {
    /// A message carried content parts this adapter does not translate.
    UnsupportedContent,
    /// The body had no `messages` array to translate.
    MissingMessages,
}

/// OpenAI chat body -> Anthropic Messages body. Err when a message
/// carries content this adapter does not translate (never silently
/// dropped — see UNSUPPORTED_CONTENT_KEY sentinel handling in proxy).
pub fn translate_chat_request(body: &Value) -> Result<Value, TranslateError> {
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .ok_or(TranslateError::MissingMessages)?;
    let mut system_parts: Vec<String> = Vec::new();
    let mut out_messages: Vec<Value> = Vec::new();
    for msg in messages {
        let role = msg.get("role").and_then(Value::as_str).unwrap_or("");
        let content = msg.get("content").cloned().unwrap_or(Value::Null);
        let text = text_content(&content).ok_or(TranslateError::UnsupportedContent)?;
        if role == "system" {
            if !text.is_empty() {
                system_parts.push(text);
            }
        } else {
            out_messages.push(json!({"role": role, "content": text}));
        }
    }

    let max_tokens = body
        .get("max_completion_tokens")
        .and_then(Value::as_u64)
        .or_else(|| body.get("max_tokens").and_then(Value::as_u64))
        .unwrap_or(1024);

    let mut out = Map::new();
    out.insert(
        "model".to_string(),
        body.get("model").cloned().unwrap_or(Value::Null),
    );
    out.insert("max_tokens".to_string(), json!(max_tokens));
    if !system_parts.is_empty() {
        out.insert("system".to_string(), json!(system_parts.join("\n")));
    }
    out.insert("messages".to_string(), Value::Array(out_messages));
    if let Some(v) = body.get("temperature") {
        out.insert("temperature".to_string(), v.clone());
    }
    if let Some(v) = body.get("top_p") {
        out.insert("top_p".to_string(), v.clone());
    }
    if let Some(v) = body.get("stop") {
        out.insert("stop_sequences".to_string(), v.clone());
    }
    if body.get("stream").and_then(Value::as_bool) == Some(true) {
        out.insert("stream".to_string(), json!(true));
    }
    Ok(Value::Object(out))
}

/// Anthropic Messages response -> OpenAI chat-completion shape.
/// Model alias rewrite is applied by the caller afterwards.
pub fn translate_messages_response(body: &Value) -> Value {
    let mut text = String::new();
    if let Some(content) = body.get("content").and_then(Value::as_array) {
        for block in content {
            if block.get("type").and_then(Value::as_str) == Some("text") {
                if let Some(t) = block.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
            }
        }
    }
    let finish_reason = match body.get("stop_reason").and_then(Value::as_str) {
        Some("max_tokens") => "length",
        Some("tool_use") => "tool_calls",
        _ => "stop",
    };
    let usage = body.get("usage").cloned().unwrap_or_else(|| json!({}));
    let prompt_tokens = usage.get("input_tokens").cloned().unwrap_or(json!(0));
    let completion_tokens = usage.get("output_tokens").cloned().unwrap_or(json!(0));
    let total_tokens = usage.get("total_tokens").cloned().unwrap_or_else(|| {
        let p = prompt_tokens.as_u64().unwrap_or(0);
        let c = completion_tokens.as_u64().unwrap_or(0);
        json!(p + c)
    });

    json!({
        "id": body.get("id").cloned().unwrap_or(Value::Null),
        "object": "chat.completion",
        "model": body.get("model").cloned().unwrap_or(Value::Null),
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": text},
            "finish_reason": finish_reason,
        }],
        "usage": {
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": total_tokens,
        },
    })
}

impl super::StreamTranslatorTrait for StreamTranslator {
    fn translate(&mut self, event: &Value) -> Option<Value> {
        StreamTranslator::translate(self, event)
    }
}

impl Provider for AnthropicProvider {
    fn build_request(
        &self,
        dep: &ResolvedDeployment,
        _path: &str,
        body: &Value,
        key: &SecretString,
        request_id: &str,
    ) -> BuiltRequest {
        let translated = match translate_chat_request(body) {
            Ok(v) => v,
            Err(_) => {
                let mut obj = Map::new();
                obj.insert(UNSUPPORTED_CONTENT_KEY.to_string(), json!(true));
                Value::Object(obj)
            }
        };
        BuiltRequest {
            url: format!("{}/v1/messages", dep.base_url),
            headers: vec![
                ("x-api-key".to_string(), key.expose().to_string()),
                (
                    "anthropic-version".to_string(),
                    ANTHROPIC_VERSION.to_string(),
                ),
                ("x-request-id".to_string(), request_id.to_string()),
                ("content-type".to_string(), "application/json".to_string()),
            ],
            body: translated,
        }
    }

    fn translate_response(&self, body: &Value) -> Value {
        translate_messages_response(body)
    }

    fn supports_streaming(&self) -> bool {
        true
    }

    fn stream_translator(&self) -> Option<Box<dyn super::StreamTranslatorTrait>> {
        Some(Box::new(StreamTranslator::new()))
    }

    fn name(&self) -> &'static str {
        "anthropic"
    }
}

/// Build a native Messages request (client already speaks Messages):
/// the body is forwarded verbatim with Anthropic auth headers and the
/// deployment's upstream model stamped in.
pub fn build_native_request(
    dep: &ResolvedDeployment,
    body: &Value,
    key: &SecretString,
    request_id: &str,
) -> BuiltRequest {
    let mut stamped = body.clone();
    if let Some(obj) = stamped.as_object_mut() {
        obj.insert("model".to_string(), json!(dep.upstream_model.clone()));
    }
    BuiltRequest {
        url: format!("{}/v1/messages", dep.base_url),
        headers: vec![
            ("x-api-key".to_string(), key.expose().to_string()),
            (
                "anthropic-version".to_string(),
                ANTHROPIC_VERSION.to_string(),
            ),
            ("x-request-id".to_string(), request_id.to_string()),
            ("content-type".to_string(), "application/json".to_string()),
        ],
        body: stamped,
    }
}
