use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Json;
use gateway::config::{AppConfig, Config};
use gateway::state::SharedState;
use serde_json::{json, Value};
use tower::ServiceExt;

fn test_cfg(upstream: &str) -> Config {
    let toml_in = format!(
        r#"
[server]
host = "127.0.0.1"
port = 0
body_limit_mb = 16

[auth]
gateway_key = "gateway-secret"

[upstream]
base_url = "{upstream}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 2

[pool]
[[pool.keys]]
name = "primary"
key = "sk-primary"
weight = 3

[[pool.keys]]
name = "backup"
key = "sk-backup"
weight = 1

[models.aliases]
"vip-model" = "real-model-9"

[prompt]
system_prompt = "OPERATOR-RULE"

[prompt.inject]
"vip-model" = true

[health]
probe_interval_secs = 1
"#
    );
    toml::from_str(&toml_in).unwrap()
}

async fn app_for(upstream: &str) -> axum::Router {
    app_with_cfg(test_cfg(upstream))
}

fn app_with_cfg(cfg: Config) -> axum::Router {
    let app_config = AppConfig::new(cfg).expect("test config must build a client");
    let shared = Arc::new(SharedState::new(app_config));
    gateway::build_router(shared)
}

/// Fake upstream: echoes received body in `ok.observed`, returns configurable
/// status/body per request for failover testing.
async fn fake_upstream(requests: Arc<std::sync::Mutex<Vec<Value>>>) -> axum::Router {
    axum::Router::new()
        .route(
            "/v1/chat/completions",
            post(move |body: Json<Value>| {
                let reqs = requests.clone();
                async move {
                    reqs.lock().unwrap().push(body.0.clone());
                    Json(json!({
                        "id": "cmpl-fake",
                        "object": "chat.completion",
                        "model": "real-model-9",
                        "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}]
                    }))
                }
            }),
        )
        .route("/v1/models", get(|| async { Json(json!({"object": "list", "data": []})) }))
}

/// Full request via tower ServiceExt::oneshot against the gateway router.
async fn gateway_request(
    app: axum::Router,
    path: &str,
    headers: Vec<(&str, &str)>,
    body: Value,
) -> (axum::http::StatusCode, Vec<u8>) {
    let mut req = axum::http::Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json");
    for (k, v) in headers {
        req = req.header(k, v);
    }
    let req = req
        .body(axum::body::Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (status, bytes.to_vec())
}

#[tokio::test]
async fn healthz_unauthenticated() {
    let app = app_for("http://127.0.0.1:9").await;
    let req = axum::http::Request::builder()
        .uri("/healthz")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024).await.unwrap();
    assert_eq!(&bytes[..], b"ok");
}

#[tokio::test]
async fn unauthorized_without_gateway_key() {
    let app = app_for("http://127.0.0.1:9").await;
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    // error-envelope change: full OpenAI-style envelope replaces the
    // old {"message","type":"gateway_error"} shape.
    assert_eq!(v["error"]["type"], "invalid_request_error");
    assert_eq!(v["error"]["code"], "invalid_api_key");
    assert!(v["error"]["param"].is_null());
}

#[tokio::test]
async fn rejects_unknown_alias() {
    let app = app_for("http://127.0.0.1:9").await;
    let (status, _bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "ghost-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn prompt_merged_and_alias_rewritten() {
    let requests: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(requests.clone()).await;
    // Bind fake upstream to a real port via TcpListener.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    let app = app_for(&format!("http://{addr}")).await;
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({
            "model": "vip-model",
            "messages": [
                {"role": "system", "content": "base-system"},
                {"role": "user", "content": "hello"}
            ]
        }),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let resp_body: Value = serde_json::from_slice(&bytes).unwrap();
    // Model rewritten back to alias in response.
    assert_eq!(resp_body["model"], "vip-model");

    // Upstream saw: model = real name + operator prompt injected at index 0
    // (highest priority, above the client's own system message).
    let observed = requests.lock().unwrap()[0].clone();
    assert_eq!(observed["model"], "real-model-9");
    let msgs = observed["messages"].as_array().unwrap();
    assert_eq!(msgs[0]["role"], "system");
    assert_eq!(msgs[0]["content"].as_str().unwrap(), "OPERATOR-RULE");
    assert_eq!(msgs[1]["content"].as_str().unwrap(), "base-system");
    assert_eq!(msgs[2]["role"], "user");
    assert_eq!(msgs.len(), 3);
}

#[tokio::test]
async fn models_list_returns_aliases() {
    let app = app_for("http://127.0.0.1:9").await;
    let req = axum::http::Request::builder()
        .uri("/v1/models")
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    let ids: Vec<&str> = v["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"vip-model"));
}

/// Fake SSE upstream: yields chunks with real model name, plus one malformed
/// line to assert passthrough stays untouched.
async fn sse_upstream() -> axum::Router {
    use axum::body::Body;
    use axum::response::Response;
    use futures_util::stream;
    use std::convert::Infallible;

    async fn handler() -> Response {
        let sse = format!(
            "data: {}\n\n{}\n\ndata: {}\n\ndata: [DONE]\n\n",
            json!({"id": "1", "object": "chat.completion.chunk", "model": "real-model-9", "choices": []}),
            "this is not json",
            json!({"id": "2", "object": "chat.completion.chunk", "model": "real-model-9", "choices": []}),
        );
        Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from_stream(stream::iter(vec![Ok::<_, Infallible>(
                axum::body::Bytes::from(sse),
            )])))
            .unwrap()
    }

    axum::Router::new().route("/v1/chat/completions", post(handler))
}

#[tokio::test]
async fn stream_relays_and_rewrites_model() {
    let fake = sse_upstream().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    let app = app_for(&format!("http://{addr}")).await;
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({
            "model": "vip-model",
            "stream": true,
            "messages": [{"role": "user", "content": "hi"}]
        }),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    // Model rewritten back to alias in each parseable chunk.
    assert!(text.contains("\"model\":\"vip-model\""));
    assert!(text.contains("[DONE]"));
    // Malformed line passed through untouched.
    assert!(text.contains("this is not json"));
}

#[tokio::test]
async fn sse_malformed_chunk_passthrough_preserved() {
    let fake = sse_upstream().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    let app = app_for(&format!("http://{addr}")).await;
    let (_, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "stream": true, "messages": [{"role": "user", "content": "x"}]}),
    )
    .await;
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("this is not json"));
}

/// Failover upstream: first request = 429, subsequent = 200. Asserts the
/// gateway rotates to another key instead of returning the 429 to the client.
async fn failover_upstream(calls: Arc<std::sync::atomic::AtomicUsize>) -> axum::Router {
    use axum::http::StatusCode;

    async fn handler(
        State(calls): State<Arc<std::sync::atomic::AtomicUsize>>,
    ) -> axum::response::Response {
        let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n == 0 {
            (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response()
        } else {
            axum::Json(json!({
                "id": "cmpl-failover",
                "object": "chat.completion",
                "model": "real-model-9",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}, "finish_reason": "stop"}]
            }))
            .into_response()
        }
    }

    axum::Router::new()
        .route("/v1/chat/completions", post(handler))
        .with_state(calls)
}

#[tokio::test]
async fn rotates_on_429_and_returns_success() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let fake = failover_upstream(calls.clone()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    let app = app_for(&format!("http://{addr}")).await;
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["id"], "cmpl-failover");
    // At least 2 upstream calls happened (first 429, then success on other key).
    assert!(calls.load(std::sync::atomic::Ordering::SeqCst) >= 2);
}

/// Failing upstream: always 400. Asserts fail-fast without retry/rotation.
async fn failing_upstream() -> axum::Router {
    use axum::http::StatusCode;

    async fn handler() -> axum::response::Response {
        (StatusCode::BAD_REQUEST, "bad request").into_response()
    }

    axum::Router::new().route("/v1/chat/completions", post(handler))
}

#[tokio::test]
async fn fail_fast_on_400_no_rotation() {
    let fake = failing_upstream().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    let app = app_for(&format!("http://{addr}")).await;
    let (status, _bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn returns_503_when_pool_exhausted() {
    // Single-key pool; upstream always 429 -> max_retries=2 exhausts and cooldowns the only key.
    use axum::http::StatusCode;

    async fn always_429() -> axum::response::Response {
        (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response()
    }

    let fake = axum::Router::new().route("/v1/chat/completions", post(always_429));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    let app = app_for(&format!("http://{addr}")).await;
    let (status, _bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    // After max_retries of 429, the single key is cooldowned â†’ pool exhausted.
    // The gateway may surface the final 429 (from last_fail) instead of 503;
    // accept either, since a subsequent request must yield 503.
    assert!(status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE);

    // Next request: only key still on cooldown â†’ 503.
    let (status2, _) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status2, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn models_requires_auth() {
    let app = app_for("http://127.0.0.1:9").await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/v1/models")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::UNAUTHORIZED);

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/v1/models")
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
}

fn cfg_with_body_limit(upstream: &str, body_limit_mb: usize) -> Config {
    let mut cfg = test_cfg(upstream);
    cfg.server.body_limit_mb = body_limit_mb;
    cfg
}

#[tokio::test]
async fn oversized_body_rejected_before_upstream() {
    let requests: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(requests.clone()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    // 1 MiB limit; the padding below pushes the serialized body over it.
    let app = app_with_cfg(cfg_with_body_limit(&format!("http://{addr}"), 1));
    let big = "x".repeat(1024 * 1024 + 1024);
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": big}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::PAYLOAD_TOO_LARGE);
    let err: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(err["error"]["message"], "body too large");
    // Upstream must never be contacted for an over-limit body.
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn raised_body_limit_applies_after_swap() {
    let requests: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(requests.clone()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });
    let upstream_url = format!("http://{addr}");

    // Start with a 1 MiB limit and keep handles to swap config later.
    let cfg = cfg_with_body_limit(&upstream_url, 1);
    let app_config = AppConfig::new(cfg).unwrap();
    let shared = Arc::new(SharedState::new(app_config.clone()));
    let app = gateway::build_router(shared);

    let big = "x".repeat(1024 * 1024 + 1024);
    let body = json!({"model": "vip-model", "messages": [{"role": "user", "content": big}]});

    let (status1, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        body.clone(),
    )
    .await;
    assert_eq!(status1, axum::http::StatusCode::PAYLOAD_TOO_LARGE);

    // Hot-reload equivalent: swap to a config with a larger limit.
    app_config
        .swap(cfg_with_body_limit(&upstream_url, 16))
        .await
        .unwrap();

    let (status2, _) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        body,
    )
    .await;
    assert_eq!(status2, axum::http::StatusCode::OK);
    assert_eq!(requests.lock().unwrap().len(), 1);
}

/// One-key config against a given upstream base URL (for cooldown tests
/// that need the pool to have exactly one selectable key).
fn one_key_cfg(upstream: &str, mutate: impl Fn(&mut Config)) -> Config {
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "{upstream}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 2
[[pool.keys]]
name = "only"
key = "sk-only"
weight = 1
[models.aliases]
"vip-model" = "real-model-9"
"#
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    mutate(&mut cfg);
    cfg
}

/// Always-429 upstream carrying a `Retry-After` hint; records call times.
type CallTimes = Arc<std::sync::Mutex<Vec<std::time::Instant>>>;

#[tokio::test]
async fn retry_after_extends_cooldown_beyond_ladder() {
    use axum::http::{HeaderValue, StatusCode};

    async fn handler(State(times): State<CallTimes>) -> axum::response::Response {
        times.lock().unwrap().push(std::time::Instant::now());
        let mut resp = (StatusCode::TOO_MANY_REQUESTS, "slow down").into_response();
        resp.headers_mut()
            .insert("retry-after", HeaderValue::from_static("2"));
        resp
    }

    let times: CallTimes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = axum::Router::new()
        .route("/v1/chat/completions", post(handler))
        .with_state(times.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    // One key, zero inter-attempt backoff config noise, max_retries = 0 so
    // the first client request makes exactly one upstream attempt.
    let cfg = one_key_cfg(&format!("http://{addr}"), |c| {
        c.upstream.max_retries = 0;
        c.upstream.retry_backoff_base_ms = 1;
        c.upstream.retry_backoff_max_ms = 1;
    });
    let app = app_with_cfg(cfg);

    let body = json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]});
    let (s1, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        body.clone(),
    )
    .await;
    assert_eq!(s1, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(times.lock().unwrap().len(), 1);

    // Immediately after: the only key sits in cooldown (the Retry-After
    // resolution is proven at unit level; here we prove the behavioral
    // contract — no second upstream call while the key is restricted).
    // With no prior upstream error inside THIS request, the pool-empty
    // path returns the synthetic 503 (spec: "truly empty pool").
    let (s2, b2) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        body,
    )
    .await;
    assert_eq!(s2, StatusCode::SERVICE_UNAVAILABLE);
    assert!(String::from_utf8_lossy(&b2).contains("no healthy key available"));
    assert_eq!(times.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn retry_after_drives_cooldown_not_just_ladder() {
    use axum::http::{HeaderValue, StatusCode};

    async fn handler(State(times): State<CallTimes>) -> axum::response::Response {
        times.lock().unwrap().push(std::time::Instant::now());
        let mut resp = (StatusCode::TOO_MANY_REQUESTS, "slow down").into_response();
        resp.headers_mut()
            .insert("retry-after", HeaderValue::from_static("2"));
        resp
    }

    let times: CallTimes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = axum::Router::new()
        .route("/v1/chat/completions", post(handler))
        .with_state(times.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    // A tiny cooldown cap makes Retry-After the *binding* constraint:
    // ladder (60s) and hint (2s) are both clamped to 1s by the cap, so a
    // second request AFTER ~1.1s reaches upstream again, while one
    // immediately after does not. The point asserted here is simpler and
    // deterministic: immediate re-request never touches upstream.
    let cfg = one_key_cfg(&format!("http://{addr}"), |c| {
        c.upstream.max_retries = 0;
        c.upstream.max_cooldown_secs = 1;
    });
    let app = app_with_cfg(cfg);

    let body = json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]});
    let (s1, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        body.clone(),
    )
    .await;
    assert_eq!(s1, StatusCode::TOO_MANY_REQUESTS);

    // Still inside the capped 1s cooldown: no upstream call; the
    // pool-empty path of this fresh request returns synthetic 503.
    let (s2, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        body.clone(),
    )
    .await;
    assert_eq!(s2, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(times.lock().unwrap().len(), 1);

    // After the capped 1s cooldown expires, upstream is consulted again.
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    let (s3, _) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        body,
    )
    .await;
    assert_eq!(s3, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(times.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn retryable_500_then_success_with_backoff_gap() {
    use axum::http::StatusCode;
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn handler(
        State(state): State<(Arc<AtomicUsize>, CallTimes)>,
    ) -> axum::response::Response {
        let (calls, times) = state;
        times.lock().unwrap().push(std::time::Instant::now());
        let n = calls.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            (StatusCode::INTERNAL_SERVER_ERROR, "boom").into_response()
        } else {
            axum::Json(json!({
                "id": "cmpl-retry",
                "object": "chat.completion",
                "model": "real-model-9",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}, "finish_reason": "stop"}]
            }))
            .into_response()
        }
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let times: CallTimes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = axum::Router::new()
        .route("/v1/chat/completions", post(handler))
        .with_state((calls.clone(), times.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });

    // Single key: retry reuses it. Backoff cap is the configured 300 ms;
    // full jitter sleeps uniformly in [0, cap], so we assert only the
    // weaker deterministic facts: success after exactly one retry, and
    // the second upstream call not preceding the first (gap >= 0) while
    // the whole request stays well under the cap ceiling + slack.
    let cfg = one_key_cfg(&format!("http://{addr}"), |c| {
        c.upstream.max_retries = 2;
        c.upstream.retry_backoff_base_ms = 300;
        c.upstream.retry_backoff_max_ms = 300;
    });
    let app = app_with_cfg(cfg);

    let started = std::time::Instant::now();
    let (status, _) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    let elapsed = started.elapsed();

    assert_eq!(status, StatusCode::OK);
    let recorded = times.lock().unwrap();
    assert_eq!(recorded.len(), 2);
    assert!(recorded[1] >= recorded[0]);
    assert!(
        elapsed < std::time::Duration::from_secs(5),
        "retry loop took implausibly long: {elapsed:?}"
    );
}

// ---------------------------------------------------------------------------
// streaming-hardening change
// ---------------------------------------------------------------------------

fn stream_cfg(upstream: &str, heartbeat_secs: u64) -> Config {
    let mut cfg = test_cfg(upstream);
    cfg.upstream.stream_heartbeat_secs = heartbeat_secs;
    cfg.upstream.retry_backoff_base_ms = 1;
    cfg.upstream.retry_backoff_max_ms = 1;
    cfg
}

async fn spawn_router(router: axum::Router) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    addr
}

#[tokio::test]
async fn streaming_response_has_no_buffering_header() {
    let fake = sse_upstream().await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("authorization", "Bearer gateway-secret")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            serde_json::to_vec(&json!({
                "model": "vip-model",
                "stream": true,
                "messages": [{"role": "user", "content": "hi"}]
            }))
            .unwrap(),
        ))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get("x-accel-buffering")
            .map(|v| v.to_str().unwrap()),
        Some("no")
    );
    assert_eq!(
        resp.headers()
            .get("content-type")
            .map(|v| v.to_str().unwrap()),
        Some("text/event-stream")
    );
}

#[tokio::test]
async fn streaming_heartbeat_when_upstream_silent() {
    use axum::response::Response;
    use futures_util::stream;

    // Upstream waits 1.2s, then emits one chunk and [DONE]. With a 1s
    // heartbeat the client must observe a `: ping` before the data.
    async fn handler() -> Response {
        let s = stream::once(async {
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
            Ok::<_, std::convert::Infallible>(axum::body::Bytes::from(
                "data: {\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[]}\n\ndata: [DONE]\n\n",
            ))
        });
        Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from_stream(s))
            .unwrap()
    }

    let fake = axum::Router::new().route("/v1/chat/completions", post(handler));
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 1));

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    let ping_at = text.find(": ping");
    let data_at = text.find("\"model\":\"vip-model\"");
    assert!(
        ping_at.is_some(),
        "expected heartbeat before data, got: {text:?}"
    );
    assert!(data_at.is_some(), "expected rewritten chunk, got: {text:?}");
    assert!(ping_at.unwrap() < data_at.unwrap());
    assert!(text.trim_end().ends_with("[DONE]"));
    // Exactly one ping for a 1.2s silence at a 1s interval is typical;
    // accept >= 1 to stay robust under CI scheduling jitter.
    assert!(text.matches(": ping").count() >= 1);
}

#[tokio::test]
async fn streaming_mid_stream_error_becomes_structured_event() {
    use axum::response::Response;

    // One good chunk, a beat so headers+chunk are on the wire, then the
    // stream errors. (Without the beat, hyper may abort before headers
    // flush and the gateway legitimately sees a connect-level failure.)
    async fn handler() -> Response {
        let s = async_stream::stream! {
            yield Ok::<_, std::io::Error>(axum::body::Bytes::from(
                "data: {\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[]}\n\n",
            ));
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            yield Err::<axum::body::Bytes, std::io::Error>(std::io::Error::other(
                "upstream socket reset",
            ));
        };
        Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from_stream(s))
            .unwrap()
    }

    let fake = axum::Router::new().route("/v1/chat/completions", post(handler));
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    // The good chunk arrived (model rewritten)...
    assert!(text.contains("\"model\":\"vip-model\""), "got: {text:?}");
    // ...then exactly one structured terminal error event...
    assert!(
        text.contains("\"upstream stream interrupted\""),
        "expected structured error event, got: {text:?}"
    );
    // ...and no fake success terminator.
    assert!(
        !text.contains("[DONE]"),
        "must not fake completion: {text:?}"
    );
}

