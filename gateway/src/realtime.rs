//! Realtime WebSocket proxy (realtime-proxy, 7d).
//!
//! Transparent bidirectional frame forwarding to an
//! OpenAI-compatible upstream (`{base_url}/v1/realtime`). One pool
//! key authenticates the whole session (sticky, stated). Auth and
//! IP guardrails mirror `proxy::route_request` exactly; session
//! usage is recorded from `response.done` events.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;

use crate::proxy::{apply_security_headers, json_error_with};
use crate::state::SharedState;

#[derive(serde::Deserialize)]
pub struct RealtimeQuery {
    pub model: Option<String>,
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Minimal URL encoding for the upstream `model` query value.
fn encode_query_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `https://x` -> `wss://x`, `http://x` -> `ws://x` (other schemes
/// left untouched; reqwest/tungstenite will reject them).
fn ws_scheme(base_url: &str) -> String {
    if let Some(rest) = base_url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base_url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        base_url.to_string()
    }
}

pub async fn handle_realtime(
    State(state): State<Arc<SharedState>>,
    ws: WebSocketUpgrade,
    req: axum::extract::Request,
) -> Response {
    // Peer address for the IP allowlist, read from extensions the
    // same way `proxy::route_request` does (ConnectInfo is not a
    // supported standalone handler extractor in axum 0.8).
    let (parts, _body) = req.into_parts();
    let connect: Option<std::net::SocketAddr> = parts
        .extensions
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0);
    // Query parsing without the extractor (the handler already owns
    // `parts`): one field (`model`), percent-decoded.
    fn percent_decode(s: &str) -> String {
        let bytes = s.as_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'+' => out.push(b' '),
                b'%' if i + 2 < bytes.len() => {
                    let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                    match u8::from_str_radix(hex, 16) {
                        Ok(b) => out.push(b),
                        Err(_) => out.push(b'%'),
                    }
                    i += 2;
                }
                b => out.push(b),
            }
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    let query = RealtimeQuery {
        model: parts.uri.query().and_then(|qs| {
            qs.split('&').find_map(|pair| {
                let (k, v) = pair.split_once('=')?;
                if k != "model" {
                    return None;
                }
                Some(percent_decode(v))
            })
        }),
    };
    let headers: &HeaderMap = &parts.headers;
    // Guardrails timestamp for token expiry.
    let now = now_unix();
    let authorization = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let identity = {
        let cfg = state.config.cfg.read().await;
        crate::auth::authenticate(&cfg, &authorization, now)
    };
    let Some(identity) = identity else {
        let mut r = json_error_with(
            StatusCode::UNAUTHORIZED,
            "invalid gateway key",
            "invalid_request_error",
            "invalid_api_key",
            None,
        );
        apply_security_headers(&mut r);
        return r;
    };

    // guardrails: identical IP allowlist enforcement to
    // `proxy::route_request` — same fail-closed semantics when an
    // allowlist is set but no peer address is available.
    if let Some(allow) = &identity.allowed_ips {
        let peer_allowed = match &connect {
            Some(addr) => allow
                .iter()
                .any(|e| crate::util::ip_matches(&addr.ip(), e).unwrap_or(false)),
            None => false,
        };
        if !peer_allowed {
            let mut r = json_error_with(
                StatusCode::FORBIDDEN,
                "source address not allowed for this key",
                "invalid_request_error",
                "ip_not_allowed",
                None,
            );
            apply_security_headers(&mut r);
            return r;
        }
    }

    // Alias is mandatory (query `model`); then per-client allowlist.
    let Some(alias) = query.model.filter(|m| !m.is_empty()) else {
        let mut r = json_error_with(
            StatusCode::BAD_REQUEST,
            "model query parameter required",
            "invalid_request_error",
            "missing_model",
            Some("model"),
        );
        apply_security_headers(&mut r);
        return r;
    };
    if !identity.allows_model(Some(&alias)) {
        let mut r = json_error_with(
            StatusCode::FORBIDDEN,
            "model not allowed for this key",
            "invalid_request_error",
            "model_not_allowed",
            Some("model"),
        );
        apply_security_headers(&mut r);
        return r;
    }
    // Per-alias client allowlist (7b) applies to Realtime too.
    let (deployments, strategy) = {
        let cfg = state.config.cfg.read().await;
        (cfg.deployments_for(&alias), cfg.strategy_for(&alias))
    };
    let Some(deployments) = deployments else {
        let mut r = json_error_with(
            StatusCode::BAD_REQUEST,
            "unknown model alias",
            "invalid_request_error",
            "unknown_model_alias",
            Some("model"),
        );
        apply_security_headers(&mut r);
        return r;
    };
    if let Some(allowed) = &deployments[0].alias_overrides.allowed_client_names {
        if !allowed.iter().any(|n| n == &identity.name) {
            let mut r = json_error_with(
                StatusCode::FORBIDDEN,
                "model not allowed for this key",
                "invalid_request_error",
                "model_not_allowed",
                Some("model"),
            );
            apply_security_headers(&mut r);
            return r;
        }
    }

