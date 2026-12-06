#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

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

/// Web console page (web-console): the static Papan Pool page,
/// embedded in the binary so one artifact serves everything.
const CONSOLE_HTML: &str = include_str!("../web/index.html");

async fn console_page() -> axum::response::Html<&'static str> {
    axum::response::Html(CONSOLE_HTML)
}

pub fn build_router(state: Arc<SharedState>) -> Router {
    Router::new()
        .route("/", get(console_page))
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