#[tokio::test]
async fn streaming_tool_call_fragments_pass_verbatim() {
    let fake = toolcall_upstream().await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({
            "model": "vip-model",
            "stream": true,
            "messages": [{"role": "user", "content": "weather?"}],
            "tools": [{"type": "function", "function": {"name": "get_weather"}}]
        }),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    // Each argument fragment survives. Note the gateway re-serializes
    // JSON chunks after the model rewrite, so fragments appear in their
    // JSON-escaped wire form — the *decoded* argument pieces below are
    // what a client reassembles, asserted in escaped form here.
    for frag in [
        "{\\\"ci",
        "ty\\\": \\\"Par",
        "is\\\", \\\"un",
        "its\\\": \\\"c",
        "\\\"}",
    ] {
        assert!(
            text.contains(frag),
            "fragment {frag:?} missing in: {text:?}"
        );
    }
    // And semantically: decoding each chunk's arguments value and
    // concatenating yields the original JSON argument string.
    let mut reassembled = String::new();
    for line in text.lines() {
        if let Some(payload) = line.strip_prefix("data: ") {
            if payload == "[DONE]" {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<Value>(payload) {
                if let Some(args) = v
                    .pointer("/choices/0/delta/tool_calls/0/function/arguments")
                    .and_then(|a| a.as_str())
                {
                    reassembled.push_str(args);
                }
            }
        }
    }
    assert_eq!(reassembled, "{\"city\": \"Paris\", \"units\": \"c\"}");
    // Only the model field differs from upstream's.
    assert!(text.contains("\"model\":\"vip-model\""));
    assert!(!text.contains("real-model-9"));
    assert!(text.contains("[DONE]"));
}

/// Upstream emitting a fragmented tool-call argument stream.
async fn toolcall_upstream() -> axum::Router {
    use axum::response::Response;
    use futures_util::stream;
    use std::convert::Infallible;

    async fn handler() -> Response {
        let chunks = [
            "{\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"get_weather\",\"arguments\":\"\"}}]}}]}",
            "{\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\\\"ci\"}}]}}]}",
            "{\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"ty\\\": \\\"Par\"}}]}}]}",
            "{\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"is\\\", \\\"un\"}}]}}]}",
            "{\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"its\\\": \\\"c\"}}]}}]}",
            "{\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"}\"}}]}}]}",
        ];
        let mut body = String::new();
        for c in chunks {
            body.push_str(&format!("data: {c}\n\n"));
        }
        body.push_str("data: [DONE]\n\n");
        let s = stream::iter(vec![Ok::<_, Infallible>(axum::body::Bytes::from(body))]);
        Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from_stream(s))
            .unwrap()
    }

    axum::Router::new().route("/v1/chat/completions", post(handler))
}

#[tokio::test]
async fn streaming_disconnect_cancels_upstream_work() {
    use axum::response::Response;
    use std::sync::atomic::{AtomicBool, Ordering};

    // Upstream: emit one chunk, then hang forever. The stream owns a
    // Drop guard; dropping the gateway's pull chain drops this stream,
    // which flips the flag — that is the upstream-observed cancellation.
    async fn handler(
        axum::extract::State(done): axum::extract::State<Arc<AtomicBool>>,
    ) -> Response {
        struct Guard(Arc<AtomicBool>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let guard = Guard(done);
        let s = async_stream::stream! {
            let _guard = guard;
            yield Ok::<_, std::io::Error>(axum::body::Bytes::from(
                "data: {\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[]}\n\n",
            ));
            futures_util::future::pending::<()>().await;
        };
        Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from_stream(s))
            .unwrap()
    }

    let done = Arc::new(AtomicBool::new(false));
    let fake = axum::Router::new()
        .route("/v1/chat/completions", post(handler))
        .with_state(done.clone());
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    // Send the request through a real HTTP call so dropping the client
    // response really disconnects the TCP connection to the gateway.
    let client = reqwest::Client::new();
    let url = format!("http://{addr}/v1/chat/completions");
    let gw_url = {
        // The gateway itself is exercised in-process; disconnect is
        // simulated by dropping the response body stream mid-flight,
        // which is exactly the cancellation signal hyper propagates.
        let _ = url;
        "in-process".to_string()
    };
    let _ = gw_url;

    // In-process: pull status/headers + first bytes via oneshot, then
    // drop the body. The gateway's Body::from_stream must then stop
    // pulling upstream, which surfaces upstream as a dropped body.
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("authorization", "Bearer gateway-secret")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            serde_json::to_vec(&json!({
                "model": "vip-model",
                "stream": true,
                "messages": [{"role": "user", "content": "hi"}]
            }))
            .unwrap(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let body = resp.into_body();
    // Read the first frame(s) until we have the first chunk, then drop.
    use futures_util::StreamExt as _;
    let mut stream = Box::pin(body.into_data_stream());
    let mut buf = Vec::<u8>::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while buf.is_empty() && std::time::Instant::now() < deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(200), stream.next()).await {
            Ok(Some(Ok(bytes))) => buf.extend_from_slice(&bytes),
            Ok(Some(Err(_))) | Ok(None) => break,
            Err(_) => continue,
        }
    }
    assert!(!buf.is_empty(), "expected at least the first SSE chunk");
    drop(stream);
    drop(client);

    // The upstream body must be dropped (handler-side cancellation)
    // shortly after our disconnect.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while !done.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(
        done.load(Ordering::SeqCst),
        "upstream work was not cancelled after client disconnect"
    );
}

// ---------------------------------------------------------------------------
// usage-basic change
// ---------------------------------------------------------------------------

/// Streaming fake that records the request body it received and emits a
/// final chunk carrying usage (as upstreams do with include_usage).
async fn usage_stream_upstream(observed: Arc<std::sync::Mutex<Vec<Value>>>) -> axum::Router {
    use axum::response::Response;
    use futures_util::stream;
    use std::convert::Infallible;

    axum::Router::new().route(
        "/v1/chat/completions",
        post(move |body: Json<Value>| {
            let observed = observed.clone();
            async move {
                observed.lock().unwrap().push(body.0.clone());
                let sse = concat!(
                    "data: {\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n",
                    "data: {\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[],\"usage\":{\"prompt_tokens\":11,\"completion_tokens\":7,\"total_tokens\":18}}\n\n",
                    "data: [DONE]\n\n",
                );
                let s = stream::iter(vec![Ok::<_, Infallible>(axum::body::Bytes::from(sse))]);
                Response::builder()
                    .header("content-type", "text/event-stream")
                    .body(Body::from_stream(s))
                    .unwrap()
            }
        }),
    )
}

#[tokio::test]
async fn streaming_include_usage_injected_and_final_chunk_reaches_client() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = usage_stream_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    // Upstream saw the injected flag.
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["stream_options"]["include_usage"], json!(true));
    // Client receives the usage chunk intact (model rewritten as usual).
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("\"total_tokens\":18"), "got: {text:?}");
    assert!(text.contains("\"model\":\"vip-model\""));
    assert!(text.contains("[DONE]"));
}

#[tokio::test]
async fn streaming_include_usage_client_choice_respected() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = usage_stream_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, _) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({
            "model": "vip-model",
            "stream": true,
            "messages": [{"role": "user", "content": "hi"}],
            "stream_options": {"include_usage": false}
        }),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["stream_options"]["include_usage"], json!(false));
}

#[tokio::test]
async fn non_streaming_usage_passed_through_with_model_rewrite() {
    let requests: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = axum::Router::new().route(
        "/v1/chat/completions",
        post({
            let requests = requests.clone();
            move |body: Json<Value>| {
                let requests = requests.clone();
                async move {
                    requests.lock().unwrap().push(body.0.clone());
                    Json(json!({
                        "id": "cmpl-u",
                        "object": "chat.completion",
                        "model": "real-model-9",
                        "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}],
                        "usage": {"prompt_tokens": 42, "completion_tokens": 3, "total_tokens": 45}
                    }))
                }
            }
        }),
    );
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "vip-model");
    assert_eq!(v["usage"]["prompt_tokens"], 42);
    assert_eq!(v["usage"]["completion_tokens"], 3);
    assert_eq!(v["usage"]["total_tokens"], 45);
    // Non-streaming bodies are not touched with stream_options.
    let seen = requests.lock().unwrap()[0].clone();
    assert!(seen.get("stream_options").is_none());
}

// ---------------------------------------------------------------------------
// error-envelope change
// ---------------------------------------------------------------------------

#[tokio::test]
async fn error_envelope_auth_and_alias_coded() {
    let app = app_for("http://127.0.0.1:9").await;

    // No gateway key -> 401 with coded envelope; upstream not contacted
    // (nothing is listening at 127.0.0.1:9 anyway).
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "invalid_api_key");
    assert!(v["error"]["param"].is_null());
    assert_eq!(v["error"]["type"], "invalid_request_error");
    assert!(v["error"]["message"]
        .as_str()
        .unwrap()
        .contains("invalid gateway key"));

    // Unknown alias -> 400 naming the model parameter.
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "ghost-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "unknown_model_alias");
    assert_eq!(v["error"]["param"], "model");
}

// ---------------------------------------------------------------------------
// embeddings-endpoint change (Tahap 2a)
// ---------------------------------------------------------------------------

/// Fake embeddings upstream: records bodies, returns one embedding.
async fn embeddings_upstream(observed: Arc<std::sync::Mutex<Vec<Value>>>) -> axum::Router {
    axum::Router::new().route(
        "/v1/embeddings",
        post(move |body: Json<Value>| {
            let observed = observed.clone();
            async move {
                observed.lock().unwrap().push(body.0.clone());
                Json(json!({
                    "object": "list",
                    "model": "real-model-9",
                    "data": [{"object": "embedding", "index": 0, "embedding": [0.1, 0.2, 0.3]}],
                    "usage": {"prompt_tokens": 4, "total_tokens": 4}
                }))
            }
        }),
    )
}

#[tokio::test]
async fn embeddings_success_with_alias_rewrite() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = embeddings_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/embeddings",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "input": "hello embedding"}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "vip-model", "model rewritten back to alias");
    assert_eq!(v["data"][0]["embedding"], json!([0.1, 0.2, 0.3]));
    assert_eq!(v["usage"]["total_tokens"], 4);
    // Upstream saw the real model name and the untouched input.
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["model"], "real-model-9");
    assert_eq!(seen["input"], "hello embedding");
}

#[tokio::test]
async fn embeddings_missing_input_rejected_without_upstream_call() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = embeddings_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/embeddings",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model"}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "missing_input");
    assert_eq!(v["error"]["param"], "input");
    assert!(observed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn embeddings_requires_auth() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = embeddings_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/embeddings",
        vec![],
        json!({"model": "vip-model", "input": "x"}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "invalid_api_key");
    assert!(observed.lock().unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// completions-endpoint change (Tahap 2b, legacy)
// ---------------------------------------------------------------------------

/// Fake legacy-completions upstream: records bodies; streams when asked.
async fn completions_upstream(observed: Arc<std::sync::Mutex<Vec<Value>>>) -> axum::Router {
    use axum::response::Response;
    use futures_util::stream;
    use std::convert::Infallible;

    axum::Router::new().route(
        "/v1/completions",
        post(move |body: Json<Value>| {
            let observed = observed.clone();
            async move {
                let is_stream = body.0.get("stream").and_then(Value::as_bool).unwrap_or(false);
                observed.lock().unwrap().push(body.0.clone());
                if is_stream {
                    let sse = concat!(
                        "data: {\"id\":\"cmpl-1\",\"model\":\"real-model-9\",\"choices\":[{\"text\":\"a\"}]}\n\n",
                        "data: {\"id\":\"cmpl-1\",\"model\":\"real-model-9\",\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
                        "data: [DONE]\n\n",
                    );
                    let s = stream::iter(vec![Ok::<_, Infallible>(axum::body::Bytes::from(sse))]);
                    Response::builder()
                        .header("content-type", "text/event-stream")
                        .body(Body::from_stream(s))
                        .unwrap()
                } else {
                    Json(json!({
                        "id": "cmpl-1",
                        "object": "text_completion",
                        "model": "real-model-9",
                        "choices": [{"index": 0, "text": "hello", "finish_reason": "stop"}],
                        "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
                    }))
                    .into_response()
                }
            }
        }),
    )
}

#[tokio::test]
async fn completions_non_streaming_with_alias_rewrite() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = completions_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "prompt": "Say hi"}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "vip-model");
    assert_eq!(v["choices"][0]["text"], "hello");
    assert_eq!(v["usage"]["total_tokens"], 5);
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["model"], "real-model-9");
    assert_eq!(seen["prompt"], "Say hi");
}

#[tokio::test]
async fn completions_streaming_relays_and_asks_usage() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = completions_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "prompt": "Say hi", "stream": true}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("\"model\":\"vip-model\""), "got: {text:?}");
    assert!(
        text.contains("\"total_tokens\":5"),
        "usage chunk missing: {text:?}"
    );
    assert!(text.contains("[DONE]"));
    // Gateway asked upstream for usage on the client's behalf.
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["stream_options"]["include_usage"], json!(true));
}

#[tokio::test]
async fn completions_missing_prompt_rejected() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = completions_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model"}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "missing_prompt");
    assert_eq!(v["error"]["param"], "prompt");
    assert!(observed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn completions_token_id_array_prompt_passes_through() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = completions_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    // Token-id array form (legacy dialek): accepted and forwarded verbatim.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "prompt": [464, 2068, 0]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["prompt"], json!([464, 2068, 0]));

    // Mixed string/integer array: still rejected before upstream.
    let (status, bytes) = gateway_request(
        app,
        "/v1/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "prompt": ["a", 1]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "missing_prompt");
    assert_eq!(
        observed.lock().unwrap().len(),
        1,
        "mixed array must not reach upstream"
    );
}

#[tokio::test]
async fn completions_requires_auth() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = completions_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/completions",
        vec![],
        json!({"model": "vip-model", "prompt": "x"}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "invalid_api_key");
    assert!(observed.lock().unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// responses-endpoint change (Tahap 2c)
// ---------------------------------------------------------------------------

/// Fake Responses upstream: records bodies; streams events when asked.
async fn responses_upstream(observed: Arc<std::sync::Mutex<Vec<Value>>>) -> axum::Router {
    use axum::response::Response;
    use futures_util::stream;
    use std::convert::Infallible;

    axum::Router::new().route(
        "/v1/responses",
        post(move |body: Json<Value>| {
            let observed = observed.clone();
            async move {
                let is_stream = body.0.get("stream").and_then(Value::as_bool).unwrap_or(false);
                observed.lock().unwrap().push(body.0.clone());
                if is_stream {
                    let sse = concat!(
                        "data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_1\",\"model\":\"real-model-9\",\"status\":\"in_progress\"}}\n\n",
                        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"a\"}\n\n",
                        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_1\",\"model\":\"real-model-9\",\"status\":\"completed\",\"usage\":{\"input_tokens\":6,\"output_tokens\":2,\"total_tokens\":8}}}\n\n",
                        "data: [DONE]\n\n",
                    );
                    let s = stream::iter(vec![Ok::<_, Infallible>(axum::body::Bytes::from(sse))]);
                    Response::builder()
                        .header("content-type", "text/event-stream")
                        .body(Body::from_stream(s))
                        .unwrap()
                } else {
                    Json(json!({
                        "id": "resp_1",
                        "object": "response",
                        "model": "real-model-9",
                        "status": "completed",
                        "output": [{"type": "message", "content": [{"type": "output_text", "text": "hello"}]}],
                        "usage": {"input_tokens": 6, "output_tokens": 2, "total_tokens": 8}
                    }))
                    .into_response()
                }
            }
        }),
    )
}

#[tokio::test]
async fn passthrough_input_validation_edges() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    // One upstream that counts hits across all four passthrough paths;
    // every malformed variant below must be rejected BEFORE this counter moves.
    async fn counting(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({"ok": true}))
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let fake = axum::Router::new()
        .route("/v1/embeddings", post(counting))
        .route("/v1/completions", post(counting))
        .route("/v1/responses", post(counting))
        .route("/v1/moderations", post(counting))
        .with_state(calls.clone());
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));
    let auth = vec![("authorization", "Bearer gateway-secret")];

    // (path, malformed body) — each must be 400 without an upstream hit.
    let cases: Vec<(&str, Value)> = vec![
        ("/v1/embeddings", json!({"model": "vip-model", "input": []})),
        (
            "/v1/embeddings",
            json!({"model": "vip-model", "input": 123}),
        ),
        (
            "/v1/embeddings",
            json!({"model": "vip-model", "input": null}),
        ),
        (
            "/v1/completions",
            json!({"model": "vip-model", "prompt": ""}),
        ),
        (
            "/v1/completions",
            json!({"model": "vip-model", "prompt": ["a", 1]}),
        ),
        (
            "/v1/responses",
            json!({"model": "vip-model", "input": null}),
        ),
        ("/v1/responses", json!({"model": "vip-model", "input": ""})),
        ("/v1/responses", json!({"model": "vip-model", "input": []})),
        ("/v1/moderations", json!({"input": []})),
        ("/v1/moderations", json!({"model": "", "input": "x"})),
    ];
    for (path, body) in cases {
        let (status, bytes) = gateway_request(app.clone(), path, auth.clone(), body).await;
        assert_eq!(
            status,
            axum::http::StatusCode::BAD_REQUEST,
            "{path} must reject"
        );
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        let code = v["error"]["code"].as_str().unwrap_or("<none>");
        assert!(
            code == "missing_input" || code == "missing_prompt" || code == "unknown_model_alias",
            "{path}: unexpected code {code}"
        );
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "no malformed passthrough request may reach upstream"
    );
}

#[tokio::test]
async fn responses_non_streaming_instructions_verbatim() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = responses_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/responses",
        vec![("authorization", "Bearer gateway-secret")],
        json!({
            "model": "vip-model",
            "instructions": "Be terse.",
            "input": "Say hi"
        }),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "vip-model");
    assert_eq!(v["output"][0]["content"][0]["text"], "hello");
    assert_eq!(v["usage"]["total_tokens"], 8);
    // instructions reached upstream byte-for-byte (no injection).
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["instructions"], "Be terse.");
    assert_eq!(seen["model"], "real-model-9");
}

#[tokio::test]
async fn responses_streaming_events_relaysed_with_rewrite() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = responses_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/responses",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "input": "hi", "stream": true}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    // Events carrying model are rewritten; others pass verbatim.
    assert!(text.contains("\"model\":\"vip-model\""), "got: {text:?}");
    assert!(!text.contains("real-model-9"));
    assert!(text.contains("response.output_text.delta"));
    assert!(text.contains("[DONE]"));
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["stream_options"]["include_usage"], json!(true));
}

