//! Gemini adapter (Tahap 5d): OpenAI chat <-> `generateContent`.
//!
//! Wire shape (generativelanguage API):
//! - URL: `{base_url}/v1beta/models/{model}:generateContent`
//!   (streaming: `:streamGenerateContent?alt=sse`)
//! - auth: `x-goog-api-key` header (never the `key=` query param, so
//!   the secret stays out of logged URLs)
//! - request: `contents[]` (+ `systemInstruction`, `generationConfig`)
//! - response: `candidates[]` + `usageMetadata`
//!
//! Deliberately a small, honest subset (same discipline as the
//! Anthropic adapter): text content only — unknown parts are
//! rejected via `TranslateError::UnsupportedContent` (the proxy
//! answers 400 `unsupported_content` before upstream contact);
//! tools/response_format/images are NOT translated in 5d, and
//! unknown OpenAI fields are dropped by translation rather than
//! forwarded blindly (stated, golden-tested).

use serde_json::{json, Map, Value};

use super::{BuiltRequest, Provider};
use crate::config::ResolvedDeployment;
use crate::secret::SecretString;

/// Why a chat body could not be translated (mirrors the anthropic
/// adapter's error vocabulary).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslateError {
    /// A message carried content parts this adapter does not translate.
    UnsupportedContent,
    /// The body had no `messages` array to translate.
    MissingMessages,
}

/// Reuse the anthropic sentinel key so the proxy's single
/// `unsupported_content` check covers every translator.
pub use super::anthropic::UNSUPPORTED_CONTENT_KEY;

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

/// OpenAI chat body -> Gemini `generateContent` body. Err when a
/// message carries content this adapter does not translate (never
/// silently dropped — see UNSUPPORTED_CONTENT_KEY handling in proxy).
pub fn translate_chat_request(body: &Value) -> Result<Value, TranslateError> {
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .ok_or(TranslateError::MissingMessages)?;
    let mut system_parts: Vec<String> = Vec::new();
    let mut contents: Vec<Value> = Vec::new();
    for msg in messages {
        let role = msg.get("role").and_then(Value::as_str).unwrap_or("");
        let content = msg.get("content").cloned().unwrap_or(Value::Null);
        let text = text_content(&content).ok_or(TranslateError::UnsupportedContent)?;
        // Gemini roles: "user" and "model" only. Unknown roles are
        // treated as user turns rather than dropped (stated).
        let gemini_role = if role == "assistant" { "model" } else { "user" };
        if role == "system" {
            if !text.is_empty() {
                system_parts.push(text);
            }
        } else {
            contents.push(json!({
                "role": gemini_role,
                "parts": [{"text": text}],
            }));
        }
    }

    let mut out = Map::new();
    out.insert("contents".to_string(), Value::Array(contents));
    if !system_parts.is_empty() {
        out.insert(
            "systemInstruction".to_string(),
            json!({"parts": [{"text": system_parts.join("\n")}]}),
        );
    }
    let mut generation = Map::new();
    if let Some(v) = body.get("temperature") {
        generation.insert("temperature".to_string(), v.clone());
    }
    if let Some(v) = body.get("top_p") {
        generation.insert("topP".to_string(), v.clone());
    }
    if let Some(v) = body
        .get("max_completion_tokens")
        .or_else(|| body.get("max_tokens"))
    {
        generation.insert("maxOutputTokens".to_string(), v.clone());
    }
    if let Some(v) = body.get("stop") {
        generation.insert("stopSequences".to_string(), v.clone());
    }
    if !generation.is_empty() {
        out.insert("generationConfig".to_string(), Value::Object(generation));
    }
    Ok(Value::Object(out))
}

/// Map a Gemini `finishReason` to an OpenAI `finish_reason`.
/// Safety/recitation/other terminal reasons collapse to `stop`
/// (stated coarseness — no content-level refusal signal exists on
/// the OpenAI surface).
fn map_finish_reason(reason: Option<&str>) -> &'static str {
    match reason {
        Some("MAX_TOKENS") => "length",
        _ => "stop",
    }
}

fn candidate_text(body: &Value) -> String {
    let mut text = String::new();
    let parts = body
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array);
    if let Some(parts) = parts {
        for part in parts {
            // Thought parts (`"thought": true`) are chain-of-thought,
            // not answer content — the OpenAI surface has no place
            // for them in 5d (same stated policy as anthropic
            // thinking deltas): skipped, never leaked as content.
            if part.get("thought").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            if let Some(t) = part.get("text").and_then(Value::as_str) {
                text.push_str(t);
            }
        }
    }
    text
}

