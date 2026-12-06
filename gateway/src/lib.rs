#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use axum::response::Response;
use axum::routing::get;
use axum::Router;
use thiserror::Error;

use crate::config::Config;
use crate::proxy::route_request;
use crate::state::SharedState;

pub mod admin;
pub mod auth;
pub mod cache;
pub mod config;
pub mod health;
pub mod metrics;
pub mod pool;
pub mod prompt;
pub mod provider;
pub mod proxy;
pub mod ratelimit;
pub mod realtime;
pub mod secret;
pub mod share;
pub mod shutdown;
pub mod state;
pub mod telemetry;
pub mod usage;
pub mod util;

/// Web console pages (web-console, web-pages): static pages
/// embedded in the binary so one artifact serves everything.
/// The shared stylesheet/script are served as assets.
const CONSOLE_HTML: &str = include_str!("../web/index.html");
const CONSOLE_CSS: &str = include_str!("../web/console.css");
const CONSOLE_JS: &str = include_str!("../web/_shared.js");
const POOL_HTML: &str = include_str!("../web/pool.html");
const MODEL_HTML: &str = include_str!("../web/model.html");
const LOG_HTML: &str = include_str!("../web/log.html");
const SETTINGS_HTML: &str = include_str!("../web/settings.html");
const PROVIDERS_HTML: &str = include_str!("../web/providers.html");
const PROVIDER_DETAIL_HTML: &str = include_str!("../web/provider-detail.html");
const DEPLOYMENTS_HTML: &str = include_str!("../web/deployments.html");
const PROFILES_HTML: &str = include_str!("../web/profiles.html");
const SEMANTIC_HTML: &str = include_str!("../web/semantic.html");
const REALTIME_HTML: &str = include_str!("../web/realtime.html");
const SHARE_HTML: &str = include_str!("../web/share.html");

fn html_page(body: &'static str) -> axum::response::Html<&'static str> {
    axum::response::Html(body)
}

async fn console_css() -> Response {
    use axum::http::header::CONTENT_TYPE;
    use axum::response::IntoResponse;
    let mut r = axum::body::Body::from(CONSOLE_CSS).into_response();
    r.headers_mut().insert(
        CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/css; charset=utf-8"),
    );
    r
}

async fn console_js() -> Response {
    use axum::http::header::CONTENT_TYPE;
    use axum::response::IntoResponse;
    let mut r = axum::body::Body::from(CONSOLE_JS).into_response();
    r.headers_mut().insert(
        CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/javascript; charset=utf-8"),
    );
    r
}

const LOGIN_HTML: &str = include_str!("../web/login.html");

const SESSION_COOKIE: &str = "gw_session";

fn session_cookie_value(headers: &axum::http::HeaderMap) -> Option<String> {
    let raw = headers.get("cookie")?.to_str().ok()?;
    raw.split(';').find_map(|pair| {
        let (k, v) = pair.trim().split_once('=')?;
        (k == SESSION_COOKIE).then(|| v.trim().to_string())
    })
}

/// Safe local redirect target from a user-supplied `next` value:
/// must start with `/` but not `//` (open-redirect guard).
fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(n) if n.starts_with('/') && !n.starts_with("//") && !n.contains('\\') => n.to_string(),
        _ => "/".to_string(),
    }
}

/// Console gate (console-login): browser navigation without a
/// live session is redirected to /login?next=<original>. Applied
/// as middleware to the console sub-router only — API routes
/// keep Bearer auth exactly as before.
async fn require_console_session(
    axum::extract::State(state): axum::extract::State<Arc<SharedState>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    use axum::response::IntoResponse;
    let original = req
        .uri()
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());
    let live = session_cookie_value(req.headers()).and_then(|id| state.config.sessions.lookup(&id));
    match live {
        Some(_) => next.run(req).await,
        None => {
            let loc = format!("/login?next={}", percent_encode_path(&original));
            let mut r = (axum::http::StatusCode::FOUND, ()).into_response();
            if let Ok(v) = axum::http::HeaderValue::from_str(&loc) {
                r.headers_mut().insert(axum::http::header::LOCATION, v);
            }
            r
        }
    }
}

fn percent_encode_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'/'
            | b'?'
            | b'='
            | b'&' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `GET /login` — public login form (token field only).
