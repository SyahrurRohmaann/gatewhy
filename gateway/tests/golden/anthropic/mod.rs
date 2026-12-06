//! Golden-file tests for the Anthropic adapter (ADR-0009 discipline:
//! no live translation without a checked-in golden pair).
//!
//! Files in this directory pair an input with the exact expected
//! translation. Update them deliberately: a goldens diff in review
//! IS the contract change.

use gateway::provider::anthropic::{
    translate_chat_request, translate_messages_response,
};

fn load(name: &str) -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/anthropic/"
    )
    .to_string()
        + name;
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read golden {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse golden {path}: {e}"))
}

#[test]
fn golden_request_openai_to_messages() {
    let input = load("request.in.json");
    let expected = load("request.out.json");
    let got = translate_chat_request(&input).expect("golden request must translate");
    assert_eq!(got, expected);
}

#[test]
fn golden_response_messages_to_openai() {
    let input = load("response.in.json");
    let expected = load("response.out.json");
    let got = translate_messages_response(&input);
    assert_eq!(got, expected);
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
fn max_tokens_default_and_stop_mapping() {
    // No client max_tokens at all -> Messages requires one (1024 default).
    let input = serde_json::json!({
        "model": "m",
        "messages": [{"role": "user", "content": "hi"}]
    });
    let out = translate_chat_request(&input).unwrap();
    assert_eq!(out["max_tokens"], 1024);

    // stop_sequences passes through as-is when the client sends `stop`.
    let input = serde_json::json!({
        "model": "m",
        "stop": ["END"],
        "messages": [{"role": "user", "content": "hi"}]
    });
    let out = translate_chat_request(&input).unwrap();
    assert_eq!(out["stop_sequences"], serde_json::json!(["END"]));

    // length mapping.
    let resp = serde_json::json!({
        "id": "msg_x", "type": "message", "model": "m",
        "content": [{"type": "text", "text": "part"}],
        "stop_reason": "max_tokens",
        "usage": {"input_tokens": 1, "output_tokens": 2}
    });
    let out = translate_messages_response(&resp);
    assert_eq!(out["choices"][0]["finish_reason"], "length");
}
