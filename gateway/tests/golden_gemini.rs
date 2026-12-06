//! Golden-file tests for the Gemini adapter (ADR-0009 discipline):
//! checked-in input/output pairs under tests/golden/gemini/.
//! A diff here in review IS the contract change — update deliberately.

use gateway::provider::gemini::{
    translate_chat_request, translate_generate_response, GeminiStreamTranslator,
};

fn load(name: &str) -> serde_json::Value {
    let path = format!("{}/tests/golden/gemini/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read golden {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse golden {path}: {e}"))
}

#[test]
fn golden_request_openai_to_generate_content() {
    let input = load("request.in.json");
    let expected = load("request.out.json");
    let got = translate_chat_request(&input).expect("golden request must translate");
    assert_eq!(got, expected);
}

#[test]
fn golden_response_generate_to_openai() {
    let input = load("response.in.json");
    let expected = load("response.out.json");
    let got = translate_generate_response(&input);
    assert_eq!(got, expected);
}

#[test]
fn golden_stream_events_to_openai_chunks() {
    let events = load("stream.events.json");
    let expected = load("stream.chunks.json")
        .as_array()
        .expect("stream.chunks.json must be an array")
        .clone();
    let mut translator = GeminiStreamTranslator::new();
    let mut chunks: Vec<serde_json::Value> = Vec::new();
    for event in events.as_array().unwrap() {
        if let Some(chunk) = translator.translate(event) {
            chunks.push(chunk);
        }
    }
    assert_eq!(chunks, expected);
}

#[test]
fn unsupported_content_is_rejected_not_dropped() {
    let input = serde_json::json!({
        "model": "m",
        "messages": [
            {"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "https://example.invalid/x.png"}}
            ]}
        ]
    });
    assert!(translate_chat_request(&input).is_err());
}

#[test]
fn finish_reason_and_usage_mapping() {
    // MAX_TOKENS -> length; absent candidates -> empty content, stop.
    let resp = serde_json::json!({
        "candidates": [{
            "content": {"parts": [{"text": "part"}], "role": "model"},
            "finishReason": "MAX_TOKENS"
        }],
        "usageMetadata": {"promptTokenCount": 2, "candidatesTokenCount": 5}
    });
    let out = translate_generate_response(&resp);
    assert_eq!(out["choices"][0]["finish_reason"], "length");
    // totalTokenCount absent -> prompt+completion fallback.
    assert_eq!(out["usage"]["total_tokens"], 7);

    let resp = serde_json::json!({"usageMetadata": {"totalTokenCount": 3}});
    let out = translate_generate_response(&resp);
    assert_eq!(out["choices"][0]["message"]["content"], "");
    assert_eq!(out["choices"][0]["finish_reason"], "stop");
}

#[test]
fn upstream_urls() {
    use gateway::config::ResolvedDeployment;
    let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
[models.deployments]
"gm" = [
  { name = "main", provider = "gemini", base_url = "https://generativelanguage.googleapis.com", upstream_model = "gemini-2.5-flash", keys = [ { name = "k1", key = "AIza-x" } ] },
]
"#;
    let mut cfg: gateway::config::Config = toml::from_str(toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    assert!(cfg.validate().is_ok());
    let dep: ResolvedDeployment = cfg
        .deployments_for("gm")
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(
        gateway::provider::gemini::upstream_url(&dep, false),
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
    );
    assert_eq!(
        gateway::provider::gemini::upstream_url(&dep, true),
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse"
    );
}