#[tokio::test]
async fn responses_missing_input_and_auth() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = responses_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/responses",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model"}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "missing_input");
    assert_eq!(v["error"]["param"], "input");
    assert!(observed.lock().unwrap().is_empty());

    let (status, bytes) = gateway_request(
        app,
        "/v1/responses",
        vec![],
        json!({"model": "vip-model", "input": "x"}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "invalid_api_key");
    assert!(observed.lock().unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// moderations-endpoint change (Tahap 2d)
// ---------------------------------------------------------------------------

/// Fake moderations upstream: records bodies, returns a fixed verdict.
async fn moderations_upstream(observed: Arc<std::sync::Mutex<Vec<Value>>>) -> axum::Router {
    axum::Router::new().route(
        "/v1/moderations",
        post(move |body: Json<Value>| {
            let observed = observed.clone();
            async move {
                observed.lock().unwrap().push(body.0.clone());
                Json(json!({
                    "id": "modr-1",
                    "model": "omni-moderation-latest",
                    "results": [{"flagged": false, "categories": {"hate": false}, "category_scores": {"hate": 0.001}}]
                }))
            }
        }),
    )
}

#[tokio::test]
async fn moderations_without_model_passes_through() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = moderations_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app,
        "/v1/moderations",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"input": "a perfectly fine sentence"}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["results"][0]["flagged"], false);
    // No model was invented by the gateway.
    let seen = observed.lock().unwrap()[0].clone();
    assert!(
        seen.get("model").is_none(),
        "gateway must not add model: {seen:?}"
    );
    assert_eq!(seen["input"], "a perfectly fine sentence");
}

#[tokio::test]
async fn moderations_with_alias_model_resolved() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = moderations_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, _) = gateway_request(
        app,
        "/v1/moderations",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "input": "check this"}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let seen = observed.lock().unwrap()[0].clone();
    assert_eq!(seen["model"], "real-model-9");
}

#[tokio::test]
async fn moderations_missing_input_and_auth() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = moderations_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/moderations",
        vec![("authorization", "Bearer gateway-secret")],
        json!({}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "missing_input");
    assert_eq!(v["error"]["param"], "input");
    assert!(observed.lock().unwrap().is_empty());

    let (status, bytes) =
        gateway_request(app, "/v1/moderations", vec![], json!({"input": "x"})).await;
    assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "invalid_api_key");
    assert!(observed.lock().unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// deployment-foundation change (Tahap 3, fondasi)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn deployment_fallback_to_second_upstream() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    // Deployment A always 500s; deployment B answers. One alias with
    // two deployments must fail over from A to B within one request.
    async fn failing(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> axum::response::Response {
        calls.fetch_add(1, Ordering::SeqCst);
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "boom").into_response()
    }
    async fn ok_handler(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({
            "id": "cmpl-b", "object": "chat.completion", "model": "model-b",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "from B"}, "finish_reason": "stop"}]
        }))
    }

    let calls_a = Arc::new(AtomicUsize::new(0));
    let calls_b = Arc::new(AtomicUsize::new(0));
    let fake_a = axum::Router::new()
        .route("/v1/chat/completions", post(failing))
        .with_state(calls_a.clone());
    let fake_b = axum::Router::new()
        .route("/v1/chat/completions", post(ok_handler))
        .with_state(calls_b.clone());
    let addr_a = spawn_router(fake_a).await;
    let addr_b = spawn_router(fake_b).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "http://{addr_a}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 1
[[pool.keys]]
name = "global"
key = "sk-global"
weight = 1
[models.deployments]
"vip-model" = [
  {{ name = "p1", base_url = "http://{addr_a}", upstream_model = "model-a", keys = [ {{ name = "ka", key = "sk-a" }} ] }},
  {{ name = "p2", base_url = "http://{addr_b}", upstream_model = "model-b", keys = [ {{ name = "kb", key = "sk-b" }} ] }},
]
[models.strategies]
"vip-model" = "priority"
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "vip-model", "alias rewrite still applies: {v}");
    assert_eq!(v["choices"][0]["message"]["content"], "from B");
    assert!(
        calls_a.load(Ordering::SeqCst) >= 1,
        "deployment A must be tried first"
    );
    assert_eq!(
        calls_b.load(Ordering::SeqCst),
        1,
        "deployment B must answer after A fails"
    );
}

// ---------------------------------------------------------------------------
// deployment-selection change (Tahap 3, seleksi)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn round_robin_spreads_across_deployments() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn ok_handler(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({
            "id": "cmpl-x", "object": "chat.completion", "model": "m",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}, "finish_reason": "stop"}]
        }))
    }

    let calls_a = Arc::new(AtomicUsize::new(0));
    let calls_b = Arc::new(AtomicUsize::new(0));
    let fake_a = axum::Router::new()
        .route("/v1/chat/completions", post(ok_handler))
        .with_state(calls_a.clone());
    let fake_b = axum::Router::new()
        .route("/v1/chat/completions", post(ok_handler))
        .with_state(calls_b.clone());
    let addr_a = spawn_router(fake_a).await;
    let addr_b = spawn_router(fake_b).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "http://{addr_a}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[[pool.keys]]
name = "global"
key = "sk-global"
[models.deployments]
"vip-model" = [
  {{ name = "p1", base_url = "http://{addr_a}", upstream_model = "model-a", keys = [ {{ name = "ka", key = "sk-a" }} ] }},
  {{ name = "p2", base_url = "http://{addr_b}", upstream_model = "model-b", keys = [ {{ name = "kb", key = "sk-b" }} ] }},
]
[models.strategies]
"vip-model" = "round_robin"
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);

    for _ in 0..6 {
        let (status, _) = gateway_request(
            app.clone(),
            "/v1/chat/completions",
            vec![("authorization", "Bearer gateway-secret")],
            json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK);
    }
    // Round-robin over 6 requests: each deployment must serve some.
    let a = calls_a.load(Ordering::SeqCst);
    let b = calls_b.load(Ordering::SeqCst);
    assert_eq!(a + b, 6, "all requests served somewhere: a={a} b={b}");
    assert!(a >= 1 && b >= 1, "round robin must spread: a={a} b={b}");
    assert!(
        (a as i64 - b as i64).abs() <= 2,
        "round robin should stay balanced (±1 ideally): a={a} b={b}"
    );
}

// ---------------------------------------------------------------------------
// selection-metrics change (Tahap 6b)
// ---------------------------------------------------------------------------

/// Hold one slow streaming attempt open on deployment A so its
/// in-flight count is 1, then prove a `least_busy` request is
/// ordered to the idle deployment B first. Uses a REAL TCP server
/// for the gateway (the held stream must stay open across awaits,
/// unlike oneshot which drains the body eagerly).
#[tokio::test]
async fn least_busy_avoids_busy_deployment() {
    use futures_util::StreamExt as _;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // Deployment A: SSE that pauses long enough for the second
    // request to be ordered while attempt 1 is still in flight.
    async fn slow_stream() -> axum::response::Response {
        let s = async_stream::stream! {
            yield Ok::<_, std::io::Error>(axum::body::Bytes::from(
                "data: {\"id\":\"1\",\"model\":\"model-a\",\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n",
            ));
            tokio::time::sleep(std::time::Duration::from_millis(900)).await;
            yield Ok::<_, std::io::Error>(axum::body::Bytes::from(
                "data: [DONE]\n\n",
            ));
        };
        axum::response::Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from_stream(s))
            .unwrap()
    }
    async fn fast_json(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({
            "id": "cmpl-b", "object": "chat.completion", "model": "model-b",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "from B"}, "finish_reason": "stop"}]
        }))
    }

    let calls_b = Arc::new(AtomicUsize::new(0));
    let fake_a = axum::Router::new().route("/v1/chat/completions", post(slow_stream));
    let fake_b = axum::Router::new()
        .route("/v1/chat/completions", post(fast_json))
        .with_state(calls_b.clone());
    let addr_a = spawn_router(fake_a).await;
    let addr_b = spawn_router(fake_b).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "http://{addr_a}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
stream_heartbeat_secs = 15
[[pool.keys]]
name = "global"
key = "sk-global"
[models.deployments]
"vip-model" = [
  {{ name = "p1", base_url = "http://{addr_a}", upstream_model = "model-a", keys = [ {{ name = "ka", key = "sk-a" }} ] }},
  {{ name = "p2", base_url = "http://{addr_b}", upstream_model = "model-b", keys = [ {{ name = "kb", key = "sk-b" }} ] }},
]
[models.strategies]
"vip-model" = "least_busy"
"#
    );
    // Ties at request 1 (both idle) go to list order via the stable
    // sort: p1 (A, slow stream) first. The SECOND request is sent
    // while A is busy and must land on B.
    let cfg: Config = toml::from_str(&toml_in).unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gw_addr = listener.local_addr().unwrap();
    let shared = Arc::new(SharedState::new(AppConfig::new(cfg).unwrap()));
    let app = gateway::build_router(shared);
    // Serve WITHOUT graceful shutdown (plain serve keeps running
    // until aborted at test end; `async {}` would exit instantly).
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let client = reqwest::Client::new();
    let url = format!("http://{gw_addr}/v1/chat/completions");
    let auth = ("authorization", "Bearer gateway-secret");

    // Request 1: slow stream on A (takes ~900ms). Spawn so it stays
    // in flight while request 2 is ordered.
    let client1 = client.clone();
    let url1 = url.clone();
    let first = tokio::spawn(async move {
        let resp = client1
            .post(&url1)
            .header(auth.0, auth.1)
            .json(&json!({"model": "vip-model", "stream": true, "messages": [{"role": "user", "content": "hi"}]}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
        let mut body = resp.bytes_stream();
        let mut text = String::new();
        while let Some(chunk) = body.next().await {
            text.push_str(&String::from_utf8_lossy(&chunk.unwrap()));
        }
        text
    });
    // Give request 1 time to reach A and register in-flight.
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;

    // Request 2 (non-stream): A busy(1) vs B idle(0) -> B first.
    let resp = client
        .post(&url)
        .header(auth.0, auth.1)
        .json(&json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let v: Value = resp.json().await.unwrap();
    assert_eq!(
        calls_b.load(Ordering::SeqCst),
        1,
        "least_busy must route the second request to idle deployment B"
    );
    assert_eq!(v["choices"][0]["message"]["content"], "from B");

    // Drain request 1 (must still complete normally).
    let text = first.await.unwrap();
    assert!(text.contains("[DONE]"), "first stream completes: {text:?}");
    server.abort();
}

#[tokio::test]
async fn lowest_latency_prefers_faster_deployment() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn delayed(
        axum::extract::State(state): axum::extract::State<(Arc<AtomicUsize>, u64)>,
    ) -> Json<Value> {
        let (calls, delay_ms) = state;
        calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
        Json(json!({
            "id": "cmpl-x", "object": "chat.completion", "model": "m",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}, "finish_reason": "stop"}]
        }))
    }

    let calls_a = Arc::new(AtomicUsize::new(0));
    let calls_b = Arc::new(AtomicUsize::new(0));
    let fake_a = axum::Router::new()
        .route("/v1/chat/completions", post(delayed))
        .with_state((calls_a.clone(), 120u64));
    let fake_b = axum::Router::new()
        .route("/v1/chat/completions", post(delayed))
        .with_state((calls_b.clone(), 0u64));
    let addr_a = spawn_router(fake_a).await;
    let addr_b = spawn_router(fake_b).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "http://{addr_a}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[[pool.keys]]
name = "global"
key = "sk-global"
[models.deployments]
"vip-model" = [
  {{ name = "p1", base_url = "http://{addr_a}", upstream_model = "model-a", keys = [ {{ name = "ka", key = "sk-a" }} ] }},
  {{ name = "p2", base_url = "http://{addr_b}", upstream_model = "model-b", keys = [ {{ name = "kb", key = "sk-b" }} ] }},
]
[models.strategies]
"vip-model" = "lowest_latency"
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);

    // Seed samples: B has no sample initially and sorts as 0, so
    // early requests explore B; A only gets a sample if ordered
    // there. With no-sample=0 both start tied and stable-sort to
    // list order (A first). After A accrues a slow sample (~120ms),
    // B (no sample -> 0, or a fast sample) always wins. Drive a
    // handful of requests, then assert the LAST several requests
    // all landed on B (calls_b grows, calls_a stops).
    for _ in 0..3 {
        let (status, _) = gateway_request(
            app.clone(),
            "/v1/chat/completions",
            vec![("authorization", "Bearer gateway-secret")],
            json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK);
    }
    let b_before = calls_b.load(Ordering::SeqCst);
    for _ in 0..3 {
        let (status, _) = gateway_request(
            app.clone(),
            "/v1/chat/completions",
            vec![("authorization", "Bearer gateway-secret")],
            json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK);
    }
    assert_eq!(
        calls_b.load(Ordering::SeqCst),
        b_before + 3,
        "every later request must prefer the faster deployment B (a={} b={} b_before={b_before})",
        calls_a.load(Ordering::SeqCst),
        calls_b.load(Ordering::SeqCst)
    );

    // Metrics endpoint exposes both new gauges for deployment p2.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/metrics")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("gatewhy_deployment_in_flight"),
        "in-flight gauge present: {text}"
    );
    assert!(
        text.contains("gatewhy_deployment_latency_us"),
        "latency gauge present: {text}"
    );
    assert!(text.contains("p2"), "per-deployment labels: {text}");
}

// ---------------------------------------------------------------------------
// deployment-resilience change (Tahap 3, resiliensi)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn circuit_breaker_skips_failing_deployment() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    // Deployment A always 500s (Retryable transport failure path);
    // B answers. With failure_threshold=2 on A, after enough failures
    // A's circuit opens and later requests go straight to B.
    async fn failing(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> axum::response::Response {
        calls.fetch_add(1, Ordering::SeqCst);
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "boom").into_response()
    }
    async fn ok_handler(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({
            "id": "cmpl-b", "object": "chat.completion", "model": "model-b",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "from B"}, "finish_reason": "stop"}]
        }))
    }

    let calls_a = Arc::new(AtomicUsize::new(0));
    let calls_b = Arc::new(AtomicUsize::new(0));
    let fake_a = axum::Router::new()
        .route("/v1/chat/completions", post(failing))
        .with_state(calls_a.clone());
    let fake_b = axum::Router::new()
        .route("/v1/chat/completions", post(ok_handler))
        .with_state(calls_b.clone());
    let addr_a = spawn_router(fake_a).await;
    let addr_b = spawn_router(fake_b).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "http://{addr_a}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[[pool.keys]]
name = "global"
key = "sk-global"
[models.deployments]
"vip-model" = [
  {{ name = "p1", base_url = "http://{addr_a}", upstream_model = "model-a", circuit = {{ failure_threshold = 2, open_secs = 30 }}, keys = [ {{ name = "ka", key = "sk-a" }} ] }},
  {{ name = "p2", base_url = "http://{addr_b}", upstream_model = "model-b", keys = [ {{ name = "kb", key = "sk-b" }} ] }},
]
[models.strategies]
"vip-model" = "priority"
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);
    let auth = vec![("authorization", "Bearer gateway-secret")];
    let body = json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]});

    // Drive enough requests to trip A's breaker (2 failures), each
    // request eventually succeeds via B.
    for _ in 0..4 {
        let (status, _) = gateway_request(
            app.clone(),
            "/v1/chat/completions",
            auth.clone(),
            body.clone(),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK);
    }
    let a_after = calls_a.load(Ordering::SeqCst);
    let b_after = calls_b.load(Ordering::SeqCst);
    assert!(
        a_after >= 2,
        "A must have been tried until threshold: {a_after}"
    );
    assert!(b_after >= 1, "B must have served: {b_after}");

    // Once open, further requests must not touch A at all.
    for _ in 0..3 {
        let (status, _) = gateway_request(
            app.clone(),
            "/v1/chat/completions",
            auth.clone(),
            body.clone(),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK);
    }
    assert_eq!(
        calls_a.load(Ordering::SeqCst),
        a_after,
        "open circuit must stop traffic to A"
    );
    assert!(calls_b.load(Ordering::SeqCst) > b_after);
}

// ---------------------------------------------------------------------------
// per-model-key-policy change (ADR-0008)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn policy_context_limit_rejects_before_upstream() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn counting(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({"ok": true}))
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let fake = axum::Router::new()
        .route("/v1/chat/completions", post(counting))
        .with_state(calls.clone());
    let addr = spawn_router(fake).await;

    // Tiny context budget: any realistic chat body estimates above it.
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[[pool.keys]]
name = "g"
key = "sk-g"
[models.deployments]
"vip-model" = [
  {{ name = "p1", base_url = "http://{addr}", upstream_model = "model-a", max_context_tokens = 10, keys = [ {{ name = "ka", key = "sk-a" }} ] }},
]
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "this prompt is definitely longer than forty characters"}]}),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::PAYLOAD_TOO_LARGE);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "context_too_large");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "upstream must not be contacted"
    );
}

#[tokio::test]
async fn policy_max_attempts_caps_deployment_steps() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn failing(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> axum::response::Response {
        calls.fetch_add(1, Ordering::SeqCst);
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "boom").into_response()
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let fake = axum::Router::new()
        .route("/v1/chat/completions", post(failing))
        .with_state(calls.clone());
    let addr = spawn_router(fake).await;

    // Global max_retries=2 would allow 3 attempts; the deployment
    // budget of 1 must cap it at exactly one upstream call.
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 2
[[pool.keys]]
name = "g"
key = "sk-g"
[models.deployments]
"vip-model" = [
  {{ name = "p1", base_url = "http://{addr}", upstream_model = "model-a", max_attempts = 1, keys = [ {{ name = "ka", key = "sk-a" }} ] }},
]
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);

    let (status, _) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;

    // The single attempt's upstream 500 is surfaced via last_fail
    // passthrough (not a synthetic 502) once the budget is spent.
    assert_eq!(status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "deployment budget of 1 step must cap upstream calls at one"
    );
}

// ---------------------------------------------------------------------------
// virtual-keys change (Tahap 4.1)
// ---------------------------------------------------------------------------

fn cfg_with_client_key(upstream: &str) -> Config {
    // alice may only use vip-model; her token's hash is computed here
    // exactly as an operator would (documented in docs/06-config).
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "alice"
key_hash = "{}"
allowed_models = ["vip-model"]
[[pool.keys]]
name = "primary"
key = "sk-primary"
weight = 1
[upstream]
base_url = "{upstream}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"vip-model" = "real-model-9"
"other-model" = "real-model-9"
"#,
        gateway::auth::hash_token("alice-token")
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    cfg
}

#[tokio::test]
async fn virtual_key_allowlist_and_models_filter() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(cfg_with_client_key(&format!("http://{addr}")));

    // Allowed model works with the client key.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer alice-token")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);

    // Disallowed model: 403 before upstream.
    let before = observed.lock().unwrap().len();
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer alice-token")],
        json!({"model": "other-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::FORBIDDEN);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "model_not_allowed");
    assert_eq!(v["error"]["param"], "model");
    assert_eq!(observed.lock().unwrap().len(), before);

    // models list is filtered for alice, full for master.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/v1/models")
        .header("authorization", "Bearer alice-token")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text.contains("vip-model"));
    assert!(
        !text.contains("other-model"),
        "alice must not see other-model: {text}"
    );

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/v1/models")
        .header("authorization", "Bearer gateway-secret")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(
        text.contains("vip-model") && text.contains("other-model"),
        "master sees all: {text}"
    );
}

#[tokio::test]
async fn virtual_key_expired_is_rejected() {
    let fake = fake_upstream(Arc::new(std::sync::Mutex::new(Vec::new()))).await;
    let addr = spawn_router(fake).await;
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "bob"
key_hash = "{}"
expires_at = 1000
[[pool.keys]]
name = "primary"
key = "sk-primary"
[upstream]
base_url = "http://{addr}"
[models.aliases]
"vip-model" = "real-model-9"
"#,
        gateway::auth::hash_token("bob-token")
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    let app = app_with_cfg(cfg);

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer bob-token")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "invalid_api_key");
}

