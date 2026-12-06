//! Golden-file tests for the Bedrock adapter (ADR-0009 discipline):
//! checked-in input/output pairs under tests/golden/bedrock/.
//! A diff here in review IS the contract change — update deliberately.

use gateway::provider::bedrock::{
    translate_chat_request, translate_converse_response, BedrockStreamTranslator,
};
use gateway::provider::eventstream::{encode_frame, Frame, HeaderValue};

fn load(name: &str) -> serde_json::Value {
    let path = format!("{}/tests/golden/bedrock/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read golden {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse golden {path}: {e}"))
}

#[test]
fn golden_request_openai_to_converse() {
    let input = load("request.in.json");
    let expected = load("request.out.json");
    let got = translate_chat_request(&input).expect("golden request must translate");
    assert_eq!(got, expected);
}

#[test]
fn golden_response_converse_to_openai() {
    let input = load("response.in.json");
    let expected = load("response.out.json");
    let got = translate_converse_response(&input);
    assert_eq!(got, expected);
}

/// Build real event-stream frames from the golden description
/// (headers map is `name -> string value`; keys get the AWS `:`
/// prefix), wire them through encode -> decode -> translator, and
/// compare the resulting chunk sequence. The point is the
/// translation contract; byte-level framing is pinned separately
/// by the codec's own unit tests (incl. a Python-built frame).
fn golden_frames() -> Vec<Frame> {
    let spec = load("stream.frames.json");
    let mut dec = gateway::provider::eventstream::Decoder::new();
    let mut wire = Vec::new();
    for item in spec.as_array().unwrap() {
        let mut headers = Vec::new();
        for (name, value) in item["headers"].as_object().unwrap() {
            headers.push((
                format!(":{name}"),
                HeaderValue::Str(value.as_str().unwrap().to_string()),
            ));
        }
        let payload = serde_json::to_vec(&item["payload"]).unwrap();
        wire.extend(encode_frame(&headers, &payload));
    }
    dec.feed(&wire).expect("golden frames must decode")
}

#[test]
fn golden_stream_frames_to_openai_chunks() {
    let expected = load("stream.chunks.json")
        .as_array()
        .expect("stream.chunks.json must be an array")
        .clone();
    let mut translator = BedrockStreamTranslator::new();
    let mut chunks: Vec<serde_json::Value> = Vec::new();
    for frame in golden_frames() {
        if let Some(chunk) = translator.translate(&frame) {
            chunks.push(chunk);
        }
    }
    assert_eq!(chunks, expected);
}

#[test]
fn stream_exception_frame_is_terminal_error_chunk() {
    let mut translator = BedrockStreamTranslator::new();
    let frame = Frame {
        headers: vec![
            (
                ":event-type".into(),
                HeaderValue::Str("throttlingException".into()),
            ),
            (":message-type".into(), HeaderValue::Str("exception".into())),
            (
                ":content-type".into(),
                HeaderValue::Str("application/json".into()),
            ),
        ],
        payload: br#"{"message":"Rate exceeded"}"#.to_vec(),
    };
    let out = translator
        .translate(&frame)
        .expect("exception must yield a chunk");
    assert_eq!(out["error"]["message"], "Rate exceeded");
    assert_eq!(out["error"]["type"], "upstream_error");
    assert!(out.get("choices").is_none(), "error chunk has no choices");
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
    // max_tokens -> length; absent totalTokens -> prompt+completion.
    let resp = serde_json::json!({
        "output": {"message": {"role": "assistant", "content": [{"text": "part"}]}},
        "stopReason": "max_tokens",
        "usage": {"inputTokens": 2, "outputTokens": 5},
        "requestId": "r1"
    });
    let out = translate_converse_response(&resp);
    assert_eq!(out["choices"][0]["finish_reason"], "length");
    assert_eq!(out["usage"]["total_tokens"], 7);

    // tool_use -> tool_calls (stated coarse mapping).
    let resp = serde_json::json!({
        "output": {"message": {"role": "assistant", "content": []}},
        "stopReason": "tool_use",
        "usage": {"inputTokens": 1, "outputTokens": 1, "totalTokens": 2}
    });
    let out = translate_converse_response(&resp);
    assert_eq!(out["choices"][0]["finish_reason"], "tool_calls");
    assert_eq!(out["id"], serde_json::Value::Null);
}
