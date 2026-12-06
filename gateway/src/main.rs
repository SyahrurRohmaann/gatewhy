use std::path::PathBuf;
use std::sync::Arc;

use gateway::config::{spawn_watcher, AppConfig, Config};
use gateway::health;
use gateway::state::SharedState;

#[tokio::main]
async fn main() {
    // request-id-logging: GATEWAY_LOG_FORMAT=json switches the subscriber
    // to one JSON object per line (machine ingestion); anything else
    // keeps the human-readable text format (default).
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("gateway=info,tower_http=warn"));
    if std::env::var("GATEWAY_LOG_FORMAT").ok().as_deref() == Some("json") {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }

    let config_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("config.toml"));

    let cfg = match Config::load(&config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}");
            std::process::exit(1);
        }
    };

    let host = cfg.server.host.clone();
    let port = cfg.server.port;
    let probe_interval = cfg.health.probe_interval_secs;

    // The HTTP client is built inside AppConfig (reload-client change):
    // config, pool, and client always exist as one consistent unit.
    let app_config = match AppConfig::new(cfg) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("client error: {e}");
            std::process::exit(1);
        }
    };
    let shared = Arc::new(SharedState::new(app_config.clone()));

    // graceful-shutdown: one stop channel shared by the HTTP server,
    // the config watcher, and the health probe.
    let (shutdown_tx, shutdown_rx) = gateway::shutdown::channel();

    if let Err(e) = spawn_watcher(config_path, shared.clone(), shutdown_rx.clone()).await {
        eprintln!("watcher error: {e}");
    }

    health::spawn(shared.clone(), probe_interval, shutdown_rx.clone());

    // telemetry-webhook: spawn the exporter only when a URL is set.
    {
        let cfg = app_config.cfg.read().await.clone();
        if let Some(url) = cfg
            .telemetry
            .webhook_url
            .as_ref()
            .map(|s| s.expose().trim().to_string())
            .filter(|s| !s.is_empty())
        {
            if let Some(rx) = app_config.take_telemetry_receiver() {
                let timeout = std::time::Duration::from_secs(cfg.telemetry.timeout_secs.max(1));
                let exporter_client =
                    gateway::build_client(&cfg).unwrap_or_else(|_| reqwest::Client::new());
                gateway::telemetry::spawn_exporter(exporter_client, url, timeout, rx);
                tracing::info!("telemetry webhook exporter started");
            }
        }
    }

    let app = gateway::build_router(shared);

    let addr = format!("{host}:{port}");
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("bind {addr} failed: {e}");
            std::process::exit(1);
        }
    };
    tracing::info!("gateway listening on {addr}");
    // guardrails: expose the TCP peer address via ConnectInfo so the
    // per-client IP allowlist can be enforced on real connections.
    let app = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    let serve_result = axum::serve(listener, app)
        .with_graceful_shutdown(gateway::shutdown::shutdown_signal(shutdown_rx, shutdown_tx))
        .await;
    match &serve_result {
        Ok(()) => tracing::info!("gateway stopped (shutdown complete)"),
        Err(e) => tracing::error!("gateway serve ended with error: {e}"),
    }
}
