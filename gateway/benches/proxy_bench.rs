//! Micro-benchmarks for the gateway hot path (roadmap Tahap 1 poin 10).
//!
//! Measures a full non-streaming chat request through the real router
//! against an in-process fake upstream, so regressions in auth, alias
//! rewrite, prompt merge, pool selection, and relay are visible as
//! latency changes. Run with: `cargo bench --manifest-path gateway/Cargo.toml`

use std::sync::Arc;

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use tower::ServiceExt;

fn fake_upstream() -> axum::Router {
    axum::Router::new().route(
        "/v1/chat/completions",
        axum::routing::post(
            || async {
                axum::Json(serde_json::json!({
                    "id": "cmpl-bench",
                    "object": "chat.completion",
                    "model": "real-model-9",
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}],
                    "usage": {"prompt_tokens": 10, "completion_tokens": 2, "total_tokens": 12}
                }))
            },
        ),
    )
}

fn bench_proxy(c: &mut Criterion) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");

    // Fake upstream on its own thread/runtime, like e2e tests.
    let (addr_tx, addr_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt2 = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt2.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            addr_tx.send(listener.local_addr().unwrap()).unwrap();
            axum::serve(listener, fake_upstream()).await.unwrap();
        });
    });
    let upstream_addr = addr_rx.recv().unwrap();

    let toml_in = format!(
        r#"
[auth]
gateway_key = "bench-secret"
[upstream]
base_url = "http://{upstream_addr}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[[pool.keys]]
name = "primary"
key = "sk-bench"
weight = 1
[models.aliases]
"fast-model" = "real-model-9"
"#
    );
    let cfg: gateway::config::Config = toml::from_str(&toml_in).unwrap();
    let app_config =
        gateway::config::AppConfig::new(cfg).expect("bench config must build a client");
    let app = gateway::build_router(Arc::new(gateway::state::SharedState::new(app_config)));

    let payload = serde_json::to_vec(&serde_json::json!({
        "model": "fast-model",
        "messages": [{"role": "user", "content": "hello bench"}]
    }))
    .unwrap();

    let mut group = c.benchmark_group("proxy");
    group.throughput(Throughput::Bytes(payload.len() as u64));
    group.bench_function("chat_non_streaming", |b| {
        b.iter(|| {
            rt.block_on(async {
                let req = axum::http::Request::builder()
                    .method("POST")
                    .uri("/v1/chat/completions")
                    .header("authorization", "Bearer bench-secret")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(payload.clone()))
                    .unwrap();
                let resp = app.clone().oneshot(req).await.unwrap();
                assert_eq!(resp.status(), axum::http::StatusCode::OK);
                let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
                    .await
                    .unwrap();
                assert!(!bytes.is_empty());
            })
        })
    });
    group.finish();
}

criterion_group!(benches, bench_proxy);
criterion_main!(benches);
