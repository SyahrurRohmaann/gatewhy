//! Prometheus text exposition and readiness (metrics-ready change).
//!
//! Rendering is hand-rolled (no metrics crate): the series set is
//! small and stable — usage counters/cost from `UsageStore`, pool
//! key-state gauges, and per-deployment circuit state. Label values
//! are escaped per the Prometheus text format; series are emitted in
//! deterministic (sorted) order so output is diff-able in tests.
//!
//! Trust model: like `/healthz`, these endpoints are unauthenticated
//! and meant for local scrapers/probes. Do not expose them directly
//! to untrusted networks (see docs/09-security).

use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::config::Config;
use crate::state::SharedState;

/// Escape a label value per Prometheus text format.
fn esc(v: &str) -> String {
    v.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn labels(pairs: &[(&str, &str)]) -> String {
    if pairs.is_empty() {
        return String::new();
    }
    let inner: Vec<String> = pairs
        .iter()
        .map(|(k, v)| format!("{k}=\"{}\"", esc(v)))
        .collect();
    format!("{{{}}}", inner.join(","))
}

/// Render the full exposition from a config snapshot + pool + store.
pub fn render(config: &Config, state: &SharedState) -> String {
    let mut out = String::new();
    let pool = &state.config.pool;
    let store = &state.config.usage_store;

    out.push_str(
        "# HELP gatewhy_requests_total Completed requests by client, alias and upstream model.\n",
    );
    out.push_str("# TYPE gatewhy_requests_total counter\n");
    let mut snap = store.snapshot();
    snap.sort_by(|a, b| a.0.cmp(&b.0));
    for ((client, alias, upstream), agg) in &snap {
        let l = labels(&[
            ("client", client),
            ("alias", alias),
            ("upstream_model", upstream),
        ]);
        out.push_str(&format!("gatewhy_requests_total{l} {}\n", agg.requests));
    }

    out.push_str("# HELP gatewhy_tokens_total Tokens by kind.\n");
    out.push_str("# TYPE gatewhy_tokens_total counter\n");
    for ((client, alias, upstream), agg) in &snap {
        for (kind, value) in [
            ("prompt", agg.prompt_tokens),
            ("completion", agg.completion_tokens),
            ("total", agg.total_tokens),
        ] {
            let l = labels(&[
                ("client", client),
                ("alias", alias),
                ("upstream_model", upstream),
                ("kind", kind),
            ]);
            out.push_str(&format!("gatewhy_tokens_total{l} {value}\n"));
        }
    }

    out.push_str("# HELP gatewhy_cost_micro_usd_total Accumulated cost in micro-USD (priced models only contribute).\n");
    out.push_str("# TYPE gatewhy_cost_micro_usd_total counter\n");
    for ((client, alias, upstream), agg) in &snap {
        let l = labels(&[
            ("client", client),
            ("alias", alias),
            ("upstream_model", upstream),
        ]);
        out.push_str(&format!(
            "gatewhy_cost_micro_usd_total{l} {}\n",
            agg.cost_micro_usd
        ));
    }

    out.push_str("# HELP gatewhy_pool_keys Pool keys by deployment and state.\n");
    out.push_str("# TYPE gatewhy_pool_keys gauge\n");
    let stats = pool.snapshot_stats();
    let mut keys: Vec<&String> = stats.keys().collect();
    keys.sort();
    for key in keys {
        let (weight, unavailable, retired) = stats[key];
        let _ = weight;
        // snapshot_stats keys are bare names for the implicit
        // deployment and `dep_id/name` for explicit ones.
        let (dep, _name) = match key.split_once('/') {
            Some((d, n)) => (d.to_string(), n.to_string()),
            None => (
                crate::config::IMPLICIT_DEPLOYMENT_ID.to_string(),
                key.clone(),
            ),
        };
        let state_label = if retired {
            "retired"
        } else if unavailable {
            "cooldown"
        } else {
            "available"
        };
        let l = labels(&[("deployment", &dep), ("state", state_label), ("key", key)]);
        out.push_str(&format!("gatewhy_pool_keys{l} 1\n"));
    }

    out.push_str("# HELP gatewhy_circuit_open 1 when the deployment circuit is open.\n");
    out.push_str("# TYPE gatewhy_circuit_open gauge\n");
    let mut dep_ids: Vec<String> = Vec::new();
    for alias in config.models.aliases.keys() {
        if let Some(deps) = config.deployments_for(alias) {
            for d in deps {
                dep_ids.push(d.id);
            }
        }
    }
    dep_ids.sort();
    dep_ids.dedup();
    for dep_id in &dep_ids {
        let open = pool.circuit_open(dep_id) as u64;
        let l = labels(&[("deployment", dep_id)]);
        out.push_str(&format!("gatewhy_circuit_open{l} {open}\n"));
    }

    // selection-metrics (6b): live per-deployment attempt metrics.
    out.push_str(
        "# HELP gatewhy_deployment_in_flight Attempts currently in flight per deployment.\n",
    );
    out.push_str("# TYPE gatewhy_deployment_in_flight gauge\n");
    out.push_str("# HELP gatewhy_deployment_latency_us EMA of finished attempt latency (microseconds) per deployment.\n");
    out.push_str("# TYPE gatewhy_deployment_latency_us gauge\n");
    for dep_id in &dep_ids {
        let (in_flight, latency_us) = pool.deployment_metrics(if dep_id.is_empty() {
            crate::config::IMPLICIT_DEPLOYMENT_ID
        } else {
            dep_id.as_str()
        });
        let l = labels(&[("deployment", dep_id)]);
        out.push_str(&format!("gatewhy_deployment_in_flight{l} {in_flight}\n"));
        if let Some(latency) = latency_us {
            out.push_str(&format!("gatewhy_deployment_latency_us{l} {latency}\n"));
        }
    }

    out
}

/// True when at least one configured deployment has an available key.
pub fn is_ready(config: &Config, state: &SharedState) -> bool {
    let pool = &state.config.pool;
    let mut aliases: Vec<String> = config.models.aliases.keys().cloned().collect();
    aliases.extend(config.models.deployments.keys().cloned());
    aliases.extend(config.models.alias_profiles.keys().cloned());
    aliases.sort();
    aliases.dedup();
    for alias in &aliases {
        if let Some(deps) = config.deployments_for(alias) {
            for dep in &deps {
                if pool.has_available(&dep.pool_id) {
                    return true;
                }
            }
        }
    }
    false
}

pub async fn metrics_handler(
    axum::extract::State(state): axum::extract::State<Arc<SharedState>>,
) -> Response {
    let cfg = state.config.cfg.read().await.clone();
    let body = render(&cfg, &state);
    (
        StatusCode::OK,
        [("content-type", "text/plain; version=0.0.4; charset=utf-8")],
        body,
    )
        .into_response()
}

pub async fn ready_handler(
    axum::extract::State(state): axum::extract::State<Arc<SharedState>>,
) -> Response {
    let cfg = state.config.cfg.read().await.clone();
    if is_ready(&cfg, &state) {
        (StatusCode::OK, "ready").into_response()
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(serde_json::json!({
                "error": {
                    "message": "not ready: no deployment has an available key",
                    "type": "server_error",
                    "code": "not_ready",
                    "param": null,
                }
            })),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::usage::{UsageEvent, UsageStore};

    fn cfg() -> Config {
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g1"
key = "sk-g1"
[models.aliases]
"fast" = "gpt-4o-mini"
"#;
        toml::from_str(toml_in).unwrap()
    }

    #[test]
    fn render_escapes_and_orders() {
        let mut config = cfg();
        config.resolve_env_refs().unwrap();
        let app_config = crate::config::AppConfig::new(config.clone()).unwrap();
        let state = SharedState::new(app_config.clone());
        app_config.usage_store.record(UsageEvent {
            client_name: "al\"ice\\x".to_string(),
            alias: "fast".to_string(),
            upstream_model: "gpt-4o-mini".to_string(),
            key_name: "g1".to_string(),
            stream: false,
            prompt_tokens: Some(10),
            completion_tokens: Some(5),
            total_tokens: Some(15),
            cost_micro_usd: 3500,
            priced: true,
        });
        let text = render(&config, &state);
        assert!(text.contains("gatewhy_requests_total"), "{text}");
        assert!(
            text.contains("al\\\"ice\\\\x"),
            "label escaping broken: {text}"
        );
        assert!(text.contains("gatewhy_cost_micro_usd_total"), "{text}");
        assert!(text.contains("3500"), "{text}");
        assert!(text.contains("gatewhy_pool_keys"), "{text}");
        assert!(text.contains("gatewhy_circuit_open"), "{text}");
        // Deterministic: rendering twice is identical.
        assert_eq!(text, render(&config, &state));
        let _ = UsageStore::new();
    }

    #[test]
    fn readiness_reflects_pool() {
        let mut config = cfg();
        config.resolve_env_refs().unwrap();
        let app_config = crate::config::AppConfig::new(config.clone()).unwrap();
        let state = SharedState::new(app_config.clone());
        assert!(is_ready(&config, &state));
        // Cooldown the only key via a 429 report.
        let hash = crate::util::key_hash("sk-g1");
        app_config.pool.report(
            &hash,
            crate::pool::Outcome::rate_limited(),
            std::time::Duration::from_secs(1800),
        );
        assert!(!is_ready(&config, &state));
    }
}