async fn login_page() -> axum::response::Html<&'static str> {
    axum::response::Html(LOGIN_HTML)
}

/// `POST /login` — form token → session cookie + 303, or 401 generic.
async fn login_submit(
    axum::extract::State(state): axum::extract::State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    use axum::http::header::SET_COOKIE;
    use axum::response::IntoResponse;

    // Bounded form read: login bodies are tiny by design.
    if body.len() > 4096 {
        return crate::proxy::json_error_with(
            axum::http::StatusCode::PAYLOAD_TOO_LARGE,
            "body too large",
            "invalid_request_error",
            "payload_too_large",
            None,
        );
    }
    let form = String::from_utf8_lossy(&body);
    let mut token = String::new();
    let mut next: Option<String> = None;
    for pair in form.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let v_decoded = percent_decode(v);
            match k {
                "token" => token = v_decoded,
                "next" => next = Some(v_decoded),
                _ => {}
            }
        }
    }
    let target = safe_next(next.as_deref());
    let now = crate::share::now_unix();
    let identity = {
        let cfg = state.config.cfg.read().await;
        crate::auth::authenticate(&cfg, &format!("Bearer {token}"), now)
    };
    let Some(identity) = identity else {
        // Generic failure: never reveal whether the token was wrong
        // or expired.
        let body_html = LOGIN_HTML.replace(
            "<!--LOGIN_ERROR-->",
            "<p style=\"color:var(--lumin);margin:0 0 12px\">Token tidak dikenal atau sudah kedaluwarsa.</p>",
        );
        let _ = &headers;
        return (
            axum::http::StatusCode::UNAUTHORIZED,
            axum::response::Html(body_html),
        )
            .into_response();
    };
    let session_id = state.config.sessions.create(&identity.name);
    let cookie =
        format!("{SESSION_COOKIE}={session_id}; HttpOnly; Path=/; SameSite=Lax; Max-Age=86400");
    let mut r = axum::response::Redirect::to(&target).into_response();
    if let Ok(v) = axum::http::HeaderValue::from_str(&cookie) {
        r.headers_mut().insert(SET_COOKIE, v);
    }
    r
}

/// `POST /logout` — destroy the session and expire the cookie.
async fn logout_submit(
    axum::extract::State(state): axum::extract::State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    use axum::http::header::SET_COOKIE;
    use axum::response::IntoResponse;
    if let Some(id) = session_cookie_value(&headers) {
        state.config.sessions.destroy(&id);
    }
    let mut r = axum::response::Redirect::to("/login").into_response();
    if let Ok(v) = axum::http::HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}=; HttpOnly; Path=/; SameSite=Lax; Max-Age=0"
    )) {
        r.headers_mut().insert(SET_COOKIE, v);
    }
    r
}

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