    // First OpenAI-compatible eligible deployment in strategy order.
    let mut rng = crate::pool::seeded_rng(now.wrapping_mul(1_000_003).wrapping_add(17));
    let ordered = {
        let weights: Vec<u32> = deployments.iter().map(|d| d.weight.max(1)).collect();
        let metrics: Vec<(u64, Option<u64>)> = deployments
            .iter()
            .map(|d| state.config.pool.deployment_metrics(&d.pool_id))
            .collect();
        let rr = if strategy == crate::config::SelectionStrategy::RoundRobin {
            state.config.pool.next_rr_ticket(&alias)
        } else {
            0
        };
        crate::pool::order_deployments(strategy, &weights, &metrics, rr, &mut rng)
    };
    let chosen = ordered.iter().find_map(|&i| {
        let dep = &deployments[i];
        let provider = crate::provider::for_deployment(dep);
        if provider.name() == "openai" && state.config.pool.has_available(&dep.pool_id) {
            Some((dep.clone(), dep.pool_id.clone()))
        } else {
            None
        }
    });
    let Some((dep, pool_id)) = chosen else {
        let mut r = json_error_with(
            StatusCode::BAD_REQUEST,
            "realtime is not supported for this provider yet",
            "invalid_request_error",
            "realtime_not_supported",
            Some("model"),
        );
        apply_security_headers(&mut r);
        return r;
    };
    let Some(sel) = state.config.pool.select_in(&pool_id, &mut rng) else {
        let mut r = json_error_with(
            StatusCode::SERVICE_UNAVAILABLE,
            "no healthy key available",
            "server_error",
            "no_healthy_key_available",
            None,
        );
        apply_security_headers(&mut r);
        return r;
    };
    let upstream_url = format!(
        "{}/v1/realtime?model={}",
        ws_scheme(dep.base_url.trim_end_matches('/')),
        encode_query_value(&dep.upstream_model)
    );
    let api_key = sel.state.key.expose().to_string();
    let key_name = sel.state.name.clone();
    let identity_name = identity.name.clone();

    // Usage snapshots for the session (pricing + this identity's
    // rate limit), read once at upgrade time like HTTP attempts do
    // per request.
    let (pricing_snap, rl_snap) = {
        let cfg = state.config.cfg.read().await;
        (cfg.pricing.clone(), cfg.rate_limit_for(&identity_name))
    };
    let usage_ctx = crate::proxy::UsageLogCtx::for_session(
        &state,
        alias.clone(),
        dep.upstream_model.clone(),
        key_name.clone(),
        identity_name,
        String::new(),
    )
    .with_snapshots(pricing_snap, rl_snap);

    ws.on_upgrade(move |client_socket| async move {
        run_session(
            client_socket,
            SessionCtx {
                upstream_url,
                api_key,
                pool_id,
                pool: state.config.pool.clone(),
                usage_ctx,
            },
            sel,
        )
        .await
    })
    .into_response()
}

struct SessionCtx {
    upstream_url: String,
    api_key: String,
    pool_id: String,
    pool: Arc<crate::pool::PoolState>,
    usage_ctx: crate::proxy::UsageLogCtx,
}

type UpMessage = tokio_tungstenite::tungstenite::protocol::Message;

/// axum client frame -> tungstenite upstream frame (explicit
/// conversion: the two `Message` types are similar but distinct).
fn to_upstream(msg: Message) -> Option<UpMessage> {
    use tokio_tungstenite::tungstenite::protocol::CloseFrame;
    Some(match msg {
        Message::Text(t) => UpMessage::Text(tokio_tungstenite::tungstenite::Utf8Bytes::from(
            t.to_string(),
        )),
        Message::Binary(b) => UpMessage::Binary(bytes::Bytes::from(b.to_vec())),
        Message::Ping(p) => UpMessage::Ping(bytes::Bytes::from(p.to_vec())),
        Message::Pong(p) => UpMessage::Pong(bytes::Bytes::from(p.to_vec())),
        Message::Close(f) => UpMessage::Close(f.map(|f| CloseFrame {
            code: tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::from(f.code),
            reason: tokio_tungstenite::tungstenite::Utf8Bytes::from(f.reason.to_string()),
        })),
    })
}

