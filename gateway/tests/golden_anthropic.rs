//! Golden-file tests for the Anthropic adapter (ADR-0009 discipline):
//! checked-in input/output pairs under tests/golden/anthropic/.
//! A diff here in review IS the contract change — update deliberately.

use gateway::provider::anthropic::{
    translate_chat_request, translate_messages_response, StreamTranslator,
};

fn load(name: &str) -> serde_json::Value {
    let path = format!(
        "{}/tests/golden/anthropic/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read golden {path}: {e}"));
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
fn golden_stream_events_to_openai_chunks() {
    let events = load("stream.events.json");
    let expected = load("stream.chunks.json")
        .as_array()
        .expect("stream.chunks.json must be an array")
        .clone();
    let mut translator = StreamTranslator::new();
    let mut chunks: Vec<serde_json::Value> = Vec::new();
    let mut done = false;
    for event in events.as_array().unwrap() {
        match translator.translate(event) {
            Some(serde_json::Value::Null) => done = true, // message_stop sentinel
            Some(chunk) => chunks.push(chunk),
            None => {}
        }
    }
    assert!(done, "stream must end with the message_stop sentinel");
    assert_eq!(chunks, expected);
}

#[test]
fn stream_flag_carried_into_messages_body() {
    let input = serde_json::json!({
        "model": "m", "stream": true,
        "messages": [{"role": "user", "content": "hi"}]
    });
    let out = translate_chat_request(&input).unwrap();
    assert_eq!(out["stream"], serde_json::json!(true));

    // Non-streaming bodies stay free of the flag.
    let input = serde_json::json!({
        "model": "m",
        "messages": [{"role": "user", "content": "hi"}]
    });
    let out = translate_chat_request(&input).unwrap();
    assert!(out.get("stream").is_none());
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
    let input = serde_json::json!({
        "model": "m",
        "messages": [{"role": "user", "content": "hi"}]
    });
    let out = translate_chat_request(&input).unwrap();
    assert_eq!(out["max_tokens"], 1024);

    let input = serde_json::json!({
        "model": "m",
        "stop": ["END"],
        "messages": [{"role": "user", "content": "hi"}]
    });
    let out = translate_chat_request(&input).unwrap();
    assert_eq!(out["stop_sequences"], serde_json::json!(["END"]));

    let resp = serde_json::json!({
        "id": "msg_x", "type": "message", "model": "m",
        "content": [{"type": "text", "text": "part"}],
        "stop_reason": "max_tokens",
        "usage": {"input_tokens": 1, "output_tokens": 2}
    });
    let out = translate_messages_response(&resp);
    assert_eq!(out["choices"][0]["finish_reason"], "length");
    assert_eq!(out["usage"]["total_tokens"], 3);
}