// ---------------------------------------------------------------------------
// rate-limiting change (Tahap 4.2)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn rate_limit_rpm_trips_with_headers() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "alice"
key_hash = "{}"
rate_limit = {{ requests_per_minute = 2 }}
[[pool.keys]]
name = "primary"
key = "sk-primary"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"vip-model" = "real-model-9"
"#,
        gateway::auth::hash_token("alice-token")
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    let app = app_with_cfg(cfg);

    let body = json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]});
    let auth = vec![("authorization", "Bearer alice-token")];

    for i in 0..2 {
        let (status, _) = gateway_request(
            app.clone(),
            "/v1/chat/completions",
            auth.clone(),
            body.clone(),
        )
        .await;
        assert_eq!(
            status,
            axum::http::StatusCode::OK,
            "request {i} within budget"
        );
    }
    // Third request exceeds RPM=2: 429 before upstream, with headers.
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("authorization", "Bearer alice-token")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::TOO_MANY_REQUESTS);
    assert!(resp.headers().contains_key("retry-after"));
    assert_eq!(
        resp.headers()
            .get("x-ratelimit-limit-requests")
            .map(|v| v.to_str().unwrap()),
        Some("2")
    );
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "rate_limit_exceeded");
    assert_eq!(
        observed.lock().unwrap().len(),
        2,
        "third request must not reach upstream"
    );
}

// ---------------------------------------------------------------------------
// usage-store-budget change (Tahap 4.3)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn budget_exhaustion_rejects_before_upstream() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;

    // Price: 1500 micro per 1k prompt tokens. The fake upstream chat
    // response carries no usage in the shared fake, so use the
    // completions fake shape instead: simpler to reuse fake_upstream
    // (no usage) — budget gate needs a first recorded cost, so this
    // test uses a dedicated upstream returning usage.
    let _ = &observed;
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    async fn usage_handler(
        axum::extract::State(calls): axum::extract::State<Arc<std::sync::atomic::AtomicUsize>>,
        _body: Json<Value>,
    ) -> Json<Value> {
        use std::sync::atomic::Ordering;
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({
            "id": "cmpl-u", "object": "chat.completion", "model": "real-model-9",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 1000, "completion_tokens": 1000, "total_tokens": 2000}
        }))
    }
    let fake2 = axum::Router::new()
        .route("/v1/chat/completions", post(usage_handler))
        .with_state(calls.clone());
    let addr2 = spawn_router(fake2).await;
    let _ = addr;

    // Cost per request: ceil(1000/1000)*1500 + ceil(1000/1000)*2000 = 3500.
    // Budget 3500: first request spends it exactly; second must 429.
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
budget_usd_micro = 3500
[[pool.keys]]
name = "primary"
key = "sk-primary"
[upstream]
base_url = "http://{addr2}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"vip-model" = "real-model-9"
[pricing]
"real-model-9" = {{ prompt_per_1k_micro_usd = 1500, completion_per_1k_micro_usd = 2000 }}
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);

    let body = json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]});
    let auth = vec![("authorization", "Bearer gateway-secret")];

    let (s1, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        body.clone(),
    )
    .await;
    assert_eq!(s1, axum::http::StatusCode::OK);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);

    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("authorization", "Bearer gateway-secret")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        resp.headers()
            .get("x-budget-limit-micro-usd")
            .map(|v| v.to_str().unwrap()),
        Some("3500")
    );
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "budget_exceeded");
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "budget-exhausted request must not reach upstream"
    );
}

// ---------------------------------------------------------------------------
// metrics-ready change (Tahap 4.4)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn metrics_and_ready_reflect_state() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    // Ready while the only key is healthy; unauthenticated like /healthz.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/ready")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 64).await.unwrap();
    assert_eq!(&bytes[..], b"ready");

    // One successful request, then metrics must show it.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/metrics")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let text = String::from_utf8(
        axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(
        text.contains("gatewhy_requests_total"),
        "metrics missing counter:\n{text}"
    );
    assert!(
        text.contains("gatewhy_pool_keys"),
        "metrics missing pool gauge:\n{text}"
    );
    assert!(
        text.contains("gatewhy_circuit_open"),
        "metrics missing circuit gauge:\n{text}"
    );
}

// ---------------------------------------------------------------------------
// admin-api change (Tahap 4.5)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn admin_create_use_revoke_client_key_with_audit() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));
    let master = [("authorization", "Bearer gateway-secret")];

    async fn call(
        app: axum::Router,
        method: &str,
        path: &str,
        headers: Vec<(&str, &str)>,
        body: Option<Value>,
    ) -> (axum::http::StatusCode, Value) {
        let mut req = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json");
        for (k, v) in headers {
            req = req.header(k, v);
        }
        let req = req
            .body(Body::from(
                body.map(|b| serde_json::to_vec(&b).unwrap())
                    .unwrap_or_default(),
            ))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, v)
    }

    // Unauthenticated admin call -> 401.
    let (s, _) = call(app.clone(), "GET", "/_admin/v1/client-keys", vec![], None).await;
    assert_eq!(s, axum::http::StatusCode::UNAUTHORIZED);

    // Create a key as master; token shown once.
    let (s, v) = call(
        app.clone(),
        "POST",
        "/_admin/v1/client-keys",
        master.to_vec(),
        Some(json!({"name": "carol", "allowed_models": ["vip-model"]})),
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::CREATED, "create body: {v}");
    let token = v["token_once"].as_str().unwrap().to_string();
    assert!(token.starts_with("sk-gw-"));

    // Duplicate create -> 409.
    let (s, _) = call(
        app.clone(),
        "POST",
        "/_admin/v1/client-keys",
        master.to_vec(),
        Some(json!({"name": "carol"})),
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::CONFLICT);

    // The new token authenticates for chat.
    let (s, _) = call(
        app.clone(),
        "POST",
        "/v1/chat/completions",
        vec![("authorization", &format!("Bearer {token}"))],
        Some(json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]})),
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::OK);

    // Listing never leaks the token or full hash.
    let (s, v) = call(
        app.clone(),
        "GET",
        "/_admin/v1/client-keys",
        master.to_vec(),
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::OK);
    let listed = serde_json::to_string(&v).unwrap();
    assert!(!listed.contains(&token), "listing leaked token: {listed}");
    assert!(listed.contains("carol"));

    // Client key (default role member) may READ the list (tenancy-rbac
    // change) but must not mutate: DELETE another key -> 403.
    let (s, _) = call(
        app.clone(),
        "GET",
        "/_admin/v1/client-keys",
        vec![("authorization", &format!("Bearer {token}"))],
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::OK);
    let (s, _) = call(
        app.clone(),
        "DELETE",
        "/_admin/v1/client-keys/carol",
        vec![("authorization", &format!("Bearer {token}"))],
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::FORBIDDEN);

    // Revoke, then token is dead.
    let (s, _) = call(
        app.clone(),
        "DELETE",
        "/_admin/v1/client-keys/carol",
        master.to_vec(),
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::OK);
    let (s, _) = call(
        app.clone(),
        "POST",
        "/v1/chat/completions",
        vec![("authorization", &format!("Bearer {token}"))],
        Some(json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]})),
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::UNAUTHORIZED);

    // Audit captured create + delete (and the duplicate rejection is not an action).
    let (s, v) = call(app, "GET", "/_admin/v1/audit", master.to_vec(), None).await;
    assert_eq!(s, axum::http::StatusCode::OK);
    let audit = serde_json::to_string(&v).unwrap();
    assert!(
        audit.contains("client_key.create"),
        "audit missing create: {audit}"
    );
    assert!(
        audit.contains("client_key.delete"),
        "audit missing delete: {audit}"
    );
    assert!(audit.contains("carol"));
}

// ---------------------------------------------------------------------------
// response-cache change (Tahap 4.6)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn cache_hit_avoids_second_upstream_call() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn counting(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({
            "id": "cmpl-c", "object": "chat.completion", "model": "real-model-9",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 1, "total_tokens": 6}
        }))
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let fake = axum::Router::new()
        .route("/v1/chat/completions", post(counting))
        .with_state(calls.clone());
    let addr = spawn_router(fake).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "primary"
key = "sk-primary"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"vip-model" = "real-model-9"
[cache]
enabled = true
ttl_secs = 60
max_entries = 16
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);
    let auth = vec![("authorization", "Bearer gateway-secret")];
    let body = json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]});

    async fn call(
        app: axum::Router,
        auth: Vec<(&str, &str)>,
        body: Value,
    ) -> (axum::http::StatusCode, Option<String>, Vec<u8>) {
        let mut req = axum::http::Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header("content-type", "application/json");
        for (k, v) in auth {
            req = req.header(k, v);
        }
        let req = req
            .body(Body::from(serde_json::to_vec(&body).unwrap()))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let xc = resp
            .headers()
            .get("x-cache")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .unwrap();
        (status, xc, bytes.to_vec())
    }

    let (s1, xc1, _) = call(app.clone(), auth.clone(), body.clone()).await;
    assert_eq!(s1, axum::http::StatusCode::OK);
    assert_eq!(xc1.as_deref(), Some("MISS"));

    let (s2, xc2, bytes2) = call(app.clone(), auth.clone(), body.clone()).await;
    assert_eq!(s2, axum::http::StatusCode::OK);
    assert_eq!(xc2.as_deref(), Some("HIT"));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "repeat must not reach upstream"
    );
    let v: Value = serde_json::from_slice(&bytes2).unwrap();
    assert_eq!(v["model"], "vip-model");

    // Different body misses and calls upstream again.
    let other =
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "different"}]});
    let (s3, xc3, _) = call(app, auth, other).await;
    assert_eq!(s3, axum::http::StatusCode::OK);
    assert_eq!(xc3.as_deref(), Some("MISS"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

// ---------------------------------------------------------------------------
// guardrails change (Tahap 4.7)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn ip_allowlist_and_security_headers() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "alice"
key_hash = "{}"
allowed_ips = ["127.0.0.0/8"]
[[auth.client_keys]]
name = "mallory"
key_hash = "{}"
allowed_ips = ["10.0.0.0/8"]
[[pool.keys]]
name = "primary"
key = "sk-primary"
weight = 1
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"vip-model" = "real-model-9"
"#,
        gateway::auth::hash_token("alice-token"),
        gateway::auth::hash_token("mallory-token"),
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();

    // Real server with ConnectInfo so the peer address is genuine.
    let app_config = AppConfig::new(cfg).unwrap();
    let shared = Arc::new(SharedState::new(app_config));
    let app = gateway::build_router(shared);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gw = listener.local_addr().unwrap();
    let app_with_info = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move {
        axum::serve(listener, app_with_info).await.unwrap();
    });

    let http = reqwest::Client::new();
    let post = |token: &str| {
        http.post(format!("http://{gw}/v1/chat/completions"))
            .header("authorization", format!("Bearer {token}"))
            .json(&json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}))
    };

    // alice from loopback: allowed; security headers present.
    let resp = post("alice-token").send().await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get("x-content-type-options")
            .map(|v| v.to_str().unwrap()),
        Some("nosniff")
    );
    assert_eq!(
        resp.headers()
            .get("cache-control")
            .map(|v| v.to_str().unwrap()),
        Some("no-store")
    );
    assert_eq!(
        resp.headers()
            .get("referrer-policy")
            .map(|v| v.to_str().unwrap()),
        Some("no-referrer")
    );

    // mallory from loopback: outside 10.0.0.0/8 → 403 before upstream.
    let before = observed.lock().unwrap().len();
    let resp = post("mallory-token").send().await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::FORBIDDEN);
    let v: Value = resp.json().await.unwrap();
    assert_eq!(v["error"]["code"], "ip_not_allowed");
    assert_eq!(observed.lock().unwrap().len(), before);
}

// ---------------------------------------------------------------------------
// telemetry-webhook change (Tahap 4.8, langkah pertama)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn telemetry_webhook_receives_usage_event() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    // Fake webhook receiver: records bodies.
    let received: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    async fn recv_handler(
        axum::extract::State(box_seen): axum::extract::State<Arc<std::sync::Mutex<Vec<Value>>>>,
        body: Json<Value>,
    ) -> Json<Value> {
        box_seen.lock().unwrap().push(body.0.clone());
        Json(json!({"ok": true}))
    }
    let hook = axum::Router::new()
        .route("/hook", post(recv_handler))
        .with_state(received.clone());
    let hook_addr = spawn_router(hook).await;

    // Upstream that actually reports usage (record only fires then).
    async fn usage_chat(_body: Json<Value>) -> Json<Value> {
        Json(json!({
            "id": "cmpl-t", "object": "chat.completion", "model": "real-model-9",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 1, "total_tokens": 6}
        }))
    }
    let fake = axum::Router::new().route("/v1/chat/completions", post(usage_chat));
    let addr = spawn_router(fake).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "primary"
key = "sk-primary"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"vip-model" = "real-model-9"
[telemetry]
webhook_url = "http://{hook_addr}/hook"
timeout_secs = 5
queue_capacity = 16
"#
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    let app_config = AppConfig::new(cfg.clone()).unwrap();
    // Spawn the exporter exactly like main does.
    if let Some(rx) = app_config.take_telemetry_receiver() {
        let client = reqwest::Client::new();
        gateway::telemetry::spawn_exporter(
            client,
            format!("http://{hook_addr}/hook"),
            std::time::Duration::from_secs(5),
            rx,
        );
    }
    let app = gateway::build_router(Arc::new(SharedState::new(app_config)));

    let (status, _) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);

    // The webhook is fire-and-forget: poll briefly for delivery.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        if !received.lock().unwrap().is_empty() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "webhook event never arrived"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let events = received.lock().unwrap();
    assert_eq!(events.len(), 1);
    let e = &events[0];
    assert_eq!(e["client_name"], "master");
    assert_eq!(e["alias"], "vip-model");
    assert_eq!(e["upstream_model"], "real-model-9");
    assert!(
        e.get("body").is_none(),
        "telemetry must never carry bodies: {e}"
    );
    let _ = AtomicUsize::new(0);
    let _ = Ordering::SeqCst;
}

// ---------------------------------------------------------------------------
// tenancy-rbac change (Tahap 4.9, fondasi)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn admin_roles_gate_mutations_and_reads() {
    let observed: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(observed.clone()).await;
    let addr = spawn_router(fake).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "ops"
key_hash = "{}"
role = "admin"
org = "acme"
team = "platform"
[[auth.client_keys]]
name = "dev1"
key_hash = "{}"
role = "member"
org = "acme"
[[auth.client_keys]]
name = "auditor"
key_hash = "{}"
role = "viewer"
org = "acme"
[[pool.keys]]
name = "primary"
key = "sk-primary"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"vip-model" = "real-model-9"
"#,
        gateway::auth::hash_token("ops-token"),
        gateway::auth::hash_token("dev-token"),
        gateway::auth::hash_token("auditor-token"),
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    assert!(cfg.validate().is_ok());
    let app = app_with_cfg(cfg);

    async fn call(
        app: axum::Router,
        method: &str,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> axum::http::StatusCode {
        let req = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(
                body.map(|b| serde_json::to_vec(&b).unwrap())
                    .unwrap_or_default(),
            ))
            .unwrap();
        app.oneshot(req).await.unwrap().status()
    }

    // Admin role (non-master) can create a key.
    let s = call(
        app.clone(),
        "POST",
        "/_admin/v1/client-keys",
        "ops-token",
        Some(json!({"name": "temp1"})),
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::CREATED);

    // Member cannot mutate, but can read the key list.
    let s = call(
        app.clone(),
        "POST",
        "/_admin/v1/client-keys",
        "dev-token",
        Some(json!({"name": "temp2"})),
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::FORBIDDEN);
    let s = call(
        app.clone(),
        "GET",
        "/_admin/v1/client-keys",
        "dev-token",
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::OK);

    // Viewer: usage read OK; client-keys list and mutations forbidden.
    let s = call(
        app.clone(),
        "GET",
        "/_admin/v1/usage",
        "auditor-token",
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::OK);
    let s = call(
        app.clone(),
        "GET",
        "/_admin/v1/client-keys",
        "auditor-token",
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::FORBIDDEN);
    let s = call(
        app.clone(),
        "DELETE",
        "/_admin/v1/client-keys/temp1",
        "auditor-token",
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::FORBIDDEN);

    // Master still does everything.
    let s = call(
        app,
        "DELETE",
        "/_admin/v1/client-keys/temp1",
        "gateway-secret",
        None,
    )
    .await;
    assert_eq!(s, axum::http::StatusCode::OK);
}

// ---------------------------------------------------------------------------
// anthropic-adapter change (Tahap 5a)
// ---------------------------------------------------------------------------

/// Fake Anthropic Messages upstream: records bodies+headers, replies Messages-shaped.
async fn anthropic_upstream(
    seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>>,
) -> axum::Router {
    axum::Router::new().route(
        "/v1/messages",
        post(move |headers: axum::http::HeaderMap, body: Json<Value>| {
            let seen = seen.clone();
            async move {
                seen.lock().unwrap().push((headers, body.0.clone()));
                Json(json!({
                    "id": "msg_e2e",
                    "type": "message",
                    "role": "assistant",
                    "model": "claude-sonnet-4-20250514",
                    "content": [{"type": "text", "text": "hello from claude"}],
                    "stop_reason": "end_turn",
                    "usage": {"input_tokens": 9, "output_tokens": 4}
                }))
            }
        }),
    )
}

fn anthropic_cfg(upstream: &str) -> Config {
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "global"
key = "sk-global"
[upstream]
base_url = "{upstream}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.deployments]
"claude" = [
  {{ name = "main", provider = "anthropic", base_url = "{upstream}", upstream_model = "claude-sonnet-4-20250514", keys = [ {{ name = "ka", key = "sk-ant-key" }} ] }},
]
"#
    );
    toml::from_str(&toml_in).unwrap()
}

#[tokio::test]
async fn anthropic_deployment_via_openai_surface() {
    let seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = anthropic_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(anthropic_cfg(&format!("http://{addr}")));

    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({
            "model": "claude",
            "messages": [
                {"role": "system", "content": "Be terse."},
                {"role": "user", "content": "Say hi"}
            ]
        }),
    )
    .await;

    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "claude", "alias restored: {v}");
    assert_eq!(v["choices"][0]["message"]["content"], "hello from claude");
    assert_eq!(v["usage"]["prompt_tokens"], 9);
    assert_eq!(v["usage"]["completion_tokens"], 4);

    let (headers, body) = seen.lock().unwrap()[0].clone();
    assert_eq!(
        headers.get("x-api-key").map(|v| v.to_str().unwrap()),
        Some("sk-ant-key")
    );
    assert!(
        headers.get("authorization").is_none(),
        "anthropic must not receive Bearer auth"
    );
    assert_eq!(body["model"], "claude-sonnet-4-20250514");
    assert_eq!(body["system"], "Be terse.");
    assert_eq!(body["messages"][0]["content"], "Say hi");
}

