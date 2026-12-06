//! Opt-in live test against a real OpenAI-compatible upstream.
//!
//! This file is intentionally inert in the normal hermetic suite: it
//! only does anything when BOTH environment variables are set:
//!
//!   GATEWAY_LIVE_TEST=1
//!   GATEWAY_LIVE_UPSTREAM_KEY=<a real upstream API key>
//!
//! Optional overrides:
//!   GATEWAY_LIVE_BASE_URL   (default https://inference.dahl.global)
//!   GATEWAY_LIVE_MODEL      (default gpt-4o-mini — must exist upstream;
//!                            use an alias this gateway config maps, here
//!                            the live run uses a temp config whose single
//!                            alias points straight at this model name)
//!
//! The test builds a throwaway config in a temp file, starts the real
//! router in-process, and sends ONE tiny chat completion. It asserts a
//! 200 whose model field round-trips through the alias. It makes no
//! assertions about content (upstream models vary) and is skipped —
//! passing trivially — in every other environment, including CI.
//!
//! Run it manually with:
//!   $env:GATEWAY_LIVE_TEST=1; $env:GATEWAY_LIVE_UPSTREAM_KEY='sk-...'
//!   cargo test --manifest-path gateway/Cargo.toml --test live

use std::sync::Arc;

use gateway::config::{AppConfig, Config};
use gateway::state::SharedState;
use serde_json::{json, Value};
use tower::ServiceExt;

fn live_enabled() -> bool {
    std::env::var("GATEWAY_LIVE_TEST").ok().as_deref() == Some("1")
        && std::env::var("GATEWAY_LIVE_UPSTREAM_KEY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
}

#[tokio::test]
async fn live_chat_completion_roundtrip() {
    if !live_enabled() {
        eprintln!("live test skipped: set GATEWAY_LIVE_TEST=1 and GATEWAY_LIVE_UPSTREAM_KEY");
        return;
    }

    let base_url = std::env::var("GATEWAY_LIVE_BASE_URL")
        .unwrap_or_else(|_| "https://inference.dahl.global".to_string());
    let model = std::env::var("GATEWAY_LIVE_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string());

    // Throwaway config: one alias pointing at the live model, secret via
    // env: reference (ADR-0006) so the key never touches a file.
    std::env::set_var("GATEWAY_LIVE_GATEWAY_KEY", "live-gateway-key");
    let toml_in = format!(
        r#"
[auth]
gateway_key = "env:GATEWAY_LIVE_GATEWAY_KEY"
[upstream]
base_url = "{base_url}"
connect_timeout_secs = 10
request_timeout_secs = 60
max_retries = 0
[[pool.keys]]
name = "live"
key = "env:GATEWAY_LIVE_UPSTREAM_KEY"
weight = 1
[models.aliases]
"live-model" = "{model}"
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app_config = AppConfig::new(cfg).expect("live config must build");
    let app = gateway::build_router(Arc::new(SharedState::new(app_config)));

    let body = serde_json::to_vec(&json!({
        "model": "live-model",
        "messages": [{"role": "user", "content": "Reply with the single word: ok"}],
        "max_tokens": 8
    }))
    .unwrap();
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("authorization", "Bearer live-gateway-key")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();

    assert_eq!(
        status,
        axum::http::StatusCode::OK,
        "live upstream must answer 200; body: {}",
        String::from_utf8_lossy(&bytes)
    );
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "live-model", "alias must round-trip: {v}");
    assert!(!v["choices"].as_array().unwrap().is_empty());
}