/// tungstenite upstream frame -> axum client frame.
fn to_client(msg: UpMessage) -> Option<Message> {
    Some(match msg {
        UpMessage::Text(t) => Message::Text(axum::extract::ws::Utf8Bytes::from(t.to_string())),
        UpMessage::Binary(b) => Message::Binary(axum::body::Bytes::from(b.to_vec())),
        UpMessage::Ping(p) => Message::Ping(axum::body::Bytes::from(p.to_vec())),
        UpMessage::Pong(p) => Message::Pong(axum::body::Bytes::from(p.to_vec())),
        UpMessage::Close(f) => Message::Close(f.map(|f| axum::extract::ws::CloseFrame {
            code: u16::from(f.code),
            reason: f.reason.to_string().into(),
        })),
        UpMessage::Frame(_) => return None,
    })
}

/// One proxied session: connect upstream, forward both ways,
/// record usage from `response.done` events. `sel` (and its pool
/// permits) lives exactly as long as the session.
async fn run_session(client_socket: WebSocket, ctx: SessionCtx, _sel: crate::pool::SelectedKey) {
    let SessionCtx {
        upstream_url,
        api_key,
        pool_id,
        pool,
        usage_ctx,
    } = ctx;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::http::HeaderValue;

    let mut request = match upstream_url.as_str().into_client_request() {
        Ok(r) => r,
        Err(_) => return,
    };
    if let Ok(v) = HeaderValue::from_str(&format!("Bearer {api_key}")) {
        request.headers_mut().insert("authorization", v);
    }
    // (conversion helpers below translate between axum's Message
    // types and tungstenite's — they are similar but distinct.)
    let (upstream, _) = match tokio_tungstenite::connect_async(request).await {
        Ok(pair) => pair,
        Err(e) => {
            tracing::warn!("realtime upstream connect failed: {e}");
            // Client already upgraded: one structured error frame,
            // then close. No usage, no [DONE] analogue.
            let mut client = client_socket;
            let _ = client
                .send(Message::Text(axum::extract::ws::Utf8Bytes::from_static(
                    r#"{"error":{"message":"upstream unreachable","type":"upstream_error"}}"#,
                )))
                .await;
            let _ = client.close().await;
            return;
        }
    };

    // Attempt guard for deployment latency/in-flight accounting:
    // realtime sessions are long-lived; the guard finishes when
    // the session ends (drop covers every exit path).
    let guard = pool.begin_attempt(&pool_id);
    let (mut client_tx, mut client_rx) = client_socket.split();
    let (mut up_tx, mut up_rx) = upstream.split();

    // Forward client -> upstream. The stop signal is a `watch`
    // flag (persistent state), NOT a Notify: a notification fired
    // before the task reaches its await would be lost and could
    // hang this task (and thus the session) forever.
    let (stop_tx, mut stop_rx) = tokio::sync::watch::channel(false);
    let c2u = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = stop_rx.changed() => break,
                frame = client_rx.next() => {
                    match frame {
                        Some(Ok(msg)) => {
                            let was_close = matches!(msg, Message::Close(_));
                            if let Some(mapped) = to_upstream(msg) {
                                if up_tx.send(mapped).await.is_err() {
                                    break;
                                }
                            }
                            if was_close {
                                break;
                            }
                        }
                        _ => break,
                    }
                }
            }
        }
    });

    // Forward upstream -> client, inspecting response.done usage.
    let mut client_alive = true;
    while client_alive {
        match up_rx.next().await {
            Some(Ok(msg)) => {
                // Usage inspection on text frames only.
                if let UpMessage::Text(t) = &msg {
                    if t.contains("response.done") {
                        if let Ok(v) = serde_json::from_str::<Value>(t) {
                            if v.get("type").and_then(Value::as_str) == Some("response.done") {
                                if let Some(u) = crate::prompt::extract_usage(&v) {
                                    usage_ctx.record(u, true);
                                }
                            }
                        }
                    }
                }
                let was_close = matches!(msg, UpMessage::Close(_));
                if let Some(mapped) = to_client(msg) {
                    if client_tx.send(mapped).await.is_err() {
                        client_alive = false;
                    }
                }
                if was_close {
                    break;
                }
            }
            _ => break,
        }
    }
    let _ = stop_tx.send(true);
    let _ = c2u.await;
    guard.finish();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ws_scheme_mapping() {
        assert_eq!(ws_scheme("https://api.openai.com"), "wss://api.openai.com");
        assert_eq!(ws_scheme("http://127.0.0.1:9000"), "ws://127.0.0.1:9000");
        assert_eq!(ws_scheme("wss://already"), "wss://already");
    }

    #[test]
    fn query_encoding() {
        assert_eq!(encode_query_value("gpt-4o"), "gpt-4o");
        assert_eq!(encode_query_value("a b/c"), "a%20b%2Fc");
    }
}