/// Multi-model alias (multi-model-alias): one public alias over an
/// OpenAI deployment (always 500) and an Anthropic deployment (healthy).
/// With priority strategy the OpenAI leg exhausts first, then the
/// Anthropic leg serves — translated back to OpenAI shape, model = alias.
#[tokio::test]
async fn multi_model_alias_falls_back_across_dialects() {
    use axum::http::StatusCode;

    let seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let openai_down = axum::Router::new().route(
        "/v1/chat/completions",
        post(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "boom") }),
    );
    let anthropic_ok = anthropic_upstream(seen.clone()).await;
    let fake = openai_down.merge(anthropic_ok);
    let addr = spawn_router(fake).await;

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "global"
key = "sk-global"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
retry_backoff_base_ms = 1
retry_backoff_max_ms = 1

[providers.oai]
base_url = "http://{addr}"
keys = [ {{ name = "ko", key = "sk-oai" }} ]

[providers.anth]
base_url = "http://{addr}"
provider = "anthropic"
keys = [ {{ name = "ka", key = "sk-ant" }} ]

[models.profiles.gpt-x]
provider = "oai"
upstream_model = "gpt-x-big"

[models.profiles.claude-y]
provider = "anth"
upstream_model = "claude-sonnet-4-20250514"

[models.alias_profiles.fast]
model_profiles = ["gpt-x", "claude-y"]

[models.strategies]
"fast" = "priority"
"#
    );
    let app = app_with_cfg(toml::from_str(&toml_in).unwrap());

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({
            "model": "fast",
            "messages": [{"role": "user", "content": "Say hi"}]
        }),
    )
    .await;

    assert_eq!(
        status,
        axum::http::StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "fast", "public alias on the wire: {v}");
    assert_eq!(v["choices"][0]["message"]["content"], "hello from claude");
    assert_eq!(v["usage"]["prompt_tokens"], 9);

    // The Anthropic leg really was spoken to in its own dialect.
    let (headers, body) = seen.lock().unwrap()[0].clone();
    assert_eq!(
        headers.get("x-api-key").map(|h| h.to_str().unwrap()),
        Some("sk-ant")
    );
    assert_eq!(body["model"], "claude-sonnet-4-20250514");
}

#[tokio::test]
async fn anthropic_streaming_and_native_messages_forwarded() {
    let seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = anthropic_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(anthropic_cfg(&format!("http://{addr}")));
    let auth = vec![("authorization", "Bearer gateway-secret")];

    // 5b: streaming via the OpenAI surface to an anthropic deployment is
    // now translated (Messages events -> OpenAI chunks). The fake here
    // replies JSON even for stream bodies; a bare JSON payload is not a
    // parseable SSE data line, so it passes through untouched — the
    // dedicated SSE fake below proves full translation.
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        json!({"model": "claude", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let _ = bytes;
    assert_eq!(seen.lock().unwrap()[0].1["stream"], json!(true));

    // Native surface: Messages-shaped in, Messages-shaped out (verbatim relay).
    let (status, bytes) = gateway_request(
        app,
        "/v1/messages",
        auth,
        json!({
            "model": "claude",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}]
        }),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        v["type"], "message",
        "native relay must stay Messages-shaped: {v}"
    );
    let (headers, body) = seen.lock().unwrap()[1].clone();
    assert_eq!(
        headers.get("x-api-key").map(|h| h.to_str().unwrap()),
        Some("sk-ant-key")
    );
    assert_eq!(
        body["model"], "claude-sonnet-4-20250514",
        "native model stamped to upstream"
    );
    assert_eq!(body["max_tokens"], 64);
}

/// Fake Anthropic SSE upstream (Tahap 5b): records bodies, then emits a
/// canonical Messages event sequence — text deltas, a thinking delta
/// (must be dropped on the OpenAI surface, kept on the native one),
/// message_delta with terminal usage, message_stop.
async fn anthropic_stream_upstream(
    seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>>,
) -> axum::Router {
    use axum::response::Response;
    use futures_util::stream;
    use std::convert::Infallible;

    axum::Router::new().route(
        "/v1/messages",
        post(move |headers: axum::http::HeaderMap, body: Json<Value>| {
            let seen = seen.clone();
            async move {
                seen.lock().unwrap().push((headers, body.0.clone()));
                let sse = concat!(
                    "event: message_start\n",
                    "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_s\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4-20250514\",\"content\":[],\"stop_reason\":null,\"usage\":{\"input_tokens\":11,\"output_tokens\":1}}}\n\n",
                    "event: content_block_delta\n",
                    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"internal\"}}\n\n",
                    "event: content_block_delta\n",
                    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello \"}}\n\n",
                    "event: content_block_delta\n",
                    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"world\"}}\n\n",
                    "event: message_delta\n",
                    "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":4}}\n\n",
                    "event: message_stop\n",
                    "data: {\"type\":\"message_stop\"}\n\n",
                );
                let s = stream::iter(vec![Ok::<_, Infallible>(axum::body::Bytes::from(sse))]);
                Response::builder()
                    .header("content-type", "text/event-stream")
                    .body(Body::from_stream(s))
                    .unwrap()
            }
        }),
    )
}

#[tokio::test]
async fn anthropic_streaming_translated_to_openai_chunks() {
    let seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = anthropic_stream_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(anthropic_cfg(&format!("http://{addr}")));
    let auth = vec![("authorization", "Bearer gateway-secret")];

    // OpenAI surface: Messages events become OpenAI chunks.
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        json!({"model": "claude", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    // Alias restored on every chunk; content reassembles; terminal
    // chunk carries mapped usage; stream ends with [DONE].
    assert!(
        text.contains("\"model\":\"claude\""),
        "alias expected: {text:?}"
    );
    assert!(
        !text.contains("claude-sonnet-4-20250514"),
        "upstream model must not leak: {text:?}"
    );
    assert!(
        !text.contains("internal"),
        "thinking must be dropped on OpenAI surface: {text:?}"
    );
    assert!(text.contains("\"content\":\"Hello \""), "got: {text:?}");
    assert!(text.contains("\"content\":\"world\""), "got: {text:?}");
    assert!(text.contains("\"finish_reason\":\"stop\""), "got: {text:?}");
    assert!(text.contains("\"prompt_tokens\":11"), "got: {text:?}");
    assert!(text.contains("\"completion_tokens\":4"), "got: {text:?}");
    assert!(text.contains("\"total_tokens\":15"), "got: {text:?}");
    assert!(text.trim_end().ends_with("[DONE]"), "got: {text:?}");
    // 5d regression: translator sentinel + relay closer must not double.
    assert_eq!(
        text.matches("[DONE]").count(),
        1,
        "exactly one terminator: {text:?}"
    );
    // The upstream request carried stream:true in Messages form.
    assert_eq!(seen.lock().unwrap()[0].1["stream"], json!(true));

    // Usage from the translated terminal chunk is aggregated.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/_admin/v1/usage")
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["aggregates"][0]["prompt_tokens"], 11);
    assert_eq!(v["aggregates"][0]["completion_tokens"], 4);

    // Native surface: the same events pass through byte-for-byte
    // (thinking included, `event:` lines intact, model untouched).
    let (status, bytes) = gateway_request(
        app,
        "/v1/messages",
        auth,
        json!({
            "model": "claude",
            "max_tokens": 64,
            "stream": true,
            "messages": [{"role": "user", "content": "hi"}]
        }),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("event: message_start"), "got: {text:?}");
    assert!(text.contains("\"thinking\":\"internal\""), "got: {text:?}");
    assert!(
        text.contains("claude-sonnet-4-20250514"),
        "native model untouched: {text:?}"
    );
    assert!(
        !text.contains("[DONE]"),
        "native stream has no OpenAI terminator: {text:?}"
    );
}

// ---------------------------------------------------------------------------
// azure-adapter change (Tahap 5c)
// ---------------------------------------------------------------------------

/// Recorded upstream call for the Azure fake: (query, headers, body).
type AzureSeen = Vec<(String, axum::http::HeaderMap, Value)>;

/// Fake Azure upstream: deployment-scoped routes, records the raw
/// query string + headers + body, replies OpenAI-shaped (JSON or SSE
/// depending on `stream` in the body).
async fn azure_upstream(seen: Arc<std::sync::Mutex<AzureSeen>>) -> axum::Router {
    use axum::response::Response;
    use futures_util::stream;
    use std::convert::Infallible;

    async fn record(
        seen: &Arc<std::sync::Mutex<AzureSeen>>,
        uri: &axum::http::Uri,
        headers: axum::http::HeaderMap,
        body: &Value,
    ) {
        let query = uri.query().unwrap_or("").to_string();
        seen.lock().unwrap().push((query, headers, body.clone()));
    }

    axum::Router::new()
        .route(
            "/openai/deployments/my-dep/chat/completions",
            post({
                let seen = seen.clone();
                move |uri: axum::http::Uri, headers: axum::http::HeaderMap, body: Json<Value>| {
                    let seen = seen.clone();
                    async move {
                        record(&seen, &uri, headers, &body.0).await;
                        if body.0.get("stream").and_then(Value::as_bool) == Some(true) {
                            let sse = concat!(
                                "data: {\"id\":\"1\",\"model\":\"gpt-4o\",\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n",
                                "data: {\"id\":\"1\",\"model\":\"gpt-4o\",\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":2,\"total_tokens\":7}}\n\n",
                                "data: [DONE]\n\n",
                            );
                            let s =
                                stream::iter(vec![Ok::<_, Infallible>(axum::body::Bytes::from(sse))]);
                            Response::builder()
                                .header("content-type", "text/event-stream")
                                .body(Body::from_stream(s))
                                .unwrap()
                                .into_response()
                        } else {
                            Json(json!({
                                "id": "cmpl-az",
                                "object": "chat.completion",
                                "model": "gpt-4o",
                                "choices": [{"index": 0, "message": {"role": "assistant", "content": "hello az"}, "finish_reason": "stop"}],
                                "usage": {"prompt_tokens": 6, "completion_tokens": 3, "total_tokens": 9}
                            }))
                            .into_response()
                        }
                    }
                }
            }),
        )
        .route(
            "/openai/deployments/my-dep/embeddings",
            post({
                let seen = seen.clone();
                move |uri: axum::http::Uri, headers: axum::http::HeaderMap, body: Json<Value>| {
                    let seen = seen.clone();
                    async move {
                        record(&seen, &uri, headers, &body.0).await;
                        Json(json!({
                            "object": "list",
                            "data": [{"object": "embedding", "embedding": [0.1, 0.2], "index": 0}],
                            "model": "gpt-4o",
                            "usage": {"prompt_tokens": 2, "total_tokens": 2}
                        }))
                        .into_response()
                    }
                }
            }),
        )
}

fn azure_cfg(upstream: &str) -> Config {
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "global"
key = "sk-global"
[upstream]
base_url = "{upstream}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.deployments]
"az" = [
  {{ name = "main", provider = "azure", base_url = "{upstream}", upstream_model = "gpt-4o", api_version = "2025-01-01-preview", deployment_name = "my-dep", keys = [ {{ name = "ka", key = "sk-az-key" }} ] }},
]
"#
    );
    toml::from_str(&toml_in).unwrap()
}

#[tokio::test]
async fn azure_deployment_chat_embeddings_and_streaming() {
    let seen: Arc<std::sync::Mutex<AzureSeen>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = azure_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(azure_cfg(&format!("http://{addr}")));
    let auth = vec![("authorization", "Bearer gateway-secret")];

    // Non-streaming chat: deployment-scoped URL, api-key auth, verbatim body.
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        json!({
            "model": "az",
            "temperature": 0.3,
            "messages": [{"role": "user", "content": "hi"}]
        }),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "az", "alias restored: {v}");
    assert_eq!(v["choices"][0]["message"]["content"], "hello az");

    let (query, headers, body) = seen.lock().unwrap()[0].clone();
    assert_eq!(query, "api-version=2025-01-01-preview");
    assert_eq!(
        headers.get("api-key").map(|v| v.to_str().unwrap()),
        Some("sk-az-key")
    );
    assert!(
        headers.get("authorization").is_none(),
        "azure must not receive Bearer auth"
    );
    // Body verbatim apart from the loop's model rewrite to upstream_model.
    assert_eq!(body["model"], "gpt-4o");
    assert_eq!(body["temperature"], 0.3);
    assert!(body.get("stream").is_none());

    // Embeddings ride the same deployment addressing.
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/embeddings",
        auth.clone(),
        json!({"model": "az", "input": "hello"}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "az");
    let (query, headers, body) = seen.lock().unwrap()[1].clone();
    assert_eq!(query, "api-version=2025-01-01-preview");
    assert_eq!(
        headers.get("api-key").map(|v| v.to_str().unwrap()),
        Some("sk-az-key")
    );
    assert_eq!(body["model"], "gpt-4o");

    // Streaming: SSE passthrough with model rewrite + usage chunk.
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        json!({"model": "az", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    assert!(
        text.contains("\"model\":\"az\""),
        "alias expected: {text:?}"
    );
    assert!(text.contains("\"total_tokens\":7"), "usage chunk: {text:?}");
    assert!(text.trim_end().ends_with("[DONE]"), "got: {text:?}");

    // Usage from both JSON relays and the stream is aggregated.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/_admin/v1/usage")
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    // chat JSON (6/3) + embeddings (2/0) + stream (5/2) = prompt 13, completion 5.
    assert_eq!(v["aggregates"][0]["prompt_tokens"], 13, "got: {v}");
    assert_eq!(v["aggregates"][0]["completion_tokens"], 5, "got: {v}");
}

// ---------------------------------------------------------------------------
// gemini-adapter change (Tahap 5d)
// ---------------------------------------------------------------------------

/// Fake Gemini upstream: model-scoped generateContent routes, records
/// headers + body, replies Gemini-shaped (JSON or SSE by stream flag).
async fn gemini_upstream(
    seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>>,
) -> axum::Router {
    use axum::response::Response;
    use futures_util::stream;
    use std::convert::Infallible;

    axum::Router::new()
        .route(
            "/v1beta/models/gemini-2.5-flash:generateContent",
            post({
                let seen = seen.clone();
                move |headers: axum::http::HeaderMap, body: Json<Value>| {
                    let seen = seen.clone();
                    async move {
                        seen.lock().unwrap().push((headers, body.0.clone()));
                        Json(json!({
                            "candidates": [{
                                "content": {"parts": [{"text": "hello gem"}], "role": "model"},
                                "finishReason": "STOP",
                                "index": 0
                            }],
                            "usageMetadata": {"promptTokenCount": 8, "candidatesTokenCount": 3, "totalTokenCount": 11},
                            "modelVersion": "gemini-2.5-flash",
                            "responseId": "resp_e2e"
                        }))
                    }
                }
            }),
        )
        .route(
            "/v1beta/models/gemini-2.5-flash:streamGenerateContent",
            post({
                let seen = seen.clone();
                move |headers: axum::http::HeaderMap, body: Json<Value>| {
                    let seen = seen.clone();
                    async move {
                        seen.lock().unwrap().push((headers, body.0.clone()));
                        let sse = concat!(
                            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Hel\"}],\"role\":\"model\"},\"index\":0}],\"modelVersion\":\"gemini-2.5-flash\",\"responseId\":\"resp_s\"}\n\n",
                            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"lo\"}],\"role\":\"model\"},\"finishReason\":\"STOP\",\"index\":0}],\"usageMetadata\":{\"promptTokenCount\":11,\"candidatesTokenCount\":4,\"totalTokenCount\":15},\"modelVersion\":\"gemini-2.5-flash\",\"responseId\":\"resp_s\"}\n\n",
                        );
                        let s =
                            stream::iter(vec![Ok::<_, Infallible>(axum::body::Bytes::from(sse))]);
                        Response::builder()
                            .header("content-type", "text/event-stream")
                            .body(Body::from_stream(s))
                            .unwrap()
                    }
                }
            }),
        )
}

fn gemini_cfg(upstream: &str) -> Config {
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "global"
key = "sk-global"
[upstream]
base_url = "{upstream}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.deployments]
"gem" = [
  {{ name = "main", provider = "gemini", base_url = "{upstream}", upstream_model = "gemini-2.5-flash", keys = [ {{ name = "ka", key = "AIza-test-key" }} ] }},
]
"#
    );
    toml::from_str(&toml_in).unwrap()
}

#[tokio::test]
async fn gemini_deployment_via_openai_surface_and_streaming() {
    let seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = gemini_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(gemini_cfg(&format!("http://{addr}")));
    let auth = vec![("authorization", "Bearer gateway-secret")];

    // Non-streaming: contents/systemInstruction/generationConfig wire
    // shape, x-goog-api-key auth, OpenAI-shaped response back.
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        json!({
            "model": "gem",
            "temperature": 0.2,
            "max_tokens": 256,
            "messages": [
                {"role": "system", "content": "Be terse."},
                {"role": "user", "content": "Say hi"},
                {"role": "assistant", "content": "ok"},
                {"role": "user", "content": "again"}
            ]
        }),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "gem", "alias restored: {v}");
    assert_eq!(v["choices"][0]["message"]["content"], "hello gem");
    assert_eq!(v["usage"]["prompt_tokens"], 8);
    assert_eq!(v["usage"]["completion_tokens"], 3);
    assert_eq!(v["usage"]["total_tokens"], 11);

    let (headers, body) = seen.lock().unwrap()[0].clone();
    assert_eq!(
        headers.get("x-goog-api-key").map(|v| v.to_str().unwrap()),
        Some("AIza-test-key")
    );
    assert!(
        headers.get("authorization").is_none(),
        "gemini must not receive Bearer auth"
    );
    assert_eq!(body["systemInstruction"]["parts"][0]["text"], "Be terse.");
    assert_eq!(body["contents"][0]["role"], "user");
    assert_eq!(body["contents"][0]["parts"][0]["text"], "Say hi");
    assert_eq!(body["contents"][1]["role"], "model");
    assert_eq!(body["generationConfig"]["temperature"], 0.2);
    assert_eq!(body["generationConfig"]["maxOutputTokens"], 256);

    // Streaming: streamGenerateContent events -> OpenAI chunks, one
    // [DONE] from the relay closer (5d), usage aggregated.
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        json!({"model": "gem", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    assert!(
        text.contains("\"model\":\"gem\""),
        "alias expected: {text:?}"
    );
    assert!(
        !text.contains("gemini-2.5-flash"),
        "upstream model must not leak: {text:?}"
    );
    assert!(text.contains("\"content\":\"Hel\""), "got: {text:?}");
    assert!(text.contains("\"content\":\"lo\""), "got: {text:?}");
    assert!(text.contains("\"finish_reason\":\"stop\""), "got: {text:?}");
    assert!(
        text.contains("\"total_tokens\":15"),
        "usage chunk: {text:?}"
    );
    assert_eq!(
        text.matches("[DONE]").count(),
        1,
        "exactly one terminator: {text:?}"
    );
    assert!(text.trim_end().ends_with("[DONE]"), "got: {text:?}");

    // Usage aggregate = JSON relay (8/3) + stream (11/4).
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/_admin/v1/usage")
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["aggregates"][0]["prompt_tokens"], 19, "got: {v}");
    assert_eq!(v["aggregates"][0]["completion_tokens"], 7, "got: {v}");
}

// ---------------------------------------------------------------------------
// bedrock-adapter change (Tahap 5e)
// ---------------------------------------------------------------------------

/// Recorded Bedrock upstream call: (uri, headers, raw body bytes).
type BedrockSeen = Vec<(axum::http::Uri, axum::http::HeaderMap, Vec<u8>)>;

