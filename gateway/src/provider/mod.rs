//! Provider adapters (Tahap 5, ADR-0009).
//!
//! A `Provider` translates between our OpenAI-shaped surface and one
//! upstream wire dialect. The loop/pool/relay machinery never knows
//! which dialect a deployment speaks; it only asks the adapter for
//! `(url, headers, body)` and, for non-streaming responses, a
//! back-translation. The OpenAI passthrough adapter is the default
//! and is behavior-identical to the pre-adapter gateway.

pub mod anthropic;
pub mod azure;
pub mod bedrock;
pub mod eventstream;
pub mod gemini;
pub mod openai;

use serde_json::Value;

use crate::config::ResolvedDeployment;
use crate::secret::SecretString;

/// Incremental translator for one binary-framed upstream stream
/// (AWS event-stream; bedrock-streaming 6a). Same output contract
/// as `StreamTranslatorTrait`, plus one extra signal: returning
/// `Some(Value::Object({"error": …}))` marks a TERMINAL chunk —
/// the relay yields it once, then ends the stream WITHOUT `[DONE]`
/// (mid-stream upstream exception). `Some(Value::Null)` keeps the
/// legacy stream-end sentinel meaning.
pub trait FramedTranslator: Send {
    fn translate(&mut self, frame: &eventstream::Frame) -> Option<Value>;
}

/// Incremental translator for one upstream SSE event stream
/// (anthropic-streaming 5b, generalized in gemini-adapter 5d).
///
/// Contract: `translate` maps one parsed upstream event JSON to one
/// OpenAI chunk JSON, or `None` when the event produces no chunk
/// (keep-alives, thinking, unknown shapes — dropped by the relay,
/// never forwarded as foreign dialect). Returning `Some(Value::Null)`
/// is the legacy "stream finished" sentinel: the relay emits
/// `[DONE]` and will not repeat it. The relay is the sole source of
/// `[DONE]` otherwise: on normal upstream end it closes a translated
/// stream itself, so translators need no lookahead to know which
/// event is last.
pub trait StreamTranslatorTrait: Send {
    fn translate(&mut self, event: &Value) -> Option<Value>;
}

/// Everything an adapter needs to build one upstream request.
pub struct BuiltRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

pub trait Provider: Send + Sync {
    /// Build the upstream request for an OpenAI-shaped body that has
    /// already had its `model` rewritten to this deployment's
    /// upstream model name. `path` is the gateway endpoint suffix the
    /// client used (e.g. `chat/completions`).
    fn build_request(
        &self,
        dep: &ResolvedDeployment,
        path: &str,
        body: &Value,
        key: &SecretString,
        request_id: &str,
    ) -> BuiltRequest;

    /// Translate a non-streaming upstream JSON body back into the
    /// shape our OpenAI surface returns (model rewrite to the alias
    /// is applied by the caller afterwards, as before).
    fn translate_response(&self, body: &Value) -> Value;

    /// Whether this adapter can serve streaming translations yet.
    /// Non-supporting adapters are rejected by the proxy with 400
    /// before any upstream contact (stated, not silent).
    fn supports_streaming(&self) -> bool {
        false
    }

    /// Factory for this adapter's stream translator, when it
    /// translates events (anthropic, gemini). `None` = the relay's
    /// passthrough mode (OpenAI-compatible wire). Called once per
    /// streaming attempt; implementations must be stateless
    /// factories (all per-stream state lives in the translator).
    fn stream_translator(&self) -> Option<Box<dyn StreamTranslatorTrait>> {
        None
    }

    /// Factory for this adapter's binary-framed translator, when
    /// its streaming wire is framed rather than SSE-text (bedrock).
    /// `None` = text relay modes only.
    fn framed_translator(&self) -> Option<Box<dyn FramedTranslator>> {
        None
    }

    /// Short provider identifier for logs/errors.
    fn name(&self) -> &'static str {
        "unknown"
    }
}

/// Resolve the adapter for a deployment's `provider` label.
/// Unknown/absent labels are the OpenAI passthrough (ADR-0002 default).
pub fn for_deployment(dep: &ResolvedDeployment) -> Box<dyn Provider> {
    match dep.provider.as_deref() {
        Some("anthropic") => Box::new(anthropic::AnthropicProvider),
        Some("azure") => Box::new(azure::AzureProvider),
        Some("gemini") => Box::new(gemini::GeminiProvider),
        Some("bedrock") => Box::new(bedrock::BedrockProvider),
        _ => Box::new(openai::OpenAiProvider),
    }
}