fn openai_usage(body: &Value) -> Value {
    let usage = body.get("usageMetadata").cloned().unwrap_or(json!({}));
    let prompt = usage.get("promptTokenCount").cloned().unwrap_or(json!(0));
    let completion = usage
        .get("candidatesTokenCount")
        .cloned()
        .unwrap_or(json!(0));
    let total = usage.get("totalTokenCount").cloned().unwrap_or_else(|| {
        let p = prompt.as_u64().unwrap_or(0);
        let c = completion.as_u64().unwrap_or(0);
        json!(p + c)
    });
    json!({
        "prompt_tokens": prompt,
        "completion_tokens": completion,
        "total_tokens": total,
    })
}

/// Gemini `generateContent` response -> OpenAI chat-completion shape.
/// Model alias rewrite is applied by the caller afterwards.
pub fn translate_generate_response(body: &Value) -> Value {
    let text = candidate_text(body);
    let finish_reason = map_finish_reason(
        body.pointer("/candidates/0/finishReason")
            .and_then(Value::as_str),
    );
    json!({
        "id": body.get("responseId").cloned().unwrap_or(Value::Null),
        "object": "chat.completion",
        "model": body.get("modelVersion").cloned().unwrap_or(Value::Null),
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": text},
            "finish_reason": finish_reason,
        }],
        "usage": openai_usage(body),
    })
}

/// Incremental translator for Gemini `streamGenerateContent` SSE
/// events (5d): each event is one `GenerateContentResponse`. State
/// is minimal (response id, model seen) — there is no
/// message_start equivalent, so the first event that carries text
/// (or the first event at all) anchors the chunk identity. The
/// event carrying `finishReason` also carries the mapped usage;
/// the relay emits `[DONE]` at normal stream end (gemini-adapter
/// design decision 3), so this translator never emits a sentinel.
#[derive(Debug, Default)]
pub struct GeminiStreamTranslator {
    id: Option<Value>,
    model: Option<Value>,
}

fn gemini_usage(body: &Value) -> Option<Value> {
    body.get("usageMetadata")?;
    Some(openai_usage(body))
}

impl GeminiStreamTranslator {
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

    /// One GenerateContentResponse event -> one OpenAI chunk (or
    /// None to drop: no candidate and no usage to report).
    pub fn translate(&mut self, event: &Value) -> Option<Value> {
        if self.id.is_none() {
            self.id = event.get("responseId").cloned();
        }
        if self.model.is_none() {
            self.model = event.get("modelVersion").cloned();
        }
        let candidate = event.pointer("/candidates/0");
        let finish = candidate
            .and_then(|c| c.get("finishReason"))
            .and_then(Value::as_str);
        let text = candidate_text(event);
        let usage = gemini_usage(event);
        if candidate.is_none() && usage.is_none() {
            return None;
        }
        let delta = if text.is_empty() {
            json!({})
        } else {
            json!({"content": text})
        };
        let finish_reason = finish.map(|r| map_finish_reason(Some(r)));
        // A usage-only terminal event still yields its closing chunk;
        // a pure keep-alive (no candidate, no usage) was dropped above.
        Some(self.chunk(delta, finish_reason, usage))
    }
}

impl super::StreamTranslatorTrait for GeminiStreamTranslator {
    fn translate(&mut self, event: &Value) -> Option<Value> {
        GeminiStreamTranslator::translate(self, event)
    }
}

pub struct GeminiProvider;

/// The model-scoped URL for one request. Streaming selects the
/// `:streamGenerateContent?alt=sse` endpoint.
pub fn upstream_url(dep: &ResolvedDeployment, stream: bool) -> String {
    if stream {
        format!(
            "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
            dep.base_url, dep.upstream_model
        )
    } else {
        format!(
            "{}/v1beta/models/{}:generateContent",
            dep.base_url, dep.upstream_model
        )
    }
}

impl Provider for GeminiProvider {
    fn build_request(
        &self,
        dep: &ResolvedDeployment,
        _path: &str,
        body: &Value,
        key: &SecretString,
        request_id: &str,
    ) -> BuiltRequest {
        let stream = body.get("stream").and_then(Value::as_bool) == Some(true);
        let translated = match translate_chat_request(body) {
            Ok(v) => v,
            Err(_) => {
                let mut obj = Map::new();
                obj.insert(UNSUPPORTED_CONTENT_KEY.to_string(), json!(true));
                Value::Object(obj)
            }
        };
        BuiltRequest {
            url: upstream_url(dep, stream),
            headers: vec![
                ("x-goog-api-key".to_string(), key.expose().to_string()),
                ("x-request-id".to_string(), request_id.to_string()),
                ("content-type".to_string(), "application/json".to_string()),
            ],
            body: translated,
        }
    }

    fn translate_response(&self, body: &Value) -> Value {
        translate_generate_response(body)
    }

    fn supports_streaming(&self) -> bool {
        true
    }

    fn stream_translator(&self) -> Option<Box<dyn super::StreamTranslatorTrait>> {
        Some(Box::new(GeminiStreamTranslator::new()))
    }

    fn name(&self) -> &'static str {
        "gemini"
    }
}