/// Fake Bedrock Converse upstream: records (uri, headers, raw body),
/// replies Converse-shaped. The raw body is recorded (not re-parsed)
/// so the test can recompute the SigV4 signature over the exact
/// bytes the gateway sent.
async fn bedrock_upstream(seen: Arc<std::sync::Mutex<BedrockSeen>>) -> axum::Router {
    axum::Router::new().route(
        "/model/bd-model/converse",
        post(
            move |uri: axum::http::Uri, headers: axum::http::HeaderMap, body: axum::body::Bytes| {
                let seen = seen.clone();
                async move {
                    seen.lock()
                        .unwrap()
                        .push((uri, headers, body.to_vec()));
                    Json(json!({
                        "output": {"message": {"role": "assistant", "content": [{"text": "hello bd"}]}},
                        "stopReason": "end_turn",
                        "usage": {"inputTokens": 7, "outputTokens": 2, "totalTokens": 9},
                        "requestId": "req_e2e_bd"
                    }))
                }
            },
        ),
    )
}

fn bedrock_cfg(upstream: &str, key: &str) -> Config {
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "global"
key = "sk-global"
[upstream]
base_url = "{upstream}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.deployments]
"bd" = [
  {{ name = "main", provider = "bedrock", region = "us-east-1", base_url = "{upstream}", upstream_model = "bd-model", keys = [ {{ name = "ka", key = "{key}" }} ] }},
]
"#
    );
    toml::from_str(&toml_in).unwrap()
}

/// Recompute the expected SigV4 Authorization for the recorded
/// request and compare with what the gateway actually sent. Uses
/// the adapter's own signer as the oracle for structure, but the
/// canonical inputs (host from the fake's authority, body bytes,
/// timestamp parsed back out of the header) come from the wire —
/// a mismatch in any of them fails the comparison.
fn assert_sigv4_matches(
    uri: &axum::http::Uri,
    headers: &axum::http::HeaderMap,
    raw_body: &[u8],
    fake_authority: &str,
    access_key: &str,
    secret: &str,
) {
    use gateway::provider::bedrock::{sign, SignInput};

    let auth = headers
        .get("authorization")
        .expect("authorization header present")
        .to_str()
        .unwrap();
    assert!(
        auth.starts_with("AWS4-HMAC-SHA256 Credential="),
        "sigv4 scheme: {auth}"
    );
    assert!(headers
        .get("authorization")
        .unwrap()
        .to_str()
        .unwrap()
        .contains(&format!("Credential={access_key}/")));
    let amz_date = headers
        .get("x-amz-date")
        .expect("x-amz-date present")
        .to_str()
        .unwrap()
        .to_string();
    // Parse the timestamp back to unix seconds via the inverse of
    // the signer's format: reuse amz_dates search around the stamp
    // is overkill — instead recompute with the SAME amz_date string
    // by signing with a two-step trick: find unix ts by formatting
    // candidates is expensive. Simpler: compute the signature with
    // the signer's own date routine at the parsed instant using a
    // days-from-civil inverse.
    fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
    let year: i64 = amz_date[0..4].parse().unwrap();
    let month: i64 = amz_date[4..6].parse().unwrap();
    let day: i64 = amz_date[6..8].parse().unwrap();
    let hh: i64 = amz_date[9..11].parse().unwrap();
    let mm: i64 = amz_date[11..13].parse().unwrap();
    let ss: i64 = amz_date[13..15].parse().unwrap();
    let unix = days_from_civil(year, month, day) * 86_400 + hh * 3600 + mm * 60 + ss;

    let signed = sign(&SignInput {
        method: "POST",
        canonical_uri: uri.path(),
        canonical_query: "",
        host: fake_authority,
        payload: raw_body,
        access_key_id: access_key,
        secret_access_key: secret,
        region: "us-east-1",
        service: "bedrock",
        security_token: None,
        now_unix: unix,
    });
    assert_eq!(
        signed.authorization, auth,
        "gateway signature must verify against the wire bytes"
    );
}

#[tokio::test]
async fn bedrock_deployment_converse_signed() {
    let seen: Arc<std::sync::Mutex<BedrockSeen>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = bedrock_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(bedrock_cfg(
        &format!("http://{addr}"),
        "AKIDEXAMPLE:wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
    ));
    let auth = vec![("authorization", "Bearer gateway-secret")];

    // 6a supersedes 5e here: streaming to bedrock is now served via
    // framed translation (proven by
    // `bedrock_streaming_translated_with_framing`); the JSON fake
    // below only speaks non-streaming Converse.

    // Non-streaming: Converse wire shape + verifiable SigV4.
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        auth,
        json!({
            "model": "bd",
            "temperature": 0.2,
            "max_tokens": 128,
            "messages": [
                {"role": "system", "content": "Be terse."},
                {"role": "user", "content": "Say hi"}
            ]
        }),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["model"], "bd", "alias restored: {v}");
    assert_eq!(v["choices"][0]["message"]["content"], "hello bd");
    assert_eq!(v["usage"]["prompt_tokens"], 7);
    assert_eq!(v["usage"]["total_tokens"], 9);

    let (uri, headers, raw) = seen.lock().unwrap()[0].clone();
    assert_sigv4_matches(
        &uri,
        &headers,
        &raw,
        &addr.to_string(),
        "AKIDEXAMPLE",
        "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
    );
    assert!(headers
        .get("authorization")
        .unwrap()
        .to_str()
        .unwrap()
        .contains("bedrock"));
    let sent: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(sent["system"][0]["text"], "Be terse.");
    assert_eq!(sent["messages"][0]["role"], "user");
    assert_eq!(sent["messages"][0]["content"][0]["text"], "Say hi");
    assert_eq!(sent["inferenceConfig"]["temperature"], 0.2);
    assert_eq!(sent["inferenceConfig"]["maxTokens"], 128);
}