pub fn build_router(state: Arc<SharedState>) -> Router {
    // Console pages are the only session-gated surface; the API
    // routes below keep Bearer auth exactly as before.
    let console = Router::new()
        .route("/", get(|| async { html_page(CONSOLE_HTML) }))
        .route("/pool", get(|| async { html_page(POOL_HTML) }))
        .route("/model", get(|| async { html_page(MODEL_HTML) }))
        .route("/log", get(|| async { html_page(LOG_HTML) }))
        .route("/settings", get(|| async { html_page(SETTINGS_HTML) }))
        .route("/providers", get(|| async { html_page(PROVIDERS_HTML) }))
        .route(
            "/providers/detail",
            get(|| async { html_page(PROVIDER_DETAIL_HTML) }),
        )
        .route(
            "/deployments",
            get(|| async { html_page(DEPLOYMENTS_HTML) }),
        )
        .route("/profiles", get(|| async { html_page(PROFILES_HTML) }))
        .route("/semantic", get(|| async { html_page(SEMANTIC_HTML) }))
        .route("/realtime", get(|| async { html_page(REALTIME_HTML) }))
        .route("/share", get(|| async { html_page(SHARE_HTML) }))
        .route("/assets/console.css", get(console_css))
        .route("/assets/console.js", get(console_js))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_console_session,
        ));
    Router::new()
        .merge(console)
        .route("/login", get(login_page).post(login_submit))
        .route("/logout", axum::routing::post(logout_submit))
        .route(
            "/v1/chat/completions",
            get(route_request).post(route_request),
        )
        .route("/v1/models", get(route_request))
        .route("/v1/embeddings", get(route_request).post(route_request))
        .route("/v1/completions", get(route_request).post(route_request))
        .route("/v1/responses", get(route_request).post(route_request))
        .route("/v1/moderations", get(route_request).post(route_request))
        .route("/v1/messages", get(route_request).post(route_request))
        // realtime-proxy (7d): WebSocket upgrade needs its own
        // handler (auth duplicated deliberately — see realtime.rs).
        .route("/v1/realtime", get(crate::realtime::handle_realtime))
        .route("/healthz", get(route_request))
        // metrics-ready change: unauthenticated observability endpoints,
        // same local-trust model as /healthz (see docs/09-security).
        .route("/metrics", get(crate::metrics::metrics_handler))
        .route("/ready", get(crate::metrics::ready_handler))
        // admin-api change: master-only administration namespace.
        .route(
            "/_admin/v1/client-keys",
            get(crate::admin::list_client_keys).post(crate::admin::create_client_key),
        )
        .route(
            "/_admin/v1/client-keys/{name}",
            axum::routing::delete(crate::admin::delete_client_key),
        )
        .route(
            "/_admin/v1/pricing",
            get(crate::admin::get_pricing).patch(crate::admin::patch_pricing),
        )
        .route("/_admin/v1/usage", get(crate::admin::get_usage_snapshot))
        // persistent-share (7e): admin-only creation/revocation,
        // authenticated read page.
        .route(
            "/_admin/v1/shares",
            get(crate::admin::list_shares).post(crate::admin::create_share),
        )
        .route(
            "/_admin/v1/shares/{id}",
            axum::routing::delete(crate::admin::revoke_share),
        )
        .route("/share/{id}", get(crate::share::handle_share_read))
        .route("/_admin/v1/audit", get(crate::admin::get_audit))
        .route("/_admin/v1/openapi.json", get(crate::admin::openapi))
        .with_state(state)
}

/// Structured startup failure while building the upstream HTTP client.
/// Replaces the historical `expect` panics: an invalid proxy URL or a
/// failed client build is now a testable error (see `body_limit` change).
#[derive(Debug, Error)]
pub enum BuildClientError {
    #[error("invalid proxy url in [upstream.proxy].url '{url}': {source}")]
    InvalidProxyUrl { url: String, source: reqwest::Error },
    #[error("failed to build reqwest client: {0}")]
    BuildFailed(#[source] reqwest::Error),
}

pub fn build_client(config: &Config) -> Result<reqwest::Client, BuildClientError> {
    let connect = Duration::from_secs(config.upstream.connect_timeout_secs.max(1));
    let request = Duration::from_secs(config.upstream.request_timeout_secs.max(1));
    let mut builder = reqwest::Client::builder()
        .connect_timeout(connect)
        .timeout(request)
        .pool_idle_timeout(Duration::from_secs(90));
    if let Some(p) = &config.upstream.proxy {
        if let Some(url) = &p.url {
            let mut proxy = reqwest::Proxy::all(url.clone()).map_err(|source| {
                BuildClientError::InvalidProxyUrl {
                    url: url.clone(),
                    source,
                }
            })?;
            if let (Some(u), Some(pw)) = (&p.username, &p.password) {
                proxy = proxy.basic_auth(u, pw.expose());
            }
            builder = builder.proxy(proxy);
            tracing::info!("upstream proxy configured: {url}");
        }
    }
    builder.build().map_err(BuildClientError::BuildFailed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg_with_proxy(url: &str) -> Config {
        let toml_in = format!(
            r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[upstream]
proxy = {{ url = "{url}" }}
"#
        );
        toml::from_str(&toml_in).unwrap()
    }

    #[test]
    fn invalid_proxy_url_is_structured_error_not_panic() {
        let cfg = cfg_with_proxy("://not a valid proxy url");
        match build_client(&cfg) {
            Err(BuildClientError::InvalidProxyUrl { url, .. }) => {
                assert_eq!(url, "://not a valid proxy url");
            }
            other => panic!(
                "expected InvalidProxyUrl, got {:?}",
                other.map(|_| "Ok(client)")
            ),
        }
    }

    #[test]
    fn valid_proxy_url_builds_client() {
        let cfg = cfg_with_proxy("http://127.0.0.1:8080");
        assert!(build_client(&cfg).is_ok());
    }
}