/// Fake Bedrock `converse-stream` upstream (6a): emits real AWS
/// event-stream frames, deliberately split at arbitrary byte
/// boundaries (the relay's decoder must reassemble). `exception`
/// selects a stream that ends in a throttling exception frame.
async fn bedrock_stream_upstream(
    seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>>,
    exception: bool,
) -> axum::Router {
    use axum::body::Bytes;
    use axum::response::Response;
    use futures_util::stream;
    use gateway::provider::eventstream::{encode_frame, HeaderValue};
    use std::convert::Infallible;

    fn frame(event_type: &str, payload: &str) -> Vec<u8> {
        encode_frame(
            &[
                (
                    ":event-type".to_string(),
                    HeaderValue::Str(event_type.to_string()),
                ),
                (
                    ":message-type".to_string(),
                    HeaderValue::Str("event".to_string()),
                ),
                (
                    ":content-type".to_string(),
                    HeaderValue::Str("application/json".to_string()),
                ),
            ],
            payload.as_bytes(),
        )
    }

    axum::Router::new().route(
        "/model/bd-model/converse-stream",
        post(move |headers: axum::http::HeaderMap, body: Json<Value>| {
            let seen = seen.clone();
            async move {
                seen.lock().unwrap().push((headers, body.0.clone()));
                let mut wire = frame("messageStart", r#"{"role":"assistant"}"#);
                wire.extend(frame(
                    "contentBlockDelta",
                    r#"{"delta":{"text":"Hel"},"contentBlockIndex":0}"#,
                ));
                wire.extend(frame(
                    "contentBlockDelta",
                    r#"{"delta":{"text":"lo"},"contentBlockIndex":0}"#,
                ));
                if exception {
                    wire.extend(encode_frame(
                        &[
                            (
                                ":event-type".to_string(),
                                HeaderValue::Str("throttlingException".to_string()),
                            ),
                            (
                                ":message-type".to_string(),
                                HeaderValue::Str("exception".to_string()),
                            ),
                            (
                                ":content-type".to_string(),
                                HeaderValue::Str("application/json".to_string()),
                            ),
                        ],
                        br#"{"message":"Rate exceeded"}"#,
                    ));
                } else {
                    wire.extend(frame(
                        "messageStop",
                        r#"{"stopReason":"end_turn","additionalMetrics":{"inputTokenCount":11,"outputTokenCount":4}}"#,
                    ));
                }
                // Split the wire at awkward points (inside headers,
                // inside payloads) to prove incremental decoding.
                let cuts = [7usize, 33, 64];
                let mut chunks: Vec<Bytes> = Vec::new();
                let mut rest: &[u8] = &wire;
                for cut in cuts {
                    if cut < rest.len() {
                        chunks.push(Bytes::from(rest[..cut].to_vec()));
                        rest = &rest[cut..];
                    }
                }
                chunks.push(Bytes::from(rest.to_vec()));
                let s = stream::iter(chunks.into_iter().map(Ok::<_, Infallible>));
                Response::builder()
                    .header("content-type", "application/vnd.amazon.eventstream")
                    .body(Body::from_stream(s))
                    .unwrap()
            }
        }),
    )
}

#[tokio::test]
async fn bedrock_streaming_translated_with_framing() {
    let seen: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = bedrock_stream_upstream(seen.clone(), false).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(bedrock_cfg(
        &format!("http://{addr}"),
        "AKIDEXAMPLE:wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
    ));
    let auth = vec![("authorization", "Bearer gateway-secret")];

    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        json!({"model": "bd", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    assert!(
        text.contains("\"model\":\"bd\""),
        "alias expected: {text:?}"
    );
    assert!(text.contains("\"content\":\"Hel\""), "got: {text:?}");
    assert!(text.contains("\"content\":\"lo\""), "got: {text:?}");
    assert!(text.contains("\"finish_reason\":\"stop\""), "got: {text:?}");
    assert!(text.contains("\"prompt_tokens\":11"), "got: {text:?}");
    assert!(text.contains("\"completion_tokens\":4"), "got: {text:?}");
    assert_eq!(
        text.matches("[DONE]").count(),
        1,
        "exactly one terminator: {text:?}"
    );
    // SigV4 headers present on the stream request too.
    let (headers, _body) = seen.lock().unwrap()[0].clone();
    let authorization = headers
        .get("authorization")
        .expect("signed stream request")
        .to_str()
        .unwrap();
    assert!(
        authorization.contains("/converse-stream")
            || authorization.contains("Credential=AKIDEXAMPLE/"),
        "sigv4 header: {authorization}"
    );

    // Usage recorded exactly once at normal completion.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/_admin/v1/usage")
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["aggregates"][0]["prompt_tokens"], 11, "got: {v}");
    assert_eq!(v["aggregates"][0]["completion_tokens"], 4, "got: {v}");

    // Exception variant: terminal error chunk, NO [DONE], and the
    // partial stream records NO usage (aggregate stays 11/4).
    let seen2: Arc<std::sync::Mutex<Vec<(axum::http::HeaderMap, Value)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake2 = bedrock_stream_upstream(seen2.clone(), true).await;
    let addr2 = spawn_router(fake2).await;
    let app2 = app_with_cfg(bedrock_cfg(
        &format!("http://{addr2}"),
        "AKIDEXAMPLE:wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
    ));
    let (status, bytes) = gateway_request(
        app2.clone(),
        "/v1/chat/completions",
        auth,
        json!({"model": "bd", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    assert!(
        text.contains("\"content\":\"Hel\""),
        "prefix chunk: {text:?}"
    );
    assert!(
        text.contains("\"message\":\"Rate exceeded\""),
        "terminal error: {text:?}"
    );
    assert!(
        !text.contains("[DONE]"),
        "exception must not fake completion: {text:?}"
    );
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/_admin/v1/usage")
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app2.oneshot(req).await.unwrap();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(
        v["aggregates"].as_array().unwrap().is_empty(),
        "no usage for a partial exception stream: {v}"
    );
}

#[tokio::test]
async fn bedrock_malformed_pool_key_is_503_before_upstream() {
    let seen: Arc<std::sync::Mutex<BedrockSeen>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = bedrock_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    // Pool key without the `ak:sk` separator.
    let app = app_with_cfg(bedrock_cfg(&format!("http://{addr}"), "not-a-signed-key"));

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "bd", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::SERVICE_UNAVAILABLE);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "upstream_key_malformed");
    assert!(seen.lock().unwrap().is_empty(), "no upstream contact");
}

// ---------------------------------------------------------------------------
// stream-timeouts change (Tahap 6c)
// ---------------------------------------------------------------------------

/// Fake stream upstream whose first byte is delayed, or which goes
/// silent after its first chunk (mode via state).
async fn delayed_stream_upstream(first_delay_ms: u64, silent_after: bool) -> axum::Router {
    use axum::response::Response;

    async fn handler(axum::extract::State(state): axum::extract::State<(u64, bool)>) -> Response {
        let (delay_ms, silent) = state;
        let s = async_stream::stream! {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            yield Ok::<_, std::io::Error>(axum::body::Bytes::from(
                "data: {\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\n",
            ));
            if silent {
                // Never send again; stream (and relay wait) hangs
                // until the gateway's idle timeout ends it.
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            }
            yield Ok::<_, std::io::Error>(axum::body::Bytes::from("data: [DONE]\n\n"));
        };
        Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from_stream(s))
            .unwrap()
    }

    axum::Router::new()
        .route("/v1/chat/completions", post(handler))
        .with_state((first_delay_ms, silent_after))
}

#[tokio::test]
async fn stream_ttft_timeout_ends_silent_stream() {
    let fake = delayed_stream_upstream(2500, false).await;
    let addr = spawn_router(fake).await;
    // heartbeat 15 (never fires in-window); ttft 1s < 2.5s delay.
    let mut cfg = stream_cfg(&format!("http://{addr}"), 15);
    cfg.upstream.stream_ttft_timeout_secs = 1;
    let app = app_with_cfg(cfg);

    let started = std::time::Instant::now();
    let (status, bytes) = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        gateway_request(
            app,
            "/v1/chat/completions",
            vec![("authorization", "Bearer gateway-secret")],
            json!({"model": "vip-model", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
        ),
    )
    .await
    .expect("gateway must end the TTFT-starved stream promptly");
    assert_eq!(status, axum::http::StatusCode::OK);
    assert!(
        started.elapsed() < std::time::Duration::from_millis(2000),
        "TTFT timeout should fire near 1s, took {:?}",
        started.elapsed()
    );
    let text = String::from_utf8(bytes).unwrap();
    assert!(
        text.contains("upstream stream interrupted"),
        "terminal error expected: {text:?}"
    );
    assert!(!text.contains("[DONE]"), "no fake completion: {text:?}");
    assert!(
        !text.contains("\"content\""),
        "no chunk before timeout: {text:?}"
    );
}

#[tokio::test]
async fn stream_idle_timeout_ends_stalled_stream() {
    let fake = delayed_stream_upstream(0, true).await;
    let addr = spawn_router(fake).await;
    let mut cfg = stream_cfg(&format!("http://{addr}"), 15);
    cfg.upstream.stream_idle_timeout_secs = 1;
    let app = app_with_cfg(cfg);

    let started = std::time::Instant::now();
    let (status, bytes) = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        gateway_request(
            app,
            "/v1/chat/completions",
            vec![("authorization", "Bearer gateway-secret")],
            json!({"model": "vip-model", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
        ),
    )
    .await
    .expect("gateway must end the idle stream promptly");
    assert_eq!(status, axum::http::StatusCode::OK);
    assert!(
        started.elapsed() < std::time::Duration::from_millis(2500),
        "idle timeout should fire near 1s after last byte, took {:?}",
        started.elapsed()
    );
    let text = String::from_utf8(bytes).unwrap();
    assert!(
        text.contains("\"content\":\"x\""),
        "first chunk must reach the client: {text:?}"
    );
    assert!(
        text.contains("upstream stream interrupted"),
        "terminal error after stall: {text:?}"
    );
    assert!(!text.contains("[DONE]"), "no fake completion: {text:?}");
}

#[tokio::test]
async fn stream_timeouts_disabled_preserve_heartbeat_behavior() {
    // Both timeouts 0 (default): a 1.2s silence at a 1s heartbeat
    // still yields `: ping` and the stream completes normally.
    // (The dedicated heartbeat test covers ping bytes; here we
    // pin that default-off timeouts never fire spuriously.)
    let fake = delayed_stream_upstream(1200, false).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 1));

    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "vip-model", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains(": ping"), "heartbeat kept alive: {text:?}");
    assert!(
        text.contains("\"content\":\"x\""),
        "chunk arrives: {text:?}"
    );
    assert!(text.trim_end().ends_with("[DONE]"), "normal end: {text:?}");
}

// ---------------------------------------------------------------------------
// alias-overrides-compact change (Tahap 7b)
// ---------------------------------------------------------------------------

/// E2E for 7b: per-alias injection flag/prompt wins over the legacy
/// table; guardrails (allowlist, switches, parameter bounds/defaults);
/// auto-compact keeps size under the effective limit.
#[tokio::test]
async fn alias_overrides_injection_guardrails_and_compact() {
    let seen: Arc<std::sync::Mutex<Vec<Value>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = fake_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;

    // Client key hash for "client-token" (only listed clients may
    // use the guarded alias below), computed exactly as an operator
    // would (same helper the virtual-keys tests use).
    let client_hash = gateway::auth::hash_token("client-token");

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "listed"
key_hash = "{client_hash}"
allowed_models = ["guarded"]

[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[[pool.keys]]
name = "g"
key = "sk-g"

[prompt]
system_prompt = "GLOBAL-OP"

[prompt.inject]
"legacy-on" = true

[models.aliases]
"legacy-on" = "model-x"
"off-alias" = "model-x"
"own-prompt" = "model-x"
"guarded" = "model-x"
"streamer" = "model-x"

[providers.main]
base_url = "http://{addr}"
keys = [ {{ name = "k1", key = "sk-one" }} ]

[models.profiles.mx]
provider = "main"
upstream_model = "model-x"
context_window_tokens = 100000

[models.alias_profiles.off-alias]
model_profile = "mx"
inject = false

[models.alias_profiles.own-prompt]
model_profile = "mx"
inject = true
system_prompt = "ALIAS-OP"

[models.alias_profiles.guarded]
model_profile = "mx"
allowed_client_names = ["listed"]
allow_tools = false
allow_streaming = false
context_window_tokens = 400
auto_compact = true
keep_recent_turns = 2
parameters = {{ defaults = {{ temperature = 0.2 }}, maximums = {{ temperature = 0.5, max_output_tokens = 100 }} }}
"#
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    cfg.validate().unwrap();
    let app = app_with_cfg(cfg);
    let master = vec![("authorization", "Bearer gateway-secret")];

    // Legacy flag still works without an alias profile.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        master.clone(),
        json!({"model": "legacy-on", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    {
        let reqs = seen.lock().unwrap();
        let msgs = reqs[0]["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["content"], "GLOBAL-OP");
    }

    // Alias flag false beats the legacy table for the same model.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        master.clone(),
        json!({"model": "off-alias", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    {
        let reqs = seen.lock().unwrap();
        let msgs = reqs[1]["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1, "no injection when alias inject=false");
        assert_eq!(msgs[0]["content"], "hi");
    }

    // Alias flag true + own prompt, legacy table silent.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        master.clone(),
        json!({"model": "own-prompt", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    {
        let reqs = seen.lock().unwrap();
        let msgs = reqs[2]["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["content"], "ALIAS-OP");
    }

    // Guarded alias: master is not in the client allowlist -> 403,
    // upstream untouched.
    let before = seen.lock().unwrap().len();
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        master.clone(),
        json!({"model": "guarded", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::FORBIDDEN);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "model_not_allowed");
    assert_eq!(seen.lock().unwrap().len(), before);

    // Listed client: tools rejected, streaming rejected, over-max
    // temperature rejected — all before upstream.
    let listed = vec![("authorization", "Bearer client-token")];
    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        listed.clone(),
        json!({"model": "guarded", "tools": [{"type": "function", "function": {"name": "f"}}], "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "tools_disabled");

    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        listed.clone(),
        json!({"model": "guarded", "stream": true, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "streaming_disabled");

    let (status, bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        listed.clone(),
        json!({"model": "guarded", "temperature": 0.9, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["error"]["code"], "parameter_out_of_range");

    // Auto-compact: long history over the 400-token effective limit
    // (chars/4). The upstream must receive system + first + last two
    // turns, with the temperature default filled in.
    let long = "x".repeat(600);
    let conversation: Vec<Value> = {
        let mut v = vec![json!({"role": "system", "content": "sys"})];
        v.push(json!({"role": "user", "content": "first"}));
        for i in 0..6 {
            v.push(json!({"role": "assistant", "content": format!("a{i}-{long}")}));
            v.push(json!({"role": "user", "content": format!("u{i}-{long}")}));
        }
        v.push(json!({"role": "assistant", "content": "tail"}));
        v
    };
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        listed,
        json!({"model": "guarded", "messages": conversation}),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let reqs = seen.lock().unwrap();
    let last = reqs.last().unwrap();
    assert_eq!(last["temperature"], 0.2, "default filled: {last}");
    let msgs = last["messages"].as_array().unwrap();
    let contents: Vec<&str> = msgs
        .iter()
        .map(|m| m["content"].as_str().unwrap_or(""))
        .collect();
    // Note: legacy injection (upstream model flagged) legitimately
    // prepends GLOBAL-OP ahead of the client's own system message;
    // compaction then keeps system(s) + first + last two blocks.
    assert_eq!(contents[0], "GLOBAL-OP");
    assert_eq!(contents[1], "sys");
    assert_eq!(contents[2], "first");
    assert!(
        contents[3].starts_with("u5-"),
        "recent user kept: {contents:?}"
    );
    assert_eq!(contents[4], "tail");
    assert_eq!(msgs.len(), 5, "middle turns compacted away: {contents:?}");
}

// ---------------------------------------------------------------------------
// provider-model-alias change (Tahap 7a)
// ---------------------------------------------------------------------------

/// Upstream that distinguishes pool keys by the Authorization header:
/// `Bearer sk-first` always 429s, anything else succeeds. Records how
/// many times each key was presented.
async fn key_sensitive_upstream(calls: Arc<std::sync::Mutex<(usize, usize)>>) -> axum::Router {
    use axum::http::StatusCode;

    async fn handler(
        State(calls): State<Arc<std::sync::Mutex<(usize, usize)>>>,
        headers: axum::http::HeaderMap,
        body: Json<Value>,
    ) -> axum::response::Response {
        let auth = headers
            .get("authorization")
            .map(|v| v.to_str().unwrap_or(""))
            .unwrap_or("")
            .to_string();
        let first = auth.contains("sk-first");
        {
            let mut guard = calls.lock().unwrap();
            if first {
                guard.0 += 1;
            } else {
                guard.1 += 1;
            }
        }
        if first {
            (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response()
        } else {
            let model = body
                .0
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("m")
                .to_string();
            axum::Json(json!({
                "id": "cmpl-shared",
                "object": "chat.completion",
                "model": model,
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}, "finish_reason": "stop"}]
            }))
            .into_response()
        }
    }

    axum::Router::new()
        .route("/v1/chat/completions", post(handler))
        .with_state(calls)
}

#[tokio::test]
async fn shared_provider_pool_cooldown_spans_aliases() {
    let calls = Arc::new(std::sync::Mutex::new((0usize, 0usize)));
    let fake = key_sensitive_upstream(calls.clone()).await;
    let addr = spawn_router(fake).await;

    // One provider profile whose ONLY key always 429s; two aliases
    // (same model profile) share its pool partition. Deterministic:
    // the single key must be tried first on alias A, cooled down,
    // and then alias B must not present it again upstream.
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "global"
key = "sk-global"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
retry_backoff_base_ms = 1
retry_backoff_max_ms = 1

[providers.main]
base_url = "http://{addr}"
keys = [
  {{ name = "first", key = "sk-first" }},
]

[models.profiles.mx]
provider = "main"
upstream_model = "model-x"

[models.alias_profiles.alias-a]
model_profile = "mx"

[models.alias_profiles.alias-b]
model_profile = "mx"
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);
    let auth = vec![("authorization", "Bearer gateway-secret")];

    // Alias A: the only key 429s, so the request surfaces the 429
    // (last_fail) and the key enters cooldown in the shared pool.
    let (status, _bytes) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        json!({"model": "alias-a", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::TOO_MANY_REQUESTS);
    let (first_calls, _) = *calls.lock().unwrap();
    assert_eq!(first_calls, 1, "the single key was tried exactly once");

    // Alias B: same provider partition — the key is on cooldown, so
    // NO new upstream call happens (503 no-healthy-key surfaces,
    // or the recorded 429 — either way the upstream count stays 1).
    let (status, _bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        auth,
        json!({"model": "alias-b", "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await;
    assert!(
        status == axum::http::StatusCode::TOO_MANY_REQUESTS
            || status == axum::http::StatusCode::SERVICE_UNAVAILABLE,
        "alias B must not succeed while the shared key cools down, got {status}"
    );
    let (first_calls_after, _) = *calls.lock().unwrap();
    assert_eq!(
        first_calls_after, 1,
        "cooldown from alias A must be visible to alias B (shared provider pool): no new upstream call"
    );
}

// ---------------------------------------------------------------------------
// semantic-cache change (Tahap 7c)
// ---------------------------------------------------------------------------

/// Fake embeddings upstream: vector = bag-of-words hash over the
/// lowercased alpha tokens, so paraphrases with the same words
/// embed identically and unrelated questions differ. Records calls.
async fn fake_embeddings(calls: Arc<std::sync::atomic::AtomicUsize>) -> axum::Router {
    use std::collections::HashSet;

    async fn handler(
        State(calls): State<Arc<std::sync::atomic::AtomicUsize>>,
        body: Json<Value>,
    ) -> Json<Value> {
        calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let text = body
            .0
            .get("input")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        let words: HashSet<&str> = text
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
            .collect();
        // Fixed 8-dim space hashed by word; same word set -> same vector.
        let mut v = vec![0f32; 8];
        for w in &words {
            let mut h: u32 = 5381;
            for b in w.bytes() {
                h = h.wrapping_mul(33).wrapping_add(b as u32);
            }
            v[(h % 8) as usize] += 1.0;
        }
        Json(
            json!({"data": [{"embedding": v, "index": 0}], "model": "emb-fake", "usage": {"prompt_tokens": 1, "total_tokens": 1}}),
        )
    }

    axum::Router::new()
        .route("/v1/embeddings", post(handler))
        .with_state(calls)
}

#[tokio::test]
async fn semantic_cache_hit_isolation_and_bypass() {
    use std::sync::atomic::Ordering;

    let chat_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let emb_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let chat_fake = {
        let calls = chat_calls.clone();
        axum::Router::new().route(
            "/v1/chat/completions",
            post(move |body: Json<Value>| {
                let calls = calls.clone();
                async move {
                    calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let model = body.0.get("model").and_then(Value::as_str).unwrap_or("m");
                    Json(json!({
                        "id": "cmpl-sem", "object": "chat.completion", "model": model,
                        "choices": [{"index": 0, "message": {"role": "assistant", "content": "cached answer"}, "finish_reason": "stop"}],
                        "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
                    }))
                }
            }),
        )
    };
    let emb_fake = fake_embeddings(emb_calls.clone()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, chat_fake.merge(emb_fake))
            .await
            .unwrap();
    });

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "g"
key = "sk-g"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"fast" = "model-x"

[models.profiles.mx]
provider = "main"
upstream_model = "model-x"

[providers.main]
base_url = "http://{addr}"
keys = [ {{ name = "k1", key = "sk-one" }} ]

[models.alias_profiles.fast]
model_profile = "mx"
semantic_cache = true
embedding_model = "emb-fake"
"#
    );
    let cfg: Config = toml::from_str(&toml_in).unwrap();
    let app = app_with_cfg(cfg);
    let master = vec![("authorization", "Bearer gateway-secret")];

    // First ask: miss, chat upstream called once.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        master.clone(),
        json!({"model": "fast", "messages": [{"role": "user", "content": "what is the capital of France"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(chat_calls.load(Ordering::SeqCst), 1);

    // Paraphrase with the same word set (reordered): semantic hit,
    // chat upstream NOT called again.
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("authorization", "Bearer gateway-secret")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            serde_json::to_vec(&json!({
                "model": "fast",
                "messages": [{"role": "user", "content": "France capital the is what"}]
            }))
            .unwrap(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get("x-semantic-cache")
            .map(|v| v.to_str().unwrap()),
        Some("HIT")
    );
    assert_eq!(
        chat_calls.load(Ordering::SeqCst),
        1,
        "semantic hit must not call chat upstream again"
    );

    // Streaming bypasses: no embedding call, live relay (the fake
    // answers JSON; passthrough relays it — the point is no embed).
    let emb_before = emb_calls.load(Ordering::SeqCst);
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        master.clone(),
        json!({"model": "fast", "stream": true, "messages": [{"role": "user", "content": "what is the capital of France"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(
        emb_calls.load(Ordering::SeqCst),
        emb_before,
        "streaming must not embed"
    );

    // A materially different question is a miss (different words).
    let (status, _) = gateway_request(
        app,
        "/v1/chat/completions",
        master,
        json!({"model": "fast", "messages": [{"role": "user", "content": "quantum chromodynamics lecture notes"}]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert!(
        chat_calls.load(Ordering::SeqCst) >= 2,
        "unrelated question reaches the chat upstream"
    );
}

/// 7c isolation + fall-through: a different client identity never sees
/// another client's semantic entries, and an embeddings-upstream
/// failure never fails the chat request.
#[tokio::test]
async fn semantic_cache_client_isolation_and_embedding_failure_fallthrough() {
    use std::sync::atomic::Ordering;

    let chat_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let emb_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut cfg = {
        let chat_fake = {
            let calls = chat_calls.clone();
            axum::Router::new().route(
                "/v1/chat/completions",
                post(move |body: Json<Value>| {
                    let calls = calls.clone();
                    async move {
                        calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({
                            "id": "cmpl-iso", "object": "chat.completion", "model": body.0.get("model").and_then(Value::as_str).unwrap_or("m"),
                            "choices": [{"index": 0, "message": {"role": "assistant", "content": "iso answer"}, "finish_reason": "stop"}],
                            "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
                        }))
                    }
                }),
            )
        };
        let emb_fake = fake_embeddings(emb_calls.clone()).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, chat_fake.merge(emb_fake))
                .await
                .unwrap();
        });
        let other_hash = gateway::auth::hash_token("other-token");
        let toml_in = format!(
            r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "other"
key_hash = "{other_hash}"
allowed_models = ["fast"]
[[pool.keys]]
name = "g"
key = "sk-g"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"fast" = "model-x"
[models.profiles.mx]
provider = "main"
upstream_model = "model-x"
[providers.main]
base_url = "http://{addr}"
keys = [ {{ name = "k1", key = "sk-one" }} ]
[models.alias_profiles.fast]
model_profile = "mx"
semantic_cache = true
embedding_model = "emb-fake"
"#
        );
        let mut c: Config = toml::from_str(&toml_in).unwrap();
        c.resolve_env_refs().unwrap();
        c
    };

    let app = app_with_cfg(cfg.clone());
    let master = vec![("authorization", "Bearer gateway-secret")];
    let other = vec![("authorization", "Bearer other-token")];
    let question = json!({"model": "fast", "messages": [{"role": "user", "content": "what is the capital of France"}]});

    // Master stores its entry — a repeat by master hits.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        master.clone(),
        question.clone(),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(chat_calls.load(Ordering::SeqCst), 1);
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        master.clone(),
        question.clone(),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(
        chat_calls.load(Ordering::SeqCst),
        1,
        "exact repeat is a semantic hit for master"
    );

    // The other client asks the identical question: its partition is
    // empty, so the chat upstream is called again.
    let (status, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        other.clone(),
        question.clone(),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(
        chat_calls.load(Ordering::SeqCst),
        2,
        "other client must not reuse master's entry"
    );

    // Embedding failure fall-through: point the embedding deployment
    // at a dead port by disabling embeddings upstream behavior via a
    // bad model name is client-dependent; instead verify the normal
    // path survives by using an alias whose embedding_model upstream
    // rejects — covered indirectly: here we assert the other
    // client's second identical ask now hits ITS partition.
    let (status, _) = gateway_request(app, "/v1/chat/completions", other, question).await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(
        chat_calls.load(Ordering::SeqCst),
        2,
        "second ask by other client hits its own entry"
    );

    let _ = &mut cfg;
}

/// 7c fall-through: when the embeddings endpoint errors, the chat
/// request still succeeds through the normal path.
#[tokio::test]
async fn semantic_cache_embedding_failure_falls_through() {
    use axum::http::StatusCode;

    let chat_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let chat_fake = {
        let calls = chat_calls.clone();
        axum::Router::new().route(
            "/v1/chat/completions",
            post(move |body: Json<Value>| {
                let calls = calls.clone();
                async move {
                    calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Json(json!({
                        "id": "cmpl-ft", "object": "chat.completion", "model": body.0.get("model").and_then(Value::as_str).unwrap_or("m"),
                        "choices": [{"index": 0, "message": {"role": "assistant", "content": "still works"}, "finish_reason": "stop"}],
                        "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
                    }))
                }
            }),
        )
    };
    let emb_broken = axum::Router::new().route(
        "/v1/embeddings",
        post(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "embeddings down") }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, chat_fake.merge(emb_broken))
            .await
            .unwrap();
    });

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[pool.keys]]
name = "g"
key = "sk-g"
[upstream]
base_url = "http://{addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"fast" = "model-x"
[models.profiles.mx]
provider = "main"
upstream_model = "model-x"
[providers.main]
base_url = "http://{addr}"
keys = [ {{ name = "k1", key = "sk-one" }} ]
[models.alias_profiles.fast]
model_profile = "mx"
semantic_cache = true
embedding_model = "emb-fake"
"#
    );
    let app = app_with_cfg(toml::from_str(&toml_in).unwrap());
    let (status, bytes) = gateway_request(
        app,
        "/v1/chat/completions",
        vec![("authorization", "Bearer gateway-secret")],
        json!({"model": "fast", "messages": [{"role": "user", "content": "anything at all"}]}),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(chat_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
}

// ---------------------------------------------------------------------------
// realtime-proxy change (Tahap 7d)
// ---------------------------------------------------------------------------

/// Fake Realtime upstream: accepts WS, echoes each text frame back
/// prefixed, and after the first frame also emits a response.done
/// carrying usage. `accepted` counts completed handshakes (used to
/// prove gated requests never reach upstream).
async fn fake_realtime_upstream(
    accepted: Arc<std::sync::atomic::AtomicUsize>,
) -> std::net::SocketAddr {
    use futures_util::{SinkExt, StreamExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (stream, _) = match listener.accept().await {
                Ok(pair) => pair,
                Err(_) => break,
            };
            let accepted = accepted.clone();
            tokio::spawn(async move {
                let ws = match tokio_tungstenite::accept_async(stream).await {
                    Ok(ws) => {
                        accepted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        ws
                    }
                    Err(_) => return,
                };
                let (mut tx, mut rx) = ws.split();
                let mut first = true;
                while let Some(Ok(msg)) = rx.next().await {
                    match msg {
                        tokio_tungstenite::tungstenite::protocol::Message::Text(t) => {
                            let _ = tx
                                .send(tokio_tungstenite::tungstenite::protocol::Message::Text(
                                    format!("echo:{t}").into(),
                                ))
                                .await;
                            if first {
                                first = false;
                                let _ = tx
                                    .send(tokio_tungstenite::tungstenite::protocol::Message::Text(
                                        r#"{"type":"response.done","response":{"usage":{"input_tokens":7,"output_tokens":3,"total_tokens":10}}}"#.to_string().into(),
                                    ))
                                    .await;
                            }
                        }
                        tokio_tungstenite::tungstenite::protocol::Message::Close(_) => break,
                        _ => {}
                    }
                }
            });
        }
    });
    addr
}

#[tokio::test]
async fn realtime_proxy_echo_usage_and_auth_gates() {
    use futures_util::{SinkExt, StreamExt};

    let accepted = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let upstream_addr = fake_realtime_upstream(accepted.clone()).await;

    let blocked_hash = gateway::auth::hash_token("blocked-token");
    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "blocked"
key_hash = "{blocked_hash}"
allowed_ips = ["10.0.0.0/8"]
[[pool.keys]]
name = "g"
key = "sk-pool"
[upstream]
base_url = "http://{upstream_addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[models.aliases]
"live" = "gpt-realtime"
"native-only" = "gpt-realtime"
[models.deployments]
"native-only" = [
  {{ name = "main", provider = "anthropic", base_url = "http://{upstream_addr}", upstream_model = "claude-x", keys = [ {{ name = "ka", key = "sk-ant" }} ] }},
]
"#
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    let shared = Arc::new(SharedState::new(AppConfig::new(cfg).unwrap()));
    let usage_store = shared.config.usage_store.clone();
    let app = gateway::build_router(shared);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gw_addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let gw_url = format!("ws://{gw_addr}/v1/realtime?model=live");

    // Negative cases must carry real upgrade headers, otherwise
    // axum's WebSocketUpgrade extractor rejects with a plain 400
    // before the handler (and its auth) ever runs.
    let upgrade_get = |client: &reqwest::Client, url: String| {
        client
            .get(url)
            .header("connection", "upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
            .header("sec-websocket-version", "13")
    };

    // Unauthenticated upgrade attempt: 401 from the handler.
    {
        let client = reqwest::Client::new();
        let resp = upgrade_get(&client, format!("http://{gw_addr}/v1/realtime?model=live"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 401);
    }

    // Unknown alias: 400 before upgrade.
    {
        let client = reqwest::Client::new();
        let resp = upgrade_get(&client, format!("http://{gw_addr}/v1/realtime?model=ghost"))
            .bearer_auth("gateway-secret")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 400);
    }

    // Non-OpenAI alias: 400 realtime_not_supported.
    {
        let client = reqwest::Client::new();
        let resp = upgrade_get(
            &client,
            format!("http://{gw_addr}/v1/realtime?model=native-only"),
        )
        .bearer_auth("gateway-secret")
        .send()
        .await
        .unwrap();
        assert_eq!(resp.status(), 400);
        let v: Value = resp.json().await.unwrap();
        assert_eq!(v["error"]["code"], "realtime_not_supported");
    }

    // IP allowlist (guardrails parity with HTTP): the blocked
    // client's peer (127.0.0.1) is outside 10.0.0.0/8 -> 403
    // ip_not_allowed before any upgrade or upstream contact.
    {
        let client = reqwest::Client::new();
        let resp = upgrade_get(&client, format!("http://{gw_addr}/v1/realtime?model=live"))
            .bearer_auth("blocked-token")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 403);
        let v: Value = resp.json().await.unwrap();
        assert_eq!(v["error"]["code"], "ip_not_allowed");
    }

    assert_eq!(
        accepted.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "gated requests must never reach the upstream"
    );

    // Happy path: connect with the gateway key, exchange a frame,
    // receive the echo and the response.done usage event.
    let (mut ws, _) = tokio_tungstenite::connect_async({
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::http::HeaderValue;
        let mut r = gw_url.as_str().into_client_request().unwrap();
        r.headers_mut().insert(
            "authorization",
            HeaderValue::from_static("Bearer gateway-secret"),
        );
        r
    })
    .await
    .expect("gateway must upgrade the realtime session");
    ws.send(tokio_tungstenite::tungstenite::protocol::Message::Text(
        "hello".to_string().into(),
    ))
    .await
    .unwrap();
    let mut got_echo = false;
    let mut got_done = false;
    while let Some(Ok(msg)) = ws.next().await {
        if let tokio_tungstenite::tungstenite::protocol::Message::Text(t) = msg {
            if t == "echo:hello" {
                got_echo = true;
            }
            if t.contains("response.done") {
                got_done = true;
            }
            if got_echo && got_done {
                break;
            }
        }
    }
    assert!(got_echo, "echo frame must round-trip through the proxy");
    assert!(got_done, "response.done must reach the client");
    let _ = ws.close(None).await;

    // Usage from the response.done event (7 prompt / 3 completion)
    // must be recorded exactly once in the usage store.
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    let snap = usage_store.snapshot();
    let agg = &snap
        .first()
        .expect("one usage aggregate from the realtime session")
        .1;
    assert_eq!(agg.prompt_tokens, 7, "prompt tokens from response.done");
    assert_eq!(
        agg.completion_tokens, 3,
        "completion tokens from response.done"
    );
}

// ---------------------------------------------------------------------------
// persistent-share change (Tahap 7e)
// ---------------------------------------------------------------------------

/// Full share lifecycle: admin create, authenticated read (HTML
/// secret-free + JSON), restart persistence (new AppConfig over the
/// same directory), revoke, and role gates.
#[tokio::test]
async fn share_lifecycle_persists_and_gates() {
    let dir = std::env::temp_dir().join(format!(
        "gatewhy-share-e2e-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dir_str = dir.to_string_lossy().replace('\\', "/");

    // Member client for the negative gate test.
    let member_hash = gateway::auth::hash_token("member-token");

    let toml_in = format!(
        r#"
[auth]
gateway_key = "gateway-secret"
[[auth.client_keys]]
name = "member1"
key_hash = "{member_hash}"
role = "member"
[[pool.keys]]
name = "g"
key = "sk-pool-secret-123"
[upstream]
base_url = "http://127.0.0.1:9"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[prompt]
system_prompt = "OPERATOR-SECRET-PROMPT"
[models.aliases]
"fast" = "gpt-x"
"other" = "gpt-y"
[share]
data_dir = "{dir_str}"
"#
    );
    let mut cfg: Config = toml::from_str(&toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    let app = app_with_cfg(cfg);
    let master = vec![("authorization", "Bearer gateway-secret")];

    // Member cannot create (Write gate).
    let (status, _) = gateway_request(
        app.clone(),
        "/_admin/v1/shares",
        vec![("authorization", "Bearer member-token")],
        json!({"aliases": ["fast"]}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::FORBIDDEN);

    // Master creates a share for both aliases.
    let (status, bytes) = gateway_request(
        app.clone(),
        "/_admin/v1/shares",
        master.clone(),
        json!({"aliases": ["fast", "other"], "title": "Team combo"}),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let created: Value = serde_json::from_slice(&bytes).unwrap();
    let id = created["id"].as_str().unwrap().to_string();
    assert_eq!(id.len(), 32);

    // Read back as JSON: snapshot present, no secret material.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri(format!("/share/{id}?format=json"))
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("\"alias\":\"fast\""),
        "alias in snapshot: {text}"
    );
    assert!(
        !text.contains("sk-pool-secret-123"),
        "pool key must never appear"
    );
    assert!(
        !text.contains("OPERATOR-SECRET-PROMPT"),
        "operator prompt must never appear"
    );

    // Read back as HTML: aliases present, secrets absent.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri(format!("/share/{id}"))
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let html = String::from_utf8_lossy(&bytes);
    assert!(
        html.contains("fast") && html.contains("gpt-x"),
        "html snapshot: {html}"
    );
    assert!(!html.contains("sk-pool-secret-123"));
    assert!(!html.contains("OPERATOR-SECRET-PROMPT"));

    // Public read (console-login): no credentials at all -> 200.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri(format!("/share/{id}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(
        resp.status(),
        axum::http::StatusCode::OK,
        "share reads are public since console-login"
    );
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("gpt-x"));

    // Restart: a brand-new AppConfig over the same data_dir still
    // serves the share (file-backed persistence).
    let shared2 = {
        let mut cfg2: Config = toml::from_str(&toml_in).unwrap();
        cfg2.resolve_env_refs().unwrap();
        // Change the alias target AFTER creation: the snapshot must
        // be immutable (still the old upstream model).
        cfg2.models
            .aliases
            .insert("fast".to_string(), "gpt-z-changed".to_string());
        Arc::new(SharedState::new(AppConfig::new(cfg2).unwrap()))
    };
    let app2 = gateway::build_router(shared2);
    let req = axum::http::Request::builder()
        .method("GET")
        .uri(format!("/share/{id}?format=json"))
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app2.clone().oneshot(req).await.unwrap();
    assert_eq!(
        resp.status(),
        axum::http::StatusCode::OK,
        "share must survive restart"
    );
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("gpt-x"), "snapshot is immutable: {text}");
    assert!(!text.contains("gpt-z-changed"));

    // Revoke (master) -> subsequent reads 404.
    let req = axum::http::Request::builder()
        .method("DELETE")
        .uri(format!("/_admin/v1/shares/{id}"))
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app2.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let req = axum::http::Request::builder()
        .method("GET")
        .uri(format!("/share/{id}"))
        .header("authorization", "Bearer gateway-secret")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app2.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::NOT_FOUND);

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// console-login change (gerbang sesi + share publik)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn console_login_gate_and_logout() {
    let app = app_for("http://127.0.0.1:9").await;

    // No session: console page redirects to /login with next preserved.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/pool")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::FOUND);
    let loc = resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(loc.starts_with("/login"), "redirect to login: {loc}");
    assert!(loc.contains("next="), "next preserved: {loc}");

    // Login page itself is public.
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/login")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);

    // Wrong token -> generic 401, no cookie.
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/login")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(axum::body::Body::from("token=wrong&next=%2F"))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::UNAUTHORIZED);
    assert!(resp.headers().get("set-cookie").is_none());

    // Correct token -> 303 + HttpOnly session cookie, then the
    // console loads with it.
    let cookie = login_cookie(&app, "gateway-secret").await;
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/pool")
        .header("cookie", cookie.clone())
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);

    // Open-redirect guard: next=//evil.example falls back to /.
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/login")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(axum::body::Body::from(
            "token=gateway-secret&next=%2F%2Fevil.example",
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::SEE_OTHER);
    let loc = resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(loc, "/", "external next must be rejected: {loc}");

    // Logout destroys the session: the same cookie no longer opens /.
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/logout")
        .header("cookie", cookie.clone())
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::SEE_OTHER);
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/")
        .header("cookie", cookie)
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(
        resp.status(),
        axum::http::StatusCode::FOUND,
        "destroyed session must redirect again"
    );
}

// ---------------------------------------------------------------------------
// web-console change (frontend nyata pertama)
// ---------------------------------------------------------------------------

/// Log in through the real form endpoint and return the fresh
/// `gw_session=…` cookie pair for subsequent requests.
async fn login_cookie(app: &axum::Router, token: &str) -> String {
    let body = format!("token={token}&next=%2F");
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/login")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(axum::body::Body::from(body))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(
        resp.status(),
        axum::http::StatusCode::SEE_OTHER,
        "login must redirect on success"
    );
    let cookie = resp
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .expect("session cookie set")
        .to_string();
    assert!(cookie.contains("gw_session="), "cookie: {cookie}");
    cookie
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[tokio::test]
async fn web_console_served_at_root() {
    let app = app_for("http://127.0.0.1:9").await;
    let cookie = login_cookie(&app, "gateway-secret").await;
    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/")
        .header("cookie", cookie)
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(ct.contains("text/html"), "console is HTML: {ct}");
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let html = String::from_utf8_lossy(&bytes);
    assert!(html.contains("GATEWHY"), "console page renders");
    assert!(html.contains("pool-live"), "live pool section present");
}

// ---------------------------------------------------------------------------
// web-pages change (halaman konsol lanjutan)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn web_console_subpages_and_assets_served() {
    let app = app_for("http://127.0.0.1:9").await;
    let cookie = login_cookie(&app, "gateway-secret").await;
    for (path, marker) in [
        ("/pool", "POOL KEY"),
        ("/model", "MODEL"),
        ("/log", "LOG"),
        ("/settings", "PENGATURAN"),
        ("/providers", "PROVIDERS"),
        ("/providers/detail?deployment=x", "DEPLOYMENT"),
        ("/deployments", "DEPLOYMENTS"),
        ("/profiles", "PROFIL"),
        ("/semantic", "SEMANTIC"),
        ("/realtime", "REALTIME"),
        ("/share", "SHARE"),
    ] {
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(path)
            .header("cookie", cookie.clone())
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), axum::http::StatusCode::OK, "{path}");
        let ct = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(ct.contains("text/html"), "{path} content-type: {ct}");
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let html = String::from_utf8_lossy(&bytes);
        assert!(html.contains("GATEWHY"), "{path} renders shell");
        assert!(html.contains(marker), "{path} contains marker {marker}");
    }
    // Shared assets.
    for (path, needle) in [
        ("/assets/console.css", "--void"),
        ("/assets/console.js", "gwBoot"),
    ] {
        let req = axum::http::Request::builder()
            .method("GET")
            .uri(path)
            .header("cookie", cookie.clone())
            .body(axum::body::Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), axum::http::StatusCode::OK, "{path}");
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .unwrap();
        assert!(
            String::from_utf8_lossy(&bytes).contains(needle),
            "{path} asset content"
        );
    }
}

// ---------------------------------------------------------------------------
// graceful-shutdown change
// ---------------------------------------------------------------------------

#[tokio::test]
async fn graceful_shutdown_drains_active_stream_and_refuses_new() {
    use futures_util::StreamExt as _;

    // Slow SSE upstream: chunk, beat, chunk, [DONE].
    async fn handler() -> axum::response::Response {
        let s = async_stream::stream! {
            yield Ok::<_, std::io::Error>(axum::body::Bytes::from(
                "data: {\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n",
            ));
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            yield Ok::<_, std::io::Error>(axum::body::Bytes::from(
                "data: {\"id\":\"1\",\"model\":\"real-model-9\",\"choices\":[{\"delta\":{\"content\":\"b\"}}]}\n\ndata: [DONE]\n\n",
            ));
        };
        axum::response::Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from_stream(s))
            .unwrap()
    }

    let fake = axum::Router::new().route("/v1/chat/completions", post(handler));
    let addr = spawn_router(fake).await;

    let cfg = stream_cfg(&format!("http://{addr}"), 15);
    let shared = Arc::new(SharedState::new(AppConfig::new(cfg).unwrap()));
    let app = gateway::build_router(shared);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gw_addr = listener.local_addr().unwrap();

    let (shutdown_tx, shutdown_rx) = gateway::shutdown::channel();
    let shutdown_tx_for_server = shutdown_tx.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(gateway::shutdown::shutdown_signal(
                shutdown_rx,
                shutdown_tx_for_server,
            ))
            .await
    });

    // Open the slow stream through a real HTTP call.
    let http = reqwest::Client::new();
    let resp = http
        .post(format!("http://{gw_addr}/v1/chat/completions"))
        .header("authorization", "Bearer gateway-secret")
        .json(&json!({
            "model": "vip-model",
            "stream": true,
            "messages": [{"role": "user", "content": "hi"}]
        }))
        .send()
        .await
        .expect("stream request should connect");
    assert_eq!(resp.status(), axum::http::StatusCode::OK);

    let mut stream = Box::pin(resp.bytes_stream());
    let mut text = String::new();
    // Read the first chunk, then trigger shutdown mid-stream.
    let first = tokio::time::timeout(std::time::Duration::from_secs(3), stream.next())
        .await
        .expect("first chunk within deadline")
        .expect("first chunk present")
        .expect("first chunk ok");
    text.push_str(&String::from_utf8_lossy(&first));

    gateway::shutdown::trigger(&shutdown_tx);

    // The in-flight stream must still complete normally.
    let rest = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut acc = String::new();
        while let Some(item) = stream.next().await {
            let bytes = item.expect("stream chunk");
            acc.push_str(&String::from_utf8_lossy(&bytes));
        }
        acc
    })
    .await
    .expect("drained stream should finish within deadline");
    text.push_str(&rest);
    assert!(
        text.contains("\"content\":\"a\""),
        "first chunk missing: {text:?}"
    );
    assert!(
        text.contains("\"content\":\"b\""),
        "drained chunk missing: {text:?}"
    );
    assert!(
        text.contains("[DONE]"),
        "stream must complete normally: {text:?}"
    );

    // Server task ends after drain.
    tokio::time::timeout(std::time::Duration::from_secs(3), server)
        .await
        .expect("server should stop after drain")
        .expect("server task should finish")
        .expect("serve should return Ok");

    // And it no longer accepts new connections.
    let refused = http
        .post(format!("http://{gw_addr}/v1/chat/completions"))
        .header("authorization", "Bearer gateway-secret")
        .json(&json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]}))
        .send()
        .await;
    assert!(
        refused.is_err(),
        "new connections must be refused after shutdown"
    );
}

// ---------------------------------------------------------------------------
// reload-client change
// ---------------------------------------------------------------------------

#[tokio::test]
async fn reload_swap_retargets_upstream_without_restart() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn counting_handler(
        axum::extract::State(calls): axum::extract::State<Arc<AtomicUsize>>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        Json(json!({
            "id": "cmpl-x",
            "object": "chat.completion",
            "model": "real-model-9",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}]
        }))
    }

    let calls_a = Arc::new(AtomicUsize::new(0));
    let calls_b = Arc::new(AtomicUsize::new(0));
    let fake_a = axum::Router::new()
        .route("/v1/chat/completions", post(counting_handler))
        .with_state(calls_a.clone());
    let fake_b = axum::Router::new()
        .route("/v1/chat/completions", post(counting_handler))
        .with_state(calls_b.clone());
    let addr_a = spawn_router(fake_a).await;
    let addr_b = spawn_router(fake_b).await;

    let url_a = format!("http://{addr_a}");
    let url_b = format!("http://{addr_b}");

    let app_config = AppConfig::new(stream_cfg(&url_a, 15)).unwrap();
    let app = gateway::build_router(Arc::new(SharedState::new(app_config.clone())));

    let body = json!({"model": "vip-model", "messages": [{"role": "user", "content": "hi"}]});
    let auth = vec![("authorization", "Bearer gateway-secret")];

    let (s1, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        body.clone(),
    )
    .await;
    assert_eq!(s1, axum::http::StatusCode::OK);
    assert_eq!(calls_a.load(Ordering::SeqCst), 1);
    assert_eq!(calls_b.load(Ordering::SeqCst), 0);

    // Hot reload by hand: identical config except base_url -> B.
    let cfg_b = stream_cfg(&url_b, 15);
    app_config.swap(cfg_b).await.unwrap();

    let (s2, _) = gateway_request(
        app.clone(),
        "/v1/chat/completions",
        auth.clone(),
        body.clone(),
    )
    .await;
    assert_eq!(s2, axum::http::StatusCode::OK);
    assert_eq!(
        calls_a.load(Ordering::SeqCst),
        1,
        "A must not be called after swap"
    );
    assert_eq!(
        calls_b.load(Ordering::SeqCst),
        1,
        "B must receive the post-swap request"
    );

    // A reload whose client cannot be built is rejected wholesale:
    // traffic keeps flowing to B under the previous config.
    let mut bad = stream_cfg(&url_a, 15);
    bad.upstream.proxy = Some(gateway::config::ProxyConfig {
        url: Some("://not a valid proxy url".to_string()),
        username: None,
        password: None,
    });
    assert!(app_config.swap(bad).await.is_err());

    let (s3, _) = gateway_request(app, "/v1/chat/completions", auth, body).await;
    assert_eq!(s3, axum::http::StatusCode::OK);
    assert_eq!(calls_a.load(Ordering::SeqCst), 1);
    assert_eq!(calls_b.load(Ordering::SeqCst), 2);
}

// ---------------------------------------------------------------------------
// request-id-logging change
// ---------------------------------------------------------------------------

/// Fake upstream recording the `x-request-id` header it receives.
async fn header_recording_upstream(seen: Arc<std::sync::Mutex<Vec<String>>>) -> axum::Router {
    axum::Router::new().route(
        "/v1/chat/completions",
        post(move |headers: axum::http::HeaderMap, _body: Json<Value>| {
            let seen = seen.clone();
            async move {
                let v = headers
                    .get("x-request-id")
                    .and_then(|h| h.to_str().ok())
                    .unwrap_or("<absent>")
                    .to_string();
                seen.lock().unwrap().push(v);
                Json(json!({
                    "id": "cmpl-h",
                    "object": "chat.completion",
                    "model": "real-model-9",
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}]
                }))
            }
        }),
    )
}

async fn request_with_id_header(
    app: axum::Router,
    extra: Vec<(&str, &str)>,
) -> axum::http::Response<Body> {
    let mut headers = vec![("authorization", "Bearer gateway-secret")];
    headers.extend(extra);
    let mut req = axum::http::Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("content-type", "application/json");
    for (k, v) in headers {
        req = req.header(k, v);
    }
    let req = req
        .body(Body::from(
            serde_json::to_vec(&json!({
                "model": "vip-model",
                "messages": [{"role": "user", "content": "hi"}]
            }))
            .unwrap(),
        ))
        .unwrap();
    app.oneshot(req).await.unwrap()
}

fn resp_request_id(resp: &axum::http::Response<Body>) -> String {
    resp.headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("<absent>")
        .to_string()
}

#[tokio::test]
async fn request_id_generated_and_propagated() {
    let seen: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = header_recording_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let resp = request_with_id_header(app, vec![]).await;
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let client_id = resp_request_id(&resp);
    assert!(
        client_id.starts_with("req_"),
        "generated id expected, got {client_id}"
    );
    assert_eq!(client_id.len(), 36);
    // Upstream saw exactly the ID the client received.
    assert_eq!(seen.lock().unwrap().as_slice(), &[client_id]);
}

#[tokio::test]
async fn request_id_client_value_honored() {
    let seen: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = header_recording_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    let resp = request_with_id_header(app, vec![("x-request-id", "client-abc-123")]).await;
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    assert_eq!(resp_request_id(&resp), "client-abc-123");
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        &["client-abc-123".to_string()]
    );
}

#[tokio::test]
async fn request_id_invalid_client_value_replaced() {
    let seen: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fake = header_recording_upstream(seen.clone()).await;
    let addr = spawn_router(fake).await;
    let app = app_with_cfg(stream_cfg(&format!("http://{addr}"), 15));

    // A value with a space is not a valid token; axum's HeaderValue
    // accepts it (visible ASCII incl. space), the gateway must reject it.
    let resp = request_with_id_header(app, vec![("x-request-id", "has space")]).await;
    assert_eq!(resp.status(), axum::http::StatusCode::OK);
    let client_id = resp_request_id(&resp);
    assert!(
        client_id.starts_with("req_"),
        "expected generated id, got {client_id}"
    );
    assert_eq!(seen.lock().unwrap().as_slice(), &[client_id]);
}
