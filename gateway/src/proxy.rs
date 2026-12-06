use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::stream::StreamExt;
use rand::rngs::StdRng;
use serde_json::{json, Value};
use tracing::warn;

use crate::pool::{seeded_rng, Outcome, SelectedKey};
use crate::state::SharedState;

pub struct ChatProxy {
    state: Arc<SharedState>,
    rng: StdRng,
    request_id: String,
    /// Authenticated client identity (virtual-keys change), resolved
    /// once in `route_request`. None = unauthenticated.
    identity: Option<crate::auth::ClientIdentity>,
}

impl ChatProxy {
    pub fn new(state: Arc<SharedState>) -> ChatProxy {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        ChatProxy {
            state,
            rng: seeded_rng(now),
            request_id: String::new(),
            identity: None,
        }
    }

    pub fn with_request_id(mut self, request_id: String) -> ChatProxy {
        self.request_id = request_id;
        self
    }

    pub fn with_identity(mut self, identity: Option<crate::auth::ClientIdentity>) -> ChatProxy {
        self.identity = identity;
        self
    }

    /// 401 response when unauthenticated; None when authenticated.
    fn require_auth(&self) -> Option<Response> {
        if self.identity.is_some() {
            None
        } else {
            Some(json_error_with(
                StatusCode::UNAUTHORIZED,
                "invalid gateway key",
                "invalid_request_error",
                "invalid_api_key",
                None,
            ))
        }
    }

    /// 403 when the identity's allowlist excludes this alias.
    fn require_model_allowed(&self, alias: Option<&str>) -> Option<Response> {
        let allowed = match &self.identity {
            Some(id) => id.allows_model(alias),
            None => false,
        };
        if allowed {
            None
        } else {
            Some(json_error_with(
                StatusCode::FORBIDDEN,
                "model not allowed for this key",
                "invalid_request_error",
                "model_not_allowed",
                Some("model"),
            ))
        }
    }

    pub async fn route(self, req: axum::extract::Request) -> Response {
        let path = req.uri().path().to_string();
        match path.as_str() {
            "/v1/chat/completions" => self.chat_completions(req).await,
            "/v1/embeddings" => self.embeddings(req).await,
            "/v1/completions" => self.completions(req).await,
            "/v1/responses" => self.responses(req).await,
            "/v1/moderations" => self.moderations(req).await,
            "/v1/messages" => self.messages_native(req).await,
            "/v1/models" => self.models_list(req).await,
            "/healthz" => healthz(),
            _ => json_error_with(
                StatusCode::NOT_FOUND,
                "route not found",
                "invalid_request_error",
                "route_not_found",
                None,
            ),
        }
    }

    // Authentication happens once in `route_request` via
    // `crate::auth::authenticate`; handlers only consult
    // `self.identity` through `require_auth` / `require_model_allowed`.

    async fn chat_completions(mut self, req: axum::extract::Request) -> Response {
        if let Some(denied) = self.require_auth() {
            return denied;
        }

        let (_base_url, operator, max_retries, body_limit, timing) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.upstream.base_url.clone(),
                cfg.prompt.system_prompt.expose().to_string(),
                cfg.upstream.max_retries as usize,
                // Single source of truth (body-limit change): the active
                // config value, read per request so hot reload applies.
                cfg.server.body_limit_mb.saturating_mul(1024 * 1024),
                ForwardTiming {
                    max_cooldown: std::time::Duration::from_secs(cfg.upstream.max_cooldown_secs),
                    backoff_base_ms: cfg.upstream.retry_backoff_base_ms,
                    backoff_max_ms: cfg.upstream.retry_backoff_max_ms,
                    heartbeat: std::time::Duration::from_secs(
                        cfg.upstream.stream_heartbeat_secs.max(1),
                    ),
                    stream_timeouts: StreamTimeouts::from_config(&cfg.upstream),
                },
            )
        };

        let (_, body) = req.into_parts();
        let raw = match axum::body::to_bytes(body, body_limit).await {
            Ok(b) => b,
            Err(_) => {
                return json_error_with(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "body too large",
                    "invalid_request_error",
                    "payload_too_large",
                    None,
                )
            }
        };
        let parsed: Value = match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(_) => {
                return json_error_with(
                    StatusCode::BAD_REQUEST,
                    "invalid JSON body",
                    "invalid_request_error",
                    "invalid_json",
                    None,
                )
            }
        };
        if parsed.get("messages").and_then(|m| m.as_array()).is_none() {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "messages array required",
                "invalid_request_error",
                "missing_messages",
                Some("messages"),
            );
        }
        let is_stream = parsed
            .get("stream")
            .and_then(|s| s.as_bool())
            .unwrap_or(false);
        let client_alias = parsed
            .get("model")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_default();
        if let Some(denied) = self.require_model_allowed(Some(&client_alias)) {
            return denied;
        }

        // Resolve deployments first (unknown alias is a client error
        // before any upstream contact), then build the body per
        // deployment inside run_attempts.
        let (deployments, strategy) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.deployments_for(&client_alias),
                cfg.strategy_for(&client_alias),
            )
        };
        let Some(deployments) = deployments else {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "unknown model alias",
                "invalid_request_error",
                "unknown_model_alias",
                Some("model"),
            );
        };

        // alias-overrides-compact (7b): per-alias guardrails, checked
        // against the (uniform per-alias) resolved overrides before
        // any attempt. Deployments of one alias share the alias
        // profile, so the first deployment's overrides speak for all.
        let overrides = deployments[0].alias_overrides.clone();
        if let Some(allowed) = &overrides.allowed_client_names {
            let identity_name = self
                .identity
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_default();
            if !allowed.iter().any(|n| n == &identity_name) {
                return json_error_with(
                    StatusCode::FORBIDDEN,
                    "model not allowed for this key",
                    "invalid_request_error",
                    "model_not_allowed",
                    Some("model"),
                );
            }
        }
        if is_stream && overrides.allow_streaming == Some(false) {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "streaming disabled for this model",
                "invalid_request_error",
                "streaming_disabled",
                Some("stream"),
            );
        }
        let has_tools = parsed
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        if has_tools && overrides.allow_tools == Some(false) {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "tools disabled for this model",
                "invalid_request_error",
                "tools_disabled",
                Some("tools"),
            );
        }
        // Sampling maximums (7b): temperature/top_p as f64, output
        // caps against either token field the client used.
        let temp_violation = parsed
            .get("temperature")
            .and_then(Value::as_f64)
            .is_some_and(|v| overrides.param_maximums.temperature.is_some_and(|m| v > m));
        let top_p_violation = parsed
            .get("top_p")
            .and_then(Value::as_f64)
            .is_some_and(|v| overrides.param_maximums.top_p.is_some_and(|m| v > m));
        let out_violation = overrides.param_maximums.max_output_tokens.is_some_and(|m| {
            ["max_completion_tokens", "max_tokens"].iter().any(|f| {
                parsed
                    .get(*f)
                    .and_then(Value::as_u64)
                    .is_some_and(|v| v > m)
            })
        });
        if temp_violation || top_p_violation || out_violation {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "parameter out of range for this model",
                "invalid_request_error",
                "parameter_out_of_range",
                None,
            );
        }

        // Injection scope (7b): per deployment — alias flag wins over
        // the legacy table; alias prompt wins over the global one.
        // Computed per deployment in the closure from the already
        // resolved overrides, keeping the closure pure.
        let legacy_inject = {
            let cfg = self.state.config.cfg.read().await;
            deployments
                .iter()
                .map(|d| (d.id.clone(), cfg.should_inject(&d.upstream_model)))
                .collect::<std::collections::HashMap<_, _>>()
        };
        let operator_prompt = operator.clone();

        // Semantic cache (7c): per-(client, alias) lookup BEFORE any
        // deployment attempt. Embeddings only through an
        // OpenAI-compatible deployment; any failure falls through.
        let semantic_settings = overrides.semantic.clone();
        let mut semantic_store: Option<SemanticStoreCtx> = None;
        if !is_stream && !has_tools {
            if let Some(settings) = &semantic_settings {
                let messages = parsed
                    .get("messages")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if let Some(text) = crate::prompt::conversation_text(&messages) {
                    let identity_name = self
                        .identity
                        .as_ref()
                        .map(|i| i.name.clone())
                        .unwrap_or_default();
                    let partition = crate::cache::semantic_partition(&identity_name, &client_alias);
                    if let Some(vector) = self
                        .embed_text(&deployments, &settings.embedding_model, &text)
                        .await
                    {
                        if let Some(hit) = self.state.config.semantic_cache.lookup(
                            &partition,
                            &vector,
                            settings.similarity,
                            std::time::Instant::now(),
                        ) {
                            return self
                                .replay_cached(hit, &client_alias, &deployments[0])
                                .await;
                        }
                        semantic_store = Some(SemanticStoreCtx {
                            partition,
                            vector,
                            ttl: settings.ttl,
                        });
                    }
                }
            }
        }

        self.run_attempts(RunAttempts {
            deployments: &deployments,
            build_body: &|dep| {
                let mut body = parsed.clone();
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("model".into(), json!(dep.upstream_model.clone()));
                }
                // Sampling defaults (7b): fill only omitted fields.
                if let Some(obj) = body.as_object_mut() {
                    let d = &dep.alias_overrides.param_defaults;
                    if obj.get("temperature").is_none() {
                        if let Some(v) = d.temperature {
                            obj.insert("temperature".into(), json!(v));
                        }
                    }
                    if obj.get("top_p").is_none() {
                        if let Some(v) = d.top_p {
                            obj.insert("top_p".into(), json!(v));
                        }
                    }
                    if obj.get("max_completion_tokens").is_none() && obj.get("max_tokens").is_none()
                    {
                        if let Some(v) = d.max_output_tokens {
                            obj.insert("max_completion_tokens".into(), json!(v));
                        }
                    }
                }
                let inject = dep
                    .alias_overrides
                    .inject
                    .unwrap_or_else(|| legacy_inject.get(&dep.id).copied().unwrap_or(false));
                let prompt_text = dep
                    .alias_overrides
                    .system_prompt
                    .as_ref()
                    .map(|s| s.expose().to_string())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| operator_prompt.clone());
                if inject && !prompt_text.trim().is_empty() {
                    if let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) {
                        crate::prompt::merge_prompt(messages, &prompt_text);
                    }
                }
                // Auto-compact (7b): only when over the effective
                // limit; the run_attempts guard re-checks afterwards.
                let ov = &dep.alias_overrides;
                if ov.auto_compact {
                    if let Some(limit) = ov.effective_context_limit {
                        let chars = body.to_string().chars().count() as u64;
                        let estimate = chars.div_ceil(4);
                        if estimate > limit {
                            if let Some(messages) =
                                body.get_mut("messages").and_then(Value::as_array_mut)
                            {
                                let before = messages.len();
                                let mut compacted = crate::prompt::compact_messages(
                                    messages,
                                    ov.keep_recent_turns.max(1) as usize,
                                );
                                std::mem::swap(messages, &mut compacted);
                                tracing::info!(
                                    dropped = before.saturating_sub(messages.len()),
                                    kept = messages.len(),
                                    "context.compacted"
                                );
                            }
                        }
                    }
                }
                crate::prompt::ensure_include_usage(&mut body, is_stream);
                body
            },
            is_stream,
            client_alias: &client_alias,
            timing,
            max_retries,
            path: "chat/completions",
            strategy,
            native_messages: false,
            semantic_store,
        })
        .await
    }

    /// Embed text via the first OpenAI-compatible deployment in the
    /// resolved list (7c): pool select only (no outcome reporting —
    /// this is an internal call, not a client attempt). `None` on
    /// any failure; the caller falls through to the normal path.
    async fn embed_text(
        &mut self,
        deployments: &[crate::config::ResolvedDeployment],
        embedding_model: &str,
        text: &str,
    ) -> Option<Vec<f32>> {
        let dep = deployments
            .iter()
            .find(|d| crate::provider::for_deployment(d).name() == "openai")?;
        let sel = self
            .state
            .config
            .pool
            .select_in(&dep.pool_id, &mut self.rng)?;
        let http = self.state.config.client().await;
        let url = format!("{}/v1/embeddings", dep.base_url.trim_end_matches('/'));
        let resp = http
            .post(&url)
            .bearer_auth(sel.state.key.expose())
            .json(&json!({"model": embedding_model, "input": text}))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            warn!("semantic embedding upstream status {}", resp.status());
            return None;
        }
        let body: Value = resp.json().await.ok()?;
        let vector = body
            .pointer("/data/0/embedding")?
            .as_array()?
            .iter()
            .map(|v| v.as_f64().map(|f| f as f32))
            .collect::<Option<Vec<f32>>>()?;
        if vector.is_empty() {
            return None;
        }
        Some(vector)
    }

    /// Replay a semantic-cache hit exactly like an exact-cache hit
    /// (usage recorded with key name `semantic-cache`, pricing and
    /// rate-limit snapshots read from the live config).
    async fn replay_cached(
        &self,
        hit: crate::cache::CachedResponse,
        client_alias: &str,
        dep: &crate::config::ResolvedDeployment,
    ) -> Response {
        if let Ok(v) = serde_json::from_slice::<Value>(&hit.body) {
            if let Some(u) = crate::prompt::extract_usage(&v) {
                let client_name = self
                    .identity
                    .as_ref()
                    .map(|i| i.name.clone())
                    .unwrap_or_default();
                let (pricing_snap, rl_snap) = {
                    let cfg = self.state.config.cfg.read().await;
                    (cfg.pricing.clone(), cfg.rate_limit_for(&client_name))
                };
                let log_ctx = UsageLogCtx {
                    model: client_alias.to_string(),
                    upstream_model: dep.upstream_model.clone(),
                    key_name: "semantic-cache".to_string(),
                    status: hit.status,
                    request_id: self.request_id.clone(),
                    client_name,
                    limiter: self.state.config.rate_limiter.clone(),
                    rate_limit: rl_snap,
                    store: self.state.config.usage_store.clone(),
                    pricing: pricing_snap,
                    telemetry: self.state.config.telemetry_queue.clone(),
                };
                log_ctx.record(u, false);
            }
        }
        let mut resp = build_response(
            StatusCode::from_u16(hit.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            hit.headers,
            Body::from(hit.body),
        );
        if let Ok(hv) = axum::http::HeaderValue::from_str("HIT") {
            resp.headers_mut().insert("x-cache", hv);
        }
        if let Ok(hv) = axum::http::HeaderValue::from_str("HIT") {
            resp.headers_mut().insert("x-semantic-cache", hv);
        }
        resp
    }

    /// Shared attempt loop for every proxied endpoint (Tahap 2/3):
    /// outer loop walks the alias's deployments in list order
    /// (selection strategy arrives in the deployment-selection
    /// change); inner loop is the original attempt loop â€” pool
    /// selection within the deployment, forward, outcome reporting,
    /// inter-attempt backoff, last-error surfacing across deployments.
    /// With one implicit deployment this is behavior-identical to the
    /// pre-deployment loop.
    async fn run_attempts(&mut self, req: RunAttempts<'_>) -> Response {
        // rate-limiting: RPM take + client concurrency permit, before
        // any upstream contact. Permit lives until this function
        // returns (RAII), like the pool permits in SelectedKey.
        let now = std::time::Instant::now();
        let (rl_cfg, client_permit) = {
            let cfg = self.state.config.cfg.read().await;
            let name = self
                .identity
                .as_ref()
                .map(|i| i.name.clone())
                .unwrap_or_default();
            let rl = cfg.rate_limit_for(&name);
            (rl, name)
        };
        let client_name_for_limit = client_permit.clone();
        let mut rate_headers: Vec<(String, axum::http::HeaderValue)> = Vec::new();
        if rl_cfg.has_limits() {
            match self
                .state
                .config
                .rate_limiter
                .take_request(&client_name_for_limit, &rl_cfg, now)
            {
                Ok(snap) => {
                    rate_headers = rate_limit_headers(&snap);
                }
                Err(wait_secs) => {
                    return rate_limited_response(wait_secs, &rl_cfg, &client_name_for_limit, self);
                }
            }
        }
        // usage-store-budget: cumulative-cost budget gate, checked
        // before any attempt (and before RPM, as money outranks rate).
        {
            let cfg = self.state.config.cfg.read().await;
            if let Some(budget) = cfg.budget_for(&client_name_for_limit) {
                let spent = self
                    .state
                    .config
                    .usage_store
                    .identity_cost(&client_name_for_limit);
                if spent >= budget {
                    let mut resp = json_error_with(
                        StatusCode::TOO_MANY_REQUESTS,
                        "budget exceeded",
                        "rate_limit_error",
                        "budget_exceeded",
                        None,
                    );
                    let set = |resp: &mut Response, k: &str, v: u64| {
                        if let Ok(name) = axum::http::HeaderName::from_bytes(k.as_bytes()) {
                            if let Ok(hv) = axum::http::HeaderValue::from_str(&v.to_string()) {
                                resp.headers_mut().insert(name, hv);
                            }
                        }
                    };
                    set(&mut resp, "x-budget-limit-micro-usd", budget);
                    set(
                        &mut resp,
                        "x-budget-remaining-micro-usd",
                        budget.saturating_sub(spent),
                    );
                    return resp;
                }
            }
        }
        let _client_permit = if rl_cfg.max_concurrency.is_some() {
            match self.state.config.rate_limiter.try_acquire_concurrency(
                &client_name_for_limit,
                &rl_cfg,
                now,
            ) {
                Ok(p) => p,
                Err(wait_secs) => {
                    return rate_limited_response(wait_secs, &rl_cfg, &client_name_for_limit, self);
                }
            }
        } else {
            None
        };

        let timing = req.timing;
        let max_attempts = 1 + req.max_retries;
        let mut attempts = 0usize;
        let mut last_fail: Option<Response> = None;
        let mut saw_auth_fail = false;

        // deployment-selection: order eligible deployments by the
        // alias strategy (health-aware: only deployments with an
        // available key participate). With a single deployment this
        // is trivially the identity order.
        let ordered_indexes: Vec<usize> = {
            let weights: Vec<u32> = req
                .deployments
                .iter()
                .map(|d| (req.strategy, d.weight))
                .map(|(_, w)| w.max(1))
                .collect();
            let eligible: Vec<usize> = req
                .deployments
                .iter()
                .enumerate()
                .filter(|(_, d)| self.state.config.pool.has_available(&d.pool_id))
                .map(|(i, _)| i)
                .collect();
            let elig_weights: Vec<u32> = eligible.iter().map(|&i| weights[i]).collect();
            // selection-metrics (6b): snapshot per-eligible-deployment
            // metrics (in-flight + latency EMA) for ordering. Only the
            // metric strategies read them; others receive them unused.
            let elig_metrics: Vec<(u64, Option<u64>)> = eligible
                .iter()
                .map(|&i| {
                    let d = &req.deployments[i];
                    self.state.config.pool.deployment_metrics(&d.pool_id)
                })
                .collect();
            let rr_start = if req.strategy == crate::config::SelectionStrategy::RoundRobin {
                self.state.config.pool.next_rr_ticket(req.client_alias)
            } else {
                0
            };
            crate::pool::order_deployments(
                req.strategy,
                &elig_weights,
                &elig_metrics,
                rr_start,
                &mut self.rng,
            )
            .into_iter()
            .map(|pos| eligible[pos])
            .collect()
        };

        for dep_idx in ordered_indexes {
            let dep = &req.deployments[dep_idx];
            let dep_body = (req.build_body)(dep);
            // ADR-0008 context guard (7b: effective limit = minimum
            // of the chain's knobs): rough estimate (chars/4) of the
            // final upstream body — already compacted by build_body
            // when the alias enables auto-compact. Exceeding it
            // rejects immediately; operator policy, not a fallback.
            if let Some(limit) = dep.alias_overrides.effective_context_limit {
                let chars = dep_body.to_string().chars().count() as u64;
                let estimate = chars.div_ceil(4);
                if estimate > limit {
                    return json_error_with(
                        StatusCode::PAYLOAD_TOO_LARGE,
                        "context too large for deployment",
                        "invalid_request_error",
                        "context_too_large",
                        None,
                    );
                }
            }
            // ADR-0009: resolve this deployment's wire adapter once
            // per deployment. Streaming to an adapter that cannot
            // translate it yet is rejected before pool/upstream use.
            let provider = crate::provider::for_deployment(dep);
            if req.is_stream && !provider.supports_streaming() {
                return json_error_with(
                    StatusCode::BAD_REQUEST,
                    "streaming is not supported for this provider yet",
                    "invalid_request_error",
                    "streaming_not_supported",
                    Some("stream"),
                );
            }
            let dep_pool_id = dep.pool_id.clone();
            // response-cache: exact-match lookup before any attempt
            // against this deployment (non-streaming only).
            let cache_enabled = self.state.config.cfg.read().await.cache.enabled;
            let cache_key = if cache_enabled && !req.is_stream {
                Some(crate::cache::ResponseCache::key_for(
                    req.path, &dep.id, &dep_body,
                ))
            } else {
                None
            };
            if let Some(key) = &cache_key {
                if let Some(hit) = self
                    .state
                    .config
                    .response_cache
                    .get(key, std::time::Instant::now())
                {
                    // Record usage from the stored body (key_name is
                    // honestly "cache": no upstream key was consumed).
                    if let Ok(v) = serde_json::from_slice::<Value>(&hit.body) {
                        if let Some(u) = crate::prompt::extract_usage(&v) {
                            let (pricing_snap, rl_snap) = {
                                let cfg = self.state.config.cfg.read().await;
                                (
                                    cfg.pricing.clone(),
                                    cfg.rate_limit_for(&client_name_for_limit),
                                )
                            };
                            let log_ctx = UsageLogCtx {
                                model: req.client_alias.to_string(),
                                upstream_model: dep.upstream_model.clone(),
                                key_name: "cache".to_string(),
                                status: hit.status,
                                request_id: self.request_id.clone(),
                                client_name: client_name_for_limit.clone(),
                                limiter: self.state.config.rate_limiter.clone(),
                                rate_limit: rl_snap,
                                store: self.state.config.usage_store.clone(),
                                pricing: pricing_snap,
                                telemetry: self.state.config.telemetry_queue.clone(),
                            };
                            log_ctx.record(u, false);
                        }
                    }
                    let mut resp = build_response(
                        StatusCode::from_u16(hit.status)
                            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                        hit.headers.clone(),
                        Body::from(hit.body.clone()),
                    );
                    if let Ok(hv) = axum::http::HeaderValue::from_str("HIT") {
                        resp.headers_mut().insert("x-cache", hv);
                    }
                    return with_rate_headers(resp, &rate_headers);
                }
            }
            let dep_budget = dep
                .max_attempts
                .map(|n| n.max(1) as usize)
                .unwrap_or(max_attempts);
            let mut dep_attempts = 0usize;
            loop {
                let Some(sel) = self
                    .state
                    .config
                    .pool
                    .select_in(&dep_pool_id, &mut self.rng)
                else {
                    // No key available in this deployment right now:
                    // move to the next deployment (or finish below).
                    break;
                };
                attempts += 1;
                dep_attempts += 1;
                let hash = sel.hash.clone();
                // selection-metrics (6b): this attempt counts as
                // in-flight for its deployment from now until the
                // guard finishes (non-stream: at outcome report;
                // stream: at relay end — the guard travels there).
                let attempt_guard = self.state.config.pool.begin_attempt(&dep_pool_id);

                let outcome = self
                    .forward(
                        ForwardCtx {
                            body: &dep_body,
                            is_stream: req.is_stream,
                            client_alias: req.client_alias,
                            timing: req.timing,
                            request_id: &self.request_id,
                            path: req.path,
                            client_name: self
                                .identity
                                .as_ref()
                                .map(|i| i.name.clone())
                                .unwrap_or_default(),
                            request_timeout_secs: dep.request_timeout_secs,
                            provider: crate::provider::for_deployment(dep),
                            dep,
                            native_messages: req.native_messages,
                            attempt_guard: Some(attempt_guard),
                        },
                        sel,
                        &mut last_fail,
                    )
                    .await;

                match outcome {
                    ForwardResult::Success(resp) => {
                        self.state.config.pool.report_in(
                            &dep_pool_id,
                            &hash,
                            Outcome::Success,
                            timing.max_cooldown,
                            dep.circuit,
                        );
                        // response-cache: store a copy of successful
                        // non-streaming responses for exact repeats.
                        // semantic-cache (7c): same bytes also feed the
                        // per-client semantic partition when a query
                        // vector was computed for this request.
                        if let Some(ctx) = req.semantic_store.as_ref().filter(|_| !req.is_stream) {
                            let status = resp.status();
                            let headers: Vec<(String, axum::http::HeaderValue)> = resp
                                .headers()
                                .iter()
                                .map(|(k, v)| (k.as_str().to_string(), v.clone()))
                                .collect();
                            let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
                                .await
                                .unwrap_or_default();
                            self.state.config.semantic_cache.put(
                                &ctx.partition,
                                ctx.vector.clone(),
                                crate::cache::CachedResponse {
                                    status: status.as_u16(),
                                    headers: headers.clone(),
                                    body: bytes.to_vec(),
                                    stored_at: std::time::Instant::now(),
                                },
                                ctx.ttl,
                            );
                            let mut rebuilt = build_response(status, headers, Body::from(bytes));
                            if cache_enabled {
                                if let Ok(hv) = axum::http::HeaderValue::from_str("MISS") {
                                    rebuilt.headers_mut().insert("x-cache", hv);
                                }
                            }
                            return with_rate_headers(rebuilt, &rate_headers);
                        }
                        if let Some(key) = &cache_key {
                            let status = resp.status();
                            let headers: Vec<(String, axum::http::HeaderValue)> = resp
                                .headers()
                                .iter()
                                .map(|(k, v)| (k.as_str().to_string(), v.clone()))
                                .collect();
                            let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
                                .await
                                .unwrap_or_default();
                            self.state.config.response_cache.put(
                                key.clone(),
                                crate::cache::CachedResponse {
                                    status: status.as_u16(),
                                    headers: headers.clone(),
                                    body: bytes.to_vec(),
                                    stored_at: std::time::Instant::now(),
                                },
                            );
                            let mut rebuilt = build_response(status, headers, Body::from(bytes));
                            if let Ok(hv) = axum::http::HeaderValue::from_str("MISS") {
                                rebuilt.headers_mut().insert("x-cache", hv);
                            }
                            return with_rate_headers(rebuilt, &rate_headers);
                        }
                        if cache_enabled {
                            let mut resp = resp;
                            if let Ok(hv) = axum::http::HeaderValue::from_str("MISS") {
                                resp.headers_mut().insert("x-cache", hv);
                            }
                            return with_rate_headers(resp, &rate_headers);
                        }
                        return with_rate_headers(resp, &rate_headers);
                    }
                    ForwardResult::RateLimited { retry_after } => {
                        self.state.config.pool.report_in(
                            &dep_pool_id,
                            &hash,
                            Outcome::RateLimited { retry_after },
                            timing.max_cooldown,
                            dep.circuit,
                        );
                    }
                    ForwardResult::AuthFailed => {
                        self.state.config.pool.report_in(
                            &dep_pool_id,
                            &hash,
                            Outcome::AuthFailed,
                            timing.max_cooldown,
                            dep.circuit,
                        );
                        saw_auth_fail = true;
                    }
                    ForwardResult::Retryable => {
                        // Transport/5xx failure: counts toward the
                        // deployment breaker (but never punishes the
                        // key itself — no Outcome variant for it, so we
                        // record via a dedicated failure path below).
                        self.state
                            .config
                            .pool
                            .record_deployment_failure(&dep_pool_id, dep.circuit);
                    }
                    ForwardResult::FailFast(resp) => {
                        self.state.config.pool.report_in(
                            &dep_pool_id,
                            &hash,
                            Outcome::Success,
                            timing.max_cooldown,
                            dep.circuit,
                        );
                        return with_rate_headers(resp, &rate_headers);
                    }
                }

                if dep_attempts >= dep_budget {
                    break;
                }

                // Inter-attempt backoff (full jitter) before the next
                // attempt starts. Never reached after Success/FailFast
                // (returned above). The next iteration may stay in this
                // deployment or, when its pool is exhausted, fall
                // through to the next deployment â€” the delay applies
                // either way when another attempt will run.
                {
                    use rand::Rng;
                    let cap =
                        backoff_cap_ms(attempts, timing.backoff_base_ms, timing.backoff_max_ms);
                    let delay_ms = if cap == 0 {
                        0
                    } else {
                        self.rng.gen_range(0..=cap)
                    };
                    if delay_ms > 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                    }
                }
            }
        }

        if let Some(last) = last_fail.take() {
            return last;
        }
        if saw_auth_fail {
            json_error_with(
                StatusCode::UNAUTHORIZED,
                "all keys failed auth",
                "server_error",
                "upstream_auth_failed",
                None,
            )
        } else {
            json_error_with(
                StatusCode::SERVICE_UNAVAILABLE,
                "no healthy key available",
                "server_error",
                "no_healthy_key_available",
                None,
            )
        }
    }

    async fn forward(
        &self,
        mut ctx: ForwardCtx<'_>,
        sel: SelectedKey,
        last_fail: &mut Option<Response>,
    ) -> ForwardResult {
        // selection-metrics (6b): the attempt guard lives here for
        // the synchronous paths. `finish_guard` samples latency at
        // every concrete outcome; the stream success path instead
        // hands the guard to the relay (it finishes at stream end).
        // Sentinel rejections (key malformed / unsupported content)
        // never contacted upstream — they drop the guard without a
        // latency sample (RAII), which is the honest signal.
        // ADR-0009: the deployment's provider adapter owns URL,
        // auth headers (skema khas provider), and body translation.
        // `ctx.base_url` remains the OpenAI-passthrough fallback path
        // used inside the adapter; for translated deployments the
        // adapter's URL is authoritative.
        let built = if ctx.native_messages {
            crate::provider::anthropic::build_native_request(
                ctx.dep,
                ctx.body,
                &sel.state.key,
                ctx.request_id,
            )
        } else {
            ctx.provider
                .build_request(ctx.dep, ctx.path, ctx.body, &sel.state.key, ctx.request_id)
        };
        // bedrock-adapter: a pool key that is not in
        // `accessKeyId:secretAccessKey` form can never be signed —
        // operator configuration error, surfaced as 503 before
        // upstream (never retried, never sent).
        if built
            .body
            .get(crate::provider::bedrock::INVALID_UPSTREAM_KEY_KEY)
            .is_some()
        {
            return ForwardResult::FailFast(json_error_with(
                StatusCode::SERVICE_UNAVAILABLE,
                "upstream key malformed for this provider",
                "server_error",
                "upstream_key_malformed",
                Some("provider"),
            ));
        }
        if built
            .body
            .get(crate::provider::anthropic::UNSUPPORTED_CONTENT_KEY)
            .is_some()
        {
            return ForwardResult::FailFast(json_error_with(
                StatusCode::BAD_REQUEST,
                "unsupported content for this provider",
                "invalid_request_error",
                "unsupported_content",
                Some("messages"),
            ));
        }
        let url = built.url.clone();
        // reload-client change: per-attempt snapshot of the active
        // client, so a hot reload never disturbs an in-flight attempt.
        let http_client = self.state.config.client().await;
        let mut request = http_client.post(&url);
        for (name, value) in &built.headers {
            request = request.header(name.as_str(), value.as_str());
        }
        request = request.json(&built.body);
        // deployment-resilience: per-deployment request timeout
        // override (per-request; connection setup stays client-level).
        if let Some(secs) = ctx.request_timeout_secs {
            request = request.timeout(std::time::Duration::from_secs(secs.max(1)));
        }
        let resp = match request.send().await {
            Ok(r) => r,
            Err(e) => {
                warn!("upstream request failed for {}: {}", sel.state.name, e);
                *last_fail = Some(json_error_with(
                    StatusCode::BAD_GATEWAY,
                    "upstream unreachable",
                    "server_error",
                    "upstream_unreachable",
                    None,
                ));
                if let Some(guard) = ctx.attempt_guard.take() {
                    guard.finish();
                }
                return ForwardResult::Retryable;
            }
        };

        let status = resp.status();
        match status.as_u16() {
            200..=299 => {
                // usage-basic: log context for the completed request.
                let upstream_model = ctx
                    .body
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let log_ctx = UsageLogCtx {
                    model: ctx.client_alias.to_string(),
                    upstream_model,
                    key_name: sel.state.name.clone(),
                    status: status.as_u16(),
                    request_id: ctx.request_id.to_string(),
                    client_name: ctx.client_name.clone(),
                    limiter: self.state.config.rate_limiter.clone(),
                    rate_limit: self
                        .state
                        .config
                        .cfg
                        .read()
                        .await
                        .rate_limit_for(&ctx.client_name),
                    store: self.state.config.usage_store.clone(),
                    pricing: self.state.config.cfg.read().await.pricing.clone(),
                    telemetry: self.state.config.telemetry_queue.clone(),
                };
                if ctx.is_stream {
                    // 5b: Anthropic deployments translate Messages events
                    // into OpenAI chunks inside the relay; the native
                    // surface stays byte-verbatim; everything else is the
                    // pre-existing OpenAI passthrough.
                    let stream_mode = if ctx.native_messages {
                        SseMode::Verbatim
                    } else if let Some(translator) = ctx.provider.framed_translator() {
                        SseMode::Framed(translator)
                    } else if let Some(translator) = ctx.provider.stream_translator() {
                        SseMode::Translated(translator)
                    } else {
                        SseMode::Passthrough
                    };
                    ForwardResult::Success(
                        self.relay_stream(
                            resp,
                            RelayStreamCtx {
                                client_alias: ctx.client_alias,
                                heartbeat: ctx.timing.heartbeat,
                                timeouts: ctx.timing.stream_timeouts,
                                log_ctx,
                                mode: stream_mode,
                                attempt_guard: ctx.attempt_guard.take(),
                            },
                        )
                        .await,
                    )
                } else if ctx.native_messages {
                    // Native non-streaming surface: relay the upstream
                    // body verbatim (no translation, no model rewrite —
                    // the client speaks Messages and gets Messages back).
                    // Native streaming takes the branch above (verbatim
                    // SSE mode).
                    let result = self.relay_json_verbatim(resp, log_ctx).await;
                    if let Some(guard) = ctx.attempt_guard.take() {
                        guard.finish();
                    }
                    ForwardResult::Success(result)
                } else {
                    let result = self
                        .relay_json_translated(resp, ctx.client_alias, log_ctx, &*ctx.provider)
                        .await;
                    if let Some(guard) = ctx.attempt_guard.take() {
                        guard.finish();
                    }
                    ForwardResult::Success(result)
                }
            }
            429 => {
                let retry_after = parse_retry_after(resp.headers());
                *last_fail = Some(passthrough_error(status, resp).await);
                if let Some(guard) = ctx.attempt_guard.take() {
                    guard.finish();
                }
                ForwardResult::RateLimited { retry_after }
            }
            401..=403 => {
                *last_fail = Some(passthrough_error(status, resp).await);
                if let Some(guard) = ctx.attempt_guard.take() {
                    guard.finish();
                }
                ForwardResult::AuthFailed
            }
            400 | 404 | 422 => {
                let result = passthrough_error(status, resp).await;
                if let Some(guard) = ctx.attempt_guard.take() {
                    guard.finish();
                }
                ForwardResult::FailFast(result)
            }
            _ => {
                *last_fail = Some(passthrough_error(status, resp).await);
                if let Some(guard) = ctx.attempt_guard.take() {
                    guard.finish();
                }
                ForwardResult::Retryable
            }
        }
    }

    /// Verbatim relay for the native Anthropic surface: usage is still
    /// recorded (Messages usage shape is understood by extract_usage),
    /// but the body reaches the client byte-for-byte.
    async fn relay_json_verbatim(&self, resp: reqwest::Response, log_ctx: UsageLogCtx) -> Response {
        let status = resp.status();
        let headers = preserve_headers(resp.headers());
        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(_) => return json_error(status, "failed to read upstream body"),
        };
        if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
            if let Some(usage) = crate::prompt::extract_usage(&v) {
                log_ctx.record(usage, false);
            }
        }
        build_response(status, headers, Body::from(bytes.to_vec()))
    }

    async fn relay_json_translated(
        &self,
        resp: reqwest::Response,
        client_alias: &str,
        log_ctx: UsageLogCtx,
        provider: &dyn crate::provider::Provider,
    ) -> Response {
        let status = resp.status();
        let headers = preserve_headers(resp.headers());
        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(_) => return json_error(status, "failed to read upstream body"),
        };
        let mut out = bytes.to_vec();
        if let Ok(parsed) = serde_json::from_slice::<Value>(&bytes) {
            // ADR-0009: translate foreign dialects back to the OpenAI
            // surface BEFORE usage extraction / model rewrite, so all
            // downstream machinery sees one shape. Passthrough is a
            // clone, hence behavior-identical for OpenAI deployments.
            let mut v = provider.translate_response(&parsed);
            // usage-basic: record token counts (never the body itself).
            if let Some(usage) = crate::prompt::extract_usage(&v) {
                log_ctx.record(usage, false);
            }
            if let Some(obj) = v.as_object_mut() {
                obj.insert("model".into(), json!(client_alias));
            }
            out = serde_json::to_vec(&v).unwrap_or(bytes.to_vec());
        }
        build_response(status, headers, Body::from(out))
    }

    async fn relay_stream(&self, resp: reqwest::Response, ctx: RelayStreamCtx<'_>) -> Response {
        let RelayStreamCtx {
            client_alias,
            heartbeat,
            timeouts,
            log_ctx,
            mode,
            attempt_guard,
        } = ctx;
        let status = resp.status();
        let mut headers = preserve_headers(resp.headers());
        headers.push((
            "content-type".to_string(),
            axum::http::HeaderValue::from_static("text/event-stream"),
        ));
        // streaming-hardening: tell intermediaries (nginx) not to buffer.
        headers.push((
            "x-accel-buffering".to_string(),
            axum::http::HeaderValue::from_static("no"),
        ));
        let alias = client_alias.to_string();
        // usage-basic: the callback fires once, at normal stream end,
        // with the last usage seen; it captures only log-safe context.
        let on_usage = move |usage: crate::prompt::Usage| {
            log_ctx.record(usage, true);
        };
        let body = Body::from_stream(
            rewrite_sse(
                resp.bytes_stream(),
                RelayParams {
                    alias,
                    heartbeat,
                    timeouts,
                    on_usage,
                    mode,
                    attempt_guard,
                },
            )
            .await,
        );
        build_response(status, headers, body)
    }

    /// POST /v1/embeddings (Tahap 2): same auth, alias, pool, and relay
    /// as chat â€” but no prompt injection and no streaming. The only
    /// endpoint-specific validation is the presence of `input`.
    async fn embeddings(mut self, req: axum::extract::Request) -> Response {
        if let Some(denied) = self.require_auth() {
            return denied;
        }

        let (_base_url, max_retries, body_limit, timing) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.upstream.base_url.clone(),
                cfg.upstream.max_retries as usize,
                cfg.server.body_limit_mb.saturating_mul(1024 * 1024),
                ForwardTiming {
                    max_cooldown: std::time::Duration::from_secs(cfg.upstream.max_cooldown_secs),
                    backoff_base_ms: cfg.upstream.retry_backoff_base_ms,
                    backoff_max_ms: cfg.upstream.retry_backoff_max_ms,
                    heartbeat: std::time::Duration::from_secs(
                        cfg.upstream.stream_heartbeat_secs.max(1),
                    ),
                    stream_timeouts: StreamTimeouts::from_config(&cfg.upstream),
                },
            )
        };

        let (_, body) = req.into_parts();
        let raw = match axum::body::to_bytes(body, body_limit).await {
            Ok(b) => b,
            Err(_) => {
                return json_error_with(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "body too large",
                    "invalid_request_error",
                    "payload_too_large",
                    None,
                )
            }
        };
        let parsed: Value = match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(_) => {
                return json_error_with(
                    StatusCode::BAD_REQUEST,
                    "invalid JSON body",
                    "invalid_request_error",
                    "invalid_json",
                    None,
                )
            }
        };
        if !crate::prompt::has_text_input(&parsed, "input") {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "input array required",
                "invalid_request_error",
                "missing_input",
                Some("input"),
            );
        }

        let client_alias = parsed
            .get("model")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_default();
        if let Some(denied) = self.require_model_allowed(Some(&client_alias)) {
            return denied;
        }

        // Alias resolution only â€” no injection for embeddings.
        let (deployments, strategy) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.deployments_for(&client_alias),
                cfg.strategy_for(&client_alias),
            )
        };
        let Some(deployments) = deployments else {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "unknown model alias",
                "invalid_request_error",
                "unknown_model_alias",
                Some("model"),
            );
        };

        self.run_attempts(RunAttempts {
            deployments: &deployments,
            build_body: &|dep| {
                let mut body = parsed.clone();
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("model".into(), json!(dep.upstream_model.clone()));
                }
                body
            },
            is_stream: false,
            client_alias: &client_alias,
            timing,
            max_retries,
            path: "embeddings",
            strategy,
            native_messages: false,
            semantic_store: None,
        })
        .await
    }

    /// POST /v1/completions (legacy, Tahap 2): same machinery as chat
    /// (including SSE streaming and usage), validating `prompt`
    /// instead of `messages`, and never prompt-injected.
    async fn completions(mut self, req: axum::extract::Request) -> Response {
        if let Some(denied) = self.require_auth() {
            return denied;
        }

        let (_base_url, max_retries, body_limit, timing) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.upstream.base_url.clone(),
                cfg.upstream.max_retries as usize,
                cfg.server.body_limit_mb.saturating_mul(1024 * 1024),
                ForwardTiming {
                    max_cooldown: std::time::Duration::from_secs(cfg.upstream.max_cooldown_secs),
                    backoff_base_ms: cfg.upstream.retry_backoff_base_ms,
                    backoff_max_ms: cfg.upstream.retry_backoff_max_ms,
                    heartbeat: std::time::Duration::from_secs(
                        cfg.upstream.stream_heartbeat_secs.max(1),
                    ),
                    stream_timeouts: StreamTimeouts::from_config(&cfg.upstream),
                },
            )
        };

        let (_, body) = req.into_parts();
        let raw = match axum::body::to_bytes(body, body_limit).await {
            Ok(b) => b,
            Err(_) => {
                return json_error_with(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "body too large",
                    "invalid_request_error",
                    "payload_too_large",
                    None,
                )
            }
        };
        let parsed: Value = match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(_) => {
                return json_error_with(
                    StatusCode::BAD_REQUEST,
                    "invalid JSON body",
                    "invalid_request_error",
                    "invalid_json",
                    None,
                )
            }
        };
        if !crate::prompt::has_completion_prompt(&parsed) {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "prompt required",
                "invalid_request_error",
                "missing_prompt",
                Some("prompt"),
            );
        }
        let is_stream = parsed
            .get("stream")
            .and_then(|s| s.as_bool())
            .unwrap_or(false);
        let client_alias = parsed
            .get("model")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_default();
        if let Some(denied) = self.require_model_allowed(Some(&client_alias)) {
            return denied;
        }

        let (deployments, strategy) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.deployments_for(&client_alias),
                cfg.strategy_for(&client_alias),
            )
        };
        let Some(deployments) = deployments else {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "unknown model alias",
                "invalid_request_error",
                "unknown_model_alias",
                Some("model"),
            );
        };

        self.run_attempts(RunAttempts {
            deployments: &deployments,
            build_body: &|dep| {
                let mut body = parsed.clone();
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("model".into(), json!(dep.upstream_model.clone()));
                }
                crate::prompt::ensure_include_usage(&mut body, is_stream);
                body
            },
            is_stream,
            client_alias: &client_alias,
            timing,
            max_retries,
            path: "completions",
            strategy,
            native_messages: false,
            semantic_store: None,
        })
        .await
    }

    /// POST /v1/responses (Tahap 2): same machinery as completions,
    /// validating presence of `input`; `instructions` and everything
    /// else pass through verbatim â€” never prompt-injected.
    async fn responses(mut self, req: axum::extract::Request) -> Response {
        if let Some(denied) = self.require_auth() {
            return denied;
        }

        let (_base_url, max_retries, body_limit, timing) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.upstream.base_url.clone(),
                cfg.upstream.max_retries as usize,
                cfg.server.body_limit_mb.saturating_mul(1024 * 1024),
                ForwardTiming {
                    max_cooldown: std::time::Duration::from_secs(cfg.upstream.max_cooldown_secs),
                    backoff_base_ms: cfg.upstream.retry_backoff_base_ms,
                    backoff_max_ms: cfg.upstream.retry_backoff_max_ms,
                    heartbeat: std::time::Duration::from_secs(
                        cfg.upstream.stream_heartbeat_secs.max(1),
                    ),
                    stream_timeouts: StreamTimeouts::from_config(&cfg.upstream),
                },
            )
        };

        let (_, body) = req.into_parts();
        let raw = match axum::body::to_bytes(body, body_limit).await {
            Ok(b) => b,
            Err(_) => {
                return json_error_with(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "body too large",
                    "invalid_request_error",
                    "payload_too_large",
                    None,
                )
            }
        };
        let parsed: Value = match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(_) => {
                return json_error_with(
                    StatusCode::BAD_REQUEST,
                    "invalid JSON body",
                    "invalid_request_error",
                    "invalid_json",
                    None,
                )
            }
        };
        // Presence plus basic shape: string | array of items | object
        // are all valid upstream; null/empty are not (see helper).
        if !crate::prompt::has_responses_input(&parsed) {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "input required",
                "invalid_request_error",
                "missing_input",
                Some("input"),
            );
        }
        let is_stream = parsed
            .get("stream")
            .and_then(|s| s.as_bool())
            .unwrap_or(false);
        let client_alias = parsed
            .get("model")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_default();
        if let Some(denied) = self.require_model_allowed(Some(&client_alias)) {
            return denied;
        }

        let (deployments, strategy) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.deployments_for(&client_alias),
                cfg.strategy_for(&client_alias),
            )
        };
        let Some(deployments) = deployments else {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "unknown model alias",
                "invalid_request_error",
                "unknown_model_alias",
                Some("model"),
            );
        };

        self.run_attempts(RunAttempts {
            deployments: &deployments,
            build_body: &|dep| {
                let mut body = parsed.clone();
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("model".into(), json!(dep.upstream_model.clone()));
                }
                crate::prompt::ensure_include_usage(&mut body, is_stream);
                body
            },
            is_stream,
            client_alias: &client_alias,
            timing,
            max_retries,
            path: "responses",
            strategy,
            native_messages: false,
            semantic_store: None,
        })
        .await
    }

    /// POST /v1/moderations (Tahap 2): JSON passthrough with the same
    /// auth/pool machinery. Unlike the other endpoints, `model` is
    /// optional in this dialect: it is alias-resolved only when the
    /// client sent one; absent stays absent (upstream default applies).
    async fn moderations(mut self, req: axum::extract::Request) -> Response {
        if let Some(denied) = self.require_auth() {
            return denied;
        }

        let (base_url, max_retries, body_limit, timing) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.upstream.base_url.clone(),
                cfg.upstream.max_retries as usize,
                cfg.server.body_limit_mb.saturating_mul(1024 * 1024),
                ForwardTiming {
                    max_cooldown: std::time::Duration::from_secs(cfg.upstream.max_cooldown_secs),
                    backoff_base_ms: cfg.upstream.retry_backoff_base_ms,
                    backoff_max_ms: cfg.upstream.retry_backoff_max_ms,
                    heartbeat: std::time::Duration::from_secs(
                        cfg.upstream.stream_heartbeat_secs.max(1),
                    ),
                    stream_timeouts: StreamTimeouts::from_config(&cfg.upstream),
                },
            )
        };

        let (_, body) = req.into_parts();
        let raw = match axum::body::to_bytes(body, body_limit).await {
            Ok(b) => b,
            Err(_) => {
                return json_error_with(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "body too large",
                    "invalid_request_error",
                    "payload_too_large",
                    None,
                )
            }
        };
        let parsed: Value = match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(_) => {
                return json_error_with(
                    StatusCode::BAD_REQUEST,
                    "invalid JSON body",
                    "invalid_request_error",
                    "invalid_json",
                    None,
                )
            }
        };
        if !crate::prompt::has_text_input(&parsed, "input") {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "input required",
                "invalid_request_error",
                "missing_input",
                Some("input"),
            );
        }

        // `model` absent stays absent; an explicitly EMPTY model string
        // is a client error, not a silent pass-through.
        let client_model_field = parsed.get("model");
        let client_alias = client_model_field
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_default();
        if client_model_field.is_some() && client_alias.is_empty() {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "unknown model alias",
                "invalid_request_error",
                "unknown_model_alias",
                Some("model"),
            );
        }

        // With a model: allowlist applies; without one it does not.
        if !client_alias.is_empty() {
            if let Some(denied) = self.require_model_allowed(Some(&client_alias)) {
                return denied;
            }
        }

        // With a model: resolve deployments (unknown â†’ 400). Without
        // one: a single anonymous deployment over the global upstream
        // and global pool, body forwarded model-less.
        let mut strategy = crate::config::SelectionStrategy::Weighted;
        let deployments = if client_alias.is_empty() {
            vec![crate::config::ResolvedDeployment {
                id: crate::config::IMPLICIT_DEPLOYMENT_ID.to_string(),
                name: String::new(),
                base_url: base_url.clone(),
                upstream_model: String::new(),
                weight: 1,
                provider: None,
                api_version: None,
                deployment_name: None,
                region: None,
                session_token: None,
                uses_global_pool: true,
                circuit: crate::config::CircuitConfig::default(),
                request_timeout_secs: None,
                max_attempts: None,
                max_concurrency: None,
                max_context_tokens: None,
                provider_profile: None,
                model_profile: None,
                context_window_tokens: None,
                max_output_tokens: None,
                pool_id: crate::config::IMPLICIT_DEPLOYMENT_ID.to_string(),
                alias_overrides: crate::config::AliasOverrides::default(),
            }]
        } else {
            let (resolved, resolved_strategy) = {
                let cfg = self.state.config.cfg.read().await;
                (
                    cfg.deployments_for(&client_alias),
                    cfg.strategy_for(&client_alias),
                )
            };
            let Some(resolved) = resolved else {
                return json_error_with(
                    StatusCode::BAD_REQUEST,
                    "unknown model alias",
                    "invalid_request_error",
                    "unknown_model_alias",
                    Some("model"),
                );
            };
            strategy = resolved_strategy;
            resolved
        };

        self.run_attempts(RunAttempts {
            deployments: &deployments,
            build_body: &|dep| {
                let mut body = parsed.clone();
                if !dep.upstream_model.is_empty() {
                    if let Some(obj) = body.as_object_mut() {
                        obj.insert("model".into(), json!(dep.upstream_model.clone()));
                    }
                }
                body
            },
            is_stream: false,
            client_alias: &client_alias,
            timing,
            max_retries,
            path: "moderations",
            strategy,
            native_messages: false,
            semantic_store: None,
        })
        .await
    }

    /// POST /v1/messages (native Anthropic surface, ADR-0009):
    /// the body is already Messages-shaped, so it is forwarded with
    /// Anthropic auth to an anthropic deployment — no translation.
    /// `model` is required and must resolve as a gateway alias to a
    /// deployment whose provider is anthropic. Streaming (5b) is
    /// relayed verbatim: the client already speaks Messages SSE.
    async fn messages_native(mut self, req: axum::extract::Request) -> Response {
        if let Some(denied) = self.require_auth() {
            return denied;
        }

        let (max_retries, body_limit, timing) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.upstream.max_retries as usize,
                cfg.server.body_limit_mb.saturating_mul(1024 * 1024),
                ForwardTiming {
                    max_cooldown: std::time::Duration::from_secs(cfg.upstream.max_cooldown_secs),
                    backoff_base_ms: cfg.upstream.retry_backoff_base_ms,
                    backoff_max_ms: cfg.upstream.retry_backoff_max_ms,
                    heartbeat: std::time::Duration::from_secs(
                        cfg.upstream.stream_heartbeat_secs.max(1),
                    ),
                    stream_timeouts: StreamTimeouts::from_config(&cfg.upstream),
                },
            )
        };

        let (_, body) = req.into_parts();
        let raw = match axum::body::to_bytes(body, body_limit).await {
            Ok(b) => b,
            Err(_) => {
                return json_error_with(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "body too large",
                    "invalid_request_error",
                    "payload_too_large",
                    None,
                )
            }
        };
        let parsed: Value = match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(_) => {
                return json_error_with(
                    StatusCode::BAD_REQUEST,
                    "invalid JSON body",
                    "invalid_request_error",
                    "invalid_json",
                    None,
                )
            }
        };
        let client_alias = parsed
            .get("model")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_default();
        if client_alias.is_empty() {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "unknown model alias",
                "invalid_request_error",
                "unknown_model_alias",
                Some("model"),
            );
        }
        if let Some(denied) = self.require_model_allowed(Some(&client_alias)) {
            return denied;
        }
        let is_stream = parsed
            .get("stream")
            .and_then(|s| s.as_bool())
            .unwrap_or(false);

        let (deployments, strategy) = {
            let cfg = self.state.config.cfg.read().await;
            (
                cfg.deployments_for(&client_alias),
                cfg.strategy_for(&client_alias),
            )
        };
        let Some(deployments) = deployments else {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "unknown model alias",
                "invalid_request_error",
                "unknown_model_alias",
                Some("model"),
            );
        };
        // Only anthropic deployments can serve the native surface;
        // anything else would receive a Messages body it cannot parse.
        let deployments: Vec<crate::config::ResolvedDeployment> = deployments
            .into_iter()
            .filter(|d| d.provider.as_deref() == Some("anthropic"))
            .collect();
        if deployments.is_empty() {
            return json_error_with(
                StatusCode::BAD_REQUEST,
                "unknown model alias",
                "invalid_request_error",
                "unknown_model_alias",
                Some("model"),
            );
        }

        self.run_attempts(RunAttempts {
            deployments: &deployments,
            build_body: &|dep| {
                let mut body = parsed.clone();
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("model".into(), json!(dep.upstream_model.clone()));
                }
                body
            },
            is_stream,
            client_alias: &client_alias,
            timing,
            max_retries,
            path: "messages",
            strategy,
            native_messages: true,
            semantic_store: None,
        })
        .await
    }

    async fn models_list(&self, _req: axum::extract::Request) -> Response {
        if let Some(denied) = self.require_auth() {
            return denied;
        }
        let cfg = self.state.config.cfg.read().await;
        let data: Vec<Value> = cfg
            .models
            .aliases
            .keys()
            .filter(|a| {
                // virtual-keys: client identities only see models they
                // may use; the master key sees everything.
                match &self.identity {
                    Some(id) => id.allows_model(Some(a.as_str())),
                    None => false,
                }
            })
            .map(|a| {
                json!({
                    "id": a,
                    "object": "model",
                    "created": 0,
                    "owned_by": "gateway"
                })
            })
            .collect();
        axum::Json(json!({"object": "list", "data": data})).into_response()
    }
}

fn healthz() -> Response {
    (StatusCode::OK, "ok").into_response()
}

fn build_response(
    status: StatusCode,
    headers: Vec<(String, axum::http::HeaderValue)>,
    body: Body,
) -> Response {
    let mut builder = Response::builder().status(status);
    for (k, v) in headers {
        builder = builder.header(k, v);
    }
    builder
        .body(body)
        .unwrap_or_else(|_| json_error(status, "response build failed"))
}

/// Log-safe context for one completed request's usage record
/// (usage-basic change). Contains names only â€” never secrets or bodies.
/// Made `pub` for the realtime proxy (7d), which records session
/// usage through the same path; construction goes through
/// `for_session` so field privacy stays intact.
#[derive(Clone)]
pub struct UsageLogCtx {
    model: String,
    upstream_model: String,
    key_name: String,
    status: u16,
    request_id: String,
    client_name: String,
    /// For TPM deduction at record time (rate-limiting change).
    limiter: std::sync::Arc<crate::ratelimit::RateLimiter>,
    rate_limit: crate::config::RateLimitConfig,
    /// Usage store + pricing snapshot for cost accounting
    /// (usage-store-budget change).
    store: std::sync::Arc<crate::usage::UsageStore>,
    pricing: crate::config::PricingConfig,
    /// Telemetry queue for the generic webhook exporter
    /// (telemetry-webhook change); enqueue never blocks.
    telemetry: std::sync::Arc<crate::telemetry::TelemetryQueue>,
}

impl std::fmt::Debug for UsageLogCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsageLogCtx")
            .field("model", &self.model)
            .field("upstream_model", &self.upstream_model)
            .field("key_name", &self.key_name)
            .field("status", &self.status)
            .field("request_id", &self.request_id)
            .field("client_name", &self.client_name)
            .finish_non_exhaustive()
    }
}

impl UsageLogCtx {
    /// Build a record context for a long-lived session surface
    /// outside the attempt loop (realtime, 7d): snapshots are read
    /// from the live config by the caller at session start.
    pub fn for_session(
        state: &crate::state::SharedState,
        model: String,
        upstream_model: String,
        key_name: String,
        client_name: String,
        request_id: String,
    ) -> Self {
        // Snapshots are filled by the async caller via
        // `with_snapshots`; defaults here keep this sync.
        let _ = state;
        Self {
            model,
            upstream_model,
            key_name,
            status: 200,
            request_id,
            client_name,
            limiter: state.config.rate_limiter.clone(),
            rate_limit: crate::config::RateLimitConfig::default(),
            store: state.config.usage_store.clone(),
            pricing: crate::config::PricingConfig::new(),
            telemetry: state.config.telemetry_queue.clone(),
        }
    }

    /// Attach pricing/rate-limit snapshots (async config read done
    /// by the caller at session start).
    pub fn with_snapshots(
        mut self,
        pricing: crate::config::PricingConfig,
        rate_limit: crate::config::RateLimitConfig,
    ) -> Self {
        self.pricing = pricing;
        self.rate_limit = rate_limit;
        self
    }

    pub fn record(&self, usage: crate::prompt::Usage, stream: bool) {
        // rate-limiting: tokens are deducted exactly when usage is
        // recorded, so TPM tracks real consumption, not estimates.
        if let Some(total) = usage.total() {
            self.limiter.deduct_tokens(
                &self.client_name,
                &self.rate_limit,
                total,
                std::time::Instant::now(),
            );
        }
        // usage-store-budget: persist aggregate + computed cost.
        let (cost_micro_usd, priced) =
            crate::usage::cost_for(&usage, &self.pricing, &self.upstream_model);
        let event = crate::usage::UsageEvent {
            client_name: self.client_name.clone(),
            alias: self.model.clone(),
            upstream_model: self.upstream_model.clone(),
            key_name: self.key_name.clone(),
            stream,
            prompt_tokens: usage.prompt_tokens,
            completion_tokens: usage.completion_tokens,
            total_tokens: usage.total(),
            cost_micro_usd,
            priced,
        };
        // telemetry-webhook: same event, fire-and-forget enqueue.
        self.telemetry.enqueue(event.clone());
        self.store.record(event);
        tracing::info!(
            request_id = %self.request_id,
            client_name = %self.client_name,
            model = %self.model,
            upstream_model = %self.upstream_model,
            key_name = %self.key_name,
            stream,
            status = self.status,
            prompt_tokens = usage.prompt_tokens,
            completion_tokens = usage.completion_tokens,
            total_tokens = usage.total(),
            "completion.usage"
        );
    }
}

/// How the SSE relay treats each `data:` payload (anthropic-streaming
/// change, 5b; generalized by gemini-adapter, 5d).
enum SseMode {
    /// OpenAI passthrough: rewrite `model`, forward everything else —
    /// the pre-5b behavior, unchanged.
    Passthrough,
    /// Native Messages surface: forward bytes exactly as received
    /// (usage is still extracted; no model rewrite, no dropping).
    Verbatim,
    /// Foreign dialect on the OpenAI surface (anthropic, gemini):
    /// translate events into OpenAI chunks; dropped events produce
    /// no line. The relay closes the stream with `[DONE]` itself
    /// (5d) unless the translator already emitted the sentinel.
    Translated(Box<dyn crate::provider::StreamTranslatorTrait>),
    /// Binary-framed dialect (bedrock, 6a): decode AWS event-stream
    /// frames from the byte stream and translate each frame. A
    /// translator error chunk (`{"error": …}`) is terminal: yielded
    /// once, then the relay stops without `[DONE]`.
    Framed(Box<dyn crate::provider::FramedTranslator>),
}

/// Inputs for `relay_stream` (grouped; clippy argument limit).
struct RelayStreamCtx<'a> {
    client_alias: &'a str,
    heartbeat: std::time::Duration,
    timeouts: StreamTimeouts,
    log_ctx: UsageLogCtx,
    mode: SseMode,
    attempt_guard: Option<crate::pool::AttemptGuard>,
}

/// Knobs for one relayed stream (grouped to keep `rewrite_sse`
/// under clippy's argument limit; fields mirror the old params).
struct RelayParams<F: Fn(crate::prompt::Usage) + Send + 'static> {
    alias: String,
    heartbeat: std::time::Duration,
    timeouts: StreamTimeouts,
    on_usage: F,
    mode: SseMode,
    attempt_guard: Option<crate::pool::AttemptGuard>,
}

async fn rewrite_sse(
    stream: impl futures_util::Stream<Item = Result<Bytes, reqwest::Error>>,
    params: RelayParams<impl Fn(crate::prompt::Usage) + Send + 'static>,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> {
    async_stream::stream! {
        // selection-metrics (6b): held for the whole stream; finished
        // exactly at normal completion (below), dropped otherwise.
        let mut attempt_guard = params.attempt_guard;
        // stream-timeouts (6c): TTFT is measured from relay start;
        // idle from the last upstream byte received.
        let relay_started = std::time::Instant::now();
        let mut last_byte_at: Option<std::time::Instant> = None;
        let RelayParams {
            alias,
            heartbeat,
            timeouts,
            on_usage,
            mode,
            ..
        } = params;
        let mut mode = mode;
        let mut carried: Vec<u8> = Vec::new();
        let mut stream = Box::pin(stream);
        // usage-basic: remember the last usage object seen; reported
        // once when the stream ends normally (never on error/disconnect).
        let mut last_usage: Option<crate::prompt::Usage> = None;
        let mut finished_normally = false;
        // 5d: in translated mode the relay owns the `[DONE]` terminator.
        // `sent_done` records that the terminator already went out (via
        // a translator sentinel), so the closer never doubles it.
        let mut sent_done = false;
        // 6a: framed mode keeps its own partial-frame decoder state
        // (bytes carried between upstream chunks are frame buffer,
        // not text lines). `terminated` stops the relay after a
        // translator terminal error chunk or a decode error.
        let mut framed_decoder = crate::provider::eventstream::Decoder::new();
        let mut terminated = false;
        loop {
            // streaming-hardening: bound each upstream wait by the
            // heartbeat interval. On timeout we emit an SSE comment
            // (`: ping`) â€” ignored by standard parsers â€” instead of
            // letting intermediaries idle-timeout the connection.
            // stream-timeouts (6c): the wait budget is the minimum of
            // the heartbeat interval and the active stream deadline
            // (TTFT before the first byte, idle after it). When the
            // deadline is what expires, the stream ends with the same
            // structured terminal error as a transport failure.
            let now = std::time::Instant::now();
            let mut budget = heartbeat;
            let mut deadline_hit: Option<&str> = None;
            if timeouts.any_enabled() {
                let remaining = |limit: std::time::Duration, since: std::time::Instant| {
                    limit.checked_sub(since.elapsed())
                };
                if last_byte_at.is_none() {
                    if let Some(ttft) = timeouts.ttft {
                        match remaining(ttft, relay_started) {
                            Some(left) if left < budget => {
                                budget = left;
                                deadline_hit = Some("ttft");
                            }
                            Some(_) => {}
                            None => deadline_hit = Some("ttft"),
                        }
                    }
                } else if let Some(idle) = timeouts.idle {
                    let since = last_byte_at.unwrap_or(relay_started);
                    match remaining(idle, since) {
                        Some(left) if left < budget => {
                            budget = left;
                            deadline_hit = Some("idle");
                        }
                        Some(_) => {}
                        None => deadline_hit = Some("idle"),
                    }
                }
            }
            if deadline_hit == Some("ttft") && budget.is_zero() {
                warn!("stream TTFT timeout before first byte");
                yield Ok(Bytes::from_static(
                    b"data: {\"error\":{\"message\":\"upstream stream interrupted\",\"type\":\"upstream_error\"}}\n\n",
                ));
                break;
            }
            if deadline_hit == Some("idle") && budget.is_zero() {
                warn!("stream idle timeout after last byte");
                yield Ok(Bytes::from_static(
                    b"data: {\"error\":{\"message\":\"upstream stream interrupted\",\"type\":\"upstream_error\"}}\n\n",
                ));
                break;
            }
            let _ = now;
            let chunk = match tokio::time::timeout(budget, stream.next()).await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => {
                    finished_normally = true;
                    break;
                }
                Err(_elapsed) => {
                    if deadline_hit.is_some() {
                        warn!(
                            "stream {} timeout: silent upstream",
                            deadline_hit.unwrap_or("?")
                        );
                        yield Ok(Bytes::from_static(
                            b"data: {\"error\":{\"message\":\"upstream stream interrupted\",\"type\":\"upstream_error\"}}\n\n",
                        ));
                        break;
                    }
                    yield Ok(Bytes::from_static(b": ping\n\n"));
                    continue;
                }
            };
            last_byte_at = Some(std::time::Instant::now());
            match chunk {
                Ok(bytes) => {
                    // 6a framed mode: bytes are frame fragments, not
                    // text lines — decode and translate per frame.
                    if matches!(mode, SseMode::Framed(_)) {
                        match framed_decoder.feed(&bytes) {
                            Ok(frames) => {
                                for frame in &frames {
                                    let SseMode::Framed(translator) = &mut mode else {
                                        unreachable!("guarded by matches! above")
                                    };
                                    match translator.translate(frame) {
                                        Some(Value::Null) => {
                                            sent_done = true;
                                            yield Ok(Bytes::from_static(b"data: [DONE]\n\n"));
                                        }
                                        Some(mut chunk_json) => {
                                            if let Some(u) =
                                                crate::prompt::extract_usage(&chunk_json)
                                            {
                                                last_usage = Some(u);
                                            }
                                            if chunk_json.get("model").is_some() {
                                                chunk_json["model"] = json!(alias);
                                            }
                                            if let Ok(replaced) =
                                                serde_json::to_vec(&chunk_json)
                                            {
                                                let mut b = b"data: ".to_vec();
                                                b.extend_from_slice(&replaced);
                                                b.extend_from_slice(b"\n\n");
                                                yield Ok(Bytes::from(b));
                                            }
                                            // Terminal error chunk from
                                            // the translator (upstream
                                            // exception): stop here,
                                            // no `[DONE]` follows.
                                            if chunk_json.get("error").is_some() {
                                                terminated = true;
                                                break;
                                            }
                                        }
                                        None => {}
                                    }
                                }
                            }
                            Err(decode_err) => {
                                warn!("upstream framed stream corrupt: {decode_err}");
                                yield Ok(Bytes::from_static(
                                    b"data: {\"error\":{\"message\":\"upstream stream interrupted\",\"type\":\"upstream_error\"}}\n\n",
                                ));
                                terminated = true;
                            }
                        }
                        if terminated {
                            break;
                        }
                        continue;
                    }
                    carried.extend_from_slice(&bytes);
                    let mut start = 0;
                    while let Some(pos) = carried[start..].iter().position(|&b| b == b'\n') {
                        let end = start + pos;
                        let mut line = carried[start..end].to_vec();
                        line.push(b'\n');
                        // Decide the outgoing bytes for this line. Most
                        // lines are yielded as-is; translator mode may
                        // replace a `data:` line with a translated chunk
                        // or drop it entirely (5b).
                        let mut out_line: Option<Vec<u8>> = Some(line.clone());
                        if line.starts_with(b"data:") {
                            let payload = &line[b"data:".len()..];
                            let trimmed = String::from_utf8_lossy(payload).trim().to_string();
                            match &mut mode {
                                SseMode::Translated(translator) => {
                                    if let Ok(v) = serde_json::from_str::<Value>(&trimmed) {
                                        // Usage is read from the native event
                                        // (input_tokens on message_start,
                                        // output_tokens on message_delta) and
                                        // from the translated chunk alike.
                                        if let Some(u) = crate::prompt::extract_usage(&v) {
                                            last_usage = Some(u);
                                        }
                                        match translator.translate(&v) {
                                            Some(Value::Null) => {
                                                // Translator's stream-end
                                                // sentinel (anthropic
                                                // message_stop). Relay the
                                                // terminator once and mark
                                                // it, so the closer at
                                                // normal end stays silent.
                                                sent_done = true;
                                                out_line =
                                                    Some(b"data: [DONE]\n\n".to_vec());
                                            }
                                            Some(mut chunk) => {
                                                if let Some(u) =
                                                    crate::prompt::extract_usage(&chunk)
                                                {
                                                    last_usage = Some(u);
                                                }
                                                if chunk.get("model").is_some() {
                                                    chunk["model"] = json!(alias);
                                                }
                                                out_line = serde_json::to_vec(&chunk).ok().map(
                                                    |replaced| {
                                                        let mut b = b"data: ".to_vec();
                                                        b.extend_from_slice(&replaced);
                                                        b.push(b'\n');
                                                        b
                                                    },
                                                );
                                            }
                                            // thinking/unknown events: no
                                            // OpenAI-surface chunk exists.
                                            None => out_line = None,
                                        }
                                    }
                                    // Unparseable payloads pass verbatim,
                                    // exactly as in passthrough mode.
                                }
                                // Framed mode returns earlier in the
                                // loop (bytes are frames, not lines);
                                // reaching here would be a relay bug.
                                SseMode::Framed(_) => unreachable!("framed handled above"),
                                SseMode::Verbatim => {
                                    if let Ok(v) = serde_json::from_str::<Value>(&trimmed) {
                                        if let Some(u) = crate::prompt::extract_usage(&v) {
                                            last_usage = Some(u);
                                        }
                                    }
                                }
                                SseMode::Passthrough => {
                                    if let Ok(mut v) = serde_json::from_str::<Value>(&trimmed) {
                                        if let Some(u) = crate::prompt::extract_usage(&v) {
                                            last_usage = Some(u);
                                        }
                                        // Rewrite the model identity wherever this
                                        // dialect carries it: top-level `model`
                                        // (chat/completions) and nested
                                        // `response.model` (Responses events).
                                        // Chunks carrying neither pass verbatim.
                                        let mut rewrote = false;
                                        if v.get("model").is_some() {
                                            v["model"] = json!(alias);
                                            rewrote = true;
                                        }
                                        if let Some(resp_obj) = v
                                            .pointer_mut("/response")
                                            .and_then(Value::as_object_mut)
                                        {
                                            if resp_obj.contains_key("model") {
                                                resp_obj.insert("model".into(), json!(alias));
                                                rewrote = true;
                                            }
                                        }
                                        if rewrote {
                                            if let Ok(replaced) = serde_json::to_vec(&v) {
                                                let mut replaced_line = format!(
                                                    "data: {}",
                                                    String::from_utf8_lossy(&replaced)
                                                )
                                                .into_bytes();
                                                replaced_line.push(b'\n');
                                                out_line = Some(replaced_line);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(out) = out_line {
                            yield Ok(Bytes::from(out));
                        }
                        start = end + 1;
                    }
                    carried.drain(..start);
                    if carried.len() > 1024 * 1024 {
                        yield Ok(Bytes::from(std::mem::take(&mut carried)));
                    }
                }
                Err(e) => {
                    // streaming-hardening: surface one structured terminal
                    // SSE error event instead of aborting the body with a
                    // bare transport error. No `[DONE]` follows â€” the
                    // response did not complete normally.
                    warn!("upstream stream interrupted mid-relay: {e}");
                    yield Ok(Bytes::from_static(
                        b"data: {\"error\":{\"message\":\"upstream stream interrupted\",\"type\":\"upstream_error\"}}\n\n",
                    ));
                    break;
                }
            }
        }
        // Normal end: flush any unterminated tail exactly as received
        // (an upstream event without trailing newline is still data).
        // Framed mode has no text tail — its partial frame state lives
        // in the decoder, validated by finish() below instead.
        if !carried.is_empty() && !matches!(mode, SseMode::Framed(_)) {
            yield Ok(Bytes::from(std::mem::take(&mut carried)));
        }
        // 6a: a truncated final frame means the stream did NOT
        // complete normally — downgrade it before usage/closer logic.
        if finished_normally && matches!(mode, SseMode::Framed(_)) {
            if let Err(e) = framed_decoder.finish() {
                warn!("framed stream ended mid-frame: {e}");
                finished_normally = false;
            }
        }
        // gemini-adapter (5d): a translated stream has no upstream
        // `[DONE]` of its own — the relay closes it exactly once on
        // normal completion (never after a mid-stream error above,
        // and never doubling a translator sentinel). Framed streams
        // close the same way (6a).
        if finished_normally
            && !sent_done
            && matches!(mode, SseMode::Translated(_) | SseMode::Framed(_))
        {
            yield Ok(Bytes::from_static(b"data: [DONE]\n\n"));
        }
        // usage-basic: exactly one record, only for normal completion.
        if finished_normally {
            if let Some(usage) = last_usage {
                on_usage(usage);
            }
            // selection-metrics (6b): latency sample at the same
            // honest endpoint as the usage record.
            if let Some(guard) = attempt_guard.take() {
                guard.finish();
            }
        }
    }
}

async fn passthrough_error(status: StatusCode, resp: reqwest::Response) -> Response {
    let headers = preserve_headers(resp.headers());
    let bytes = resp.bytes().await.unwrap_or_default();
    let body = if bytes.is_empty() {
        Body::from(json_error_body(status.as_u16()))
    } else {
        Body::from(bytes)
    };
    build_response(status, headers, body)
}

/// Build the full OpenAI-style error envelope (error-envelope change):
/// `{"error": {"message", "type", "code", "param"}}` with an explicit
/// `param: null` when no single field is at fault.
fn error_body(message: &str, ty: &str, code: &str, param: Option<&str>) -> Value {
    json!({
        "error": {
            "message": message,
            "type": ty,
            "code": code,
            "param": param,
        }
    })
}

/// Default (type, code) for a gateway-generated error by HTTP status,
/// used by call-sites without a more specific cause. Specific causes
/// pass their own mapping via `json_error_with`.
fn default_error_identity(status: StatusCode) -> (&'static str, &'static str) {
    match status {
        StatusCode::UNAUTHORIZED => ("invalid_request_error", "invalid_api_key"),
        StatusCode::PAYLOAD_TOO_LARGE => ("invalid_request_error", "payload_too_large"),
        StatusCode::NOT_FOUND => ("invalid_request_error", "route_not_found"),
        StatusCode::TOO_MANY_REQUESTS => ("rate_limit_error", "rate_limit_exceeded"),
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE => {
            ("server_error", "upstream_error")
        }
        _ => ("invalid_request_error", "invalid_request"),
    }
}

pub fn json_error_with(
    status: StatusCode,
    msg: &str,
    ty: &str,
    code: &str,
    param: Option<&str>,
) -> Response {
    (status, axum::Json(error_body(msg, ty, code, param))).into_response()
}

fn json_error(status: StatusCode, msg: &str) -> Response {
    let (ty, code) = default_error_identity(status);
    json_error_with(status, msg, ty, code, None)
}

fn json_error_body(status: u16) -> Vec<u8> {
    let code = match status {
        429 => "rate_limit_exceeded",
        401..=403 => "upstream_auth_failed",
        400 | 404 | 422 => "upstream_request_error",
        _ => "upstream_error",
    };
    serde_json::to_vec(&error_body(
        &format!("upstream returned {status}"),
        "upstream_error",
        code,
        None,
    ))
    .unwrap_or_default()
}

fn preserve_headers(headers: &HeaderMap) -> Vec<(String, axum::http::HeaderValue)> {
    headers
        .iter()
        .filter(|(k, v)| {
            k.as_str() != "transfer-encoding"
                && k.as_str() != "connection"
                && k.as_str() != "content-length"
                && v.to_str().map(|s| !s.is_empty()).unwrap_or(false)
        })
        .map(|(k, v)| (k.as_str().to_string(), v.clone()))
        .collect()
}

/// Build `x-ratelimit-*` headers from a snapshot (empty when the
/// identity has no limits configured).
fn rate_limit_headers(
    snap: &crate::ratelimit::RateSnapshot,
) -> Vec<(String, axum::http::HeaderValue)> {
    let mut out = Vec::new();
    let push = |out: &mut Vec<(String, axum::http::HeaderValue)>, k: &str, v: u64| {
        if let Ok(hv) = axum::http::HeaderValue::from_str(&v.to_string()) {
            out.push((k.to_string(), hv));
        }
    };
    if let Some(limit) = snap.limit_requests {
        push(&mut out, "x-ratelimit-limit-requests", limit);
    }
    if let Some(rem) = snap.remaining_requests {
        push(&mut out, "x-ratelimit-remaining-requests", rem);
    }
    if let Some(limit) = snap.limit_tokens {
        push(&mut out, "x-ratelimit-limit-tokens", limit);
    }
    if let Some(rem) = snap.remaining_tokens {
        push(&mut out, "x-ratelimit-remaining-tokens", rem);
    }
    out
}

fn rate_limited_response(
    wait_secs: u64,
    rl_cfg: &crate::config::RateLimitConfig,
    client_name: &str,
    proxy: &ChatProxy,
) -> Response {
    let snap =
        proxy
            .state
            .config
            .rate_limiter
            .snapshot(client_name, rl_cfg, std::time::Instant::now());
    let mut resp = json_error_with(
        StatusCode::TOO_MANY_REQUESTS,
        "rate limit exceeded",
        "rate_limit_error",
        "rate_limit_exceeded",
        None,
    );
    if let Ok(v) = axum::http::HeaderValue::from_str(&wait_secs.max(1).to_string()) {
        resp.headers_mut().insert("retry-after", v);
    }
    for (k, v) in rate_limit_headers(&snap) {
        if let Ok(name) = axum::http::HeaderName::from_bytes(k.as_bytes()) {
            resp.headers_mut().insert(name, v);
        }
    }
    resp
}

fn with_rate_headers(
    mut resp: Response,
    headers: &[(String, axum::http::HeaderValue)],
) -> Response {
    for (k, v) in headers {
        if let Ok(name) = axum::http::HeaderName::from_bytes(k.as_bytes()) {
            if !resp.headers().contains_key(&name) {
                resp.headers_mut().insert(name, v.clone());
            }
        }
    }
    resp
}

/// Per-attempt forwarding context: immutable request pieces plus the
/// timing knobs read once per request from the active config snapshot
/// (retry-after-backoff + streaming-hardening changes). Grouping them
/// keeps `forward` under clippy's argument-count limit.
struct ForwardCtx<'a> {
    body: &'a Value,
    is_stream: bool,
    client_alias: &'a str,
    timing: ForwardTiming,
    request_id: &'a str,
    /// Upstream path suffix under `{base_url}/v1/`, e.g. `chat/completions`.
    path: &'static str,
    /// Per-deployment request timeout override (deployment-resilience).
    request_timeout_secs: Option<u64>,
    /// Authenticated client name for usage records (virtual-keys).
    client_name: String,
    /// Provider adapter resolved from the deployment (ADR-0009).
    provider: Box<dyn crate::provider::Provider>,
    /// Resolved deployment (adapter input + native forwarding).
    dep: &'a crate::config::ResolvedDeployment,
    /// Native Anthropic surface: forward verbatim via native builder,
    /// relay responses without translation (anthropic-adapter change).
    native_messages: bool,
    /// Selection-metrics guard for this attempt. `forward` finishes it
    /// for non-streaming outcomes; for streams it is handed to the
    /// relay, which finishes it at normal stream end.
    attempt_guard: Option<crate::pool::AttemptGuard>,
}

/// Inputs shared by every endpoint's attempt loop. `build_body`
/// produces the upstream body for one resolved deployment (model
/// rewrite + endpoint-specific preparation); for legacy single-
/// deployment configs this is exactly the previous behavior.
struct RunAttempts<'a> {
    deployments: &'a [crate::config::ResolvedDeployment],
    build_body: &'a (dyn Fn(&crate::config::ResolvedDeployment) -> Value + Send + Sync),
    is_stream: bool,
    client_alias: &'a str,
    timing: ForwardTiming,
    max_retries: usize,
    path: &'static str,
    strategy: crate::config::SelectionStrategy,
    /// Native Anthropic surface (/v1/messages): forward uses the
    /// native builder and relays responses verbatim (no translation).
    native_messages: bool,
    /// Semantic-cache store context (7c): when `Some`, a successful
    /// non-streaming response is stored under this query vector in
    /// this partition. `None` = caching off for this request.
    semantic_store: Option<SemanticStoreCtx>,
}

/// Everything needed to store one semantic-cache entry after a
/// successful attempt (7c).
#[derive(Clone)]
struct SemanticStoreCtx {
    partition: String,
    vector: Vec<f32>,
    ttl: std::time::Duration,
}

/// Timing knobs read once per request from the active config snapshot.
#[derive(Debug, Clone, Copy)]
struct ForwardTiming {
    max_cooldown: std::time::Duration,
    backoff_base_ms: u64,
    backoff_max_ms: u64,
    heartbeat: std::time::Duration,
    /// Stream-timeouts (6c): TTFT / idle budgets; None = disabled.
    stream_timeouts: StreamTimeouts,
}

/// Level-stream budgets (stream-timeouts, 6c). Both disabled by
/// default (0 in config) — behavior is then identical to before.
#[derive(Debug, Clone, Copy, Default)]
pub struct StreamTimeouts {
    pub ttft: Option<std::time::Duration>,
    pub idle: Option<std::time::Duration>,
}

impl StreamTimeouts {
    fn from_config(cfg: &crate::config::UpstreamConfig) -> Self {
        let positive = |secs: u64| {
            if secs > 0 {
                Some(std::time::Duration::from_secs(secs))
            } else {
                None
            }
        };
        Self {
            ttft: positive(cfg.stream_ttft_timeout_secs),
            idle: positive(cfg.stream_idle_timeout_secs),
        }
    }

    fn any_enabled(&self) -> bool {
        self.ttft.is_some() || self.idle.is_some()
    }
}

enum ForwardResult {
    Success(Response),
    RateLimited {
        retry_after: Option<std::time::Duration>,
    },
    AuthFailed,
    Retryable,
    FailFast(Response),
}

/// Parse a `Retry-After` header value. Only the delta-seconds form is
/// honored; HTTP-date and anything unparsable yield `None` (the pool
/// then falls back to the ladder step alone). Pure; unit-tested.
fn parse_retry_after(headers: &HeaderMap) -> Option<std::time::Duration> {
    let raw = headers.get("retry-after")?.to_str().ok()?.trim();
    let secs: u64 = raw.parse().ok()?;
    Some(std::time::Duration::from_secs(secs))
}

/// Inter-attempt backoff cap for the retry that follows attempt number
/// `attempts_done` (1-based count of completed attempts):
/// `min(max_ms, base_ms * 2^(attempts_done-1))`, saturating. Pure.
fn backoff_cap_ms(attempts_done: usize, base_ms: u64, max_ms: u64) -> u64 {
    let shift = (attempts_done.saturating_sub(1)).min(20) as u32;
    base_ms.saturating_mul(1u64 << shift).min(max_ms)
}

/// A client-supplied request ID is honored only when it is short,
/// printable ASCII without spaces â€” anything else is replaced by a
/// generated ID so an untrusted value can never be forwarded upstream
/// or written into logs verbatim (request-id-logging change).
fn is_valid_client_request_id(v: &str) -> bool {
    !v.is_empty() && v.len() <= 128 && v.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

fn generate_request_id(rng: &mut StdRng) -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 16];
    rng.fill_bytes(&mut bytes);
    format!("req_{}", hex::encode(bytes))
}

/// Resolve the effective request ID for one request: the client's
/// header when valid, otherwise generated.
fn resolve_request_id(client_header: Option<&str>, rng: &mut StdRng) -> String {
    match client_header {
        Some(v) if is_valid_client_request_id(v) => v.to_string(),
        _ => generate_request_id(rng),
    }
}

/// Set baseline security headers unless already present (guardrails).
pub fn apply_security_headers(resp: &mut Response) {
    let headers = resp.headers_mut();
    let set = |headers: &mut axum::http::HeaderMap, name: &'static str, value: &'static str| {
        if !headers.contains_key(name) {
            headers.insert(name, axum::http::HeaderValue::from_static(value));
        }
    };
    set(headers, "x-content-type-options", "nosniff");
    set(headers, "cache-control", "no-store");
    set(headers, "referrer-policy", "no-referrer");
}

pub async fn route_request(
    State(state): State<Arc<SharedState>>,
    req: axum::extract::Request,
) -> Response {
    // guardrails: the TCP peer address arrives via ConnectInfo in
    // request extensions when served through `axum::serve` with
    // connect-info (main.rs); absent in in-process transports.
    let connect: Option<std::net::SocketAddr> = req
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0);
    // request-id-logging: one ID per request, shared by the tracing
    // span below (correlates every event in this request), the
    // upstream `X-Request-Id` header, and the response header.
    let client_supplied = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let mut id_rng = seeded_rng(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1),
    );
    let request_id = resolve_request_id(client_supplied.as_deref(), &mut id_rng);

    // virtual-keys: authenticate once against the active config
    // snapshot; handlers consult the resulting identity.
    let authorization = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .unwrap_or_default();
    let identity = {
        let cfg = state.config.cfg.read().await;
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        crate::auth::authenticate(&cfg, &authorization, now_unix)
    };

    // guardrails: IP allowlist from the real TCP peer (never forwarded
    // headers). Fail-closed when an allowlist is configured but the
    // peer address is unavailable (e.g. in-process test transports).
    if let Some(id) = &identity {
        if let Some(allow) = &id.allowed_ips {
            let peer_allowed = match &connect {
                Some(addr) => allow
                    .iter()
                    .any(|e| crate::util::ip_matches(&addr.ip(), e).unwrap_or(false)),
                None => false,
            };
            if !peer_allowed {
                let mut denied = json_error_with(
                    StatusCode::FORBIDDEN,
                    "source address not allowed for this key",
                    "invalid_request_error",
                    "ip_not_allowed",
                    None,
                );
                apply_security_headers(&mut denied);
                return denied;
            }
        }
    }

    // Instrument the routing future with the span (EnteredSpan itself
    // is !Send and must never be held across an await).
    use tracing::Instrument as _;
    let span = tracing::info_span!("request", request_id = %request_id);
    let mut resp = ChatProxy::new(state)
        .with_request_id(request_id.clone())
        .with_identity(identity)
        .route(req)
        .instrument(span)
        .await;
    // guardrails: security headers on every gateway-produced response
    // leaving this entry point (success relays and gateway errors).
    apply_security_headers(&mut resp);
    // Preserve an upstream x-request-id already present on a
    // passthrough response; otherwise stamp ours.
    if !resp.headers().contains_key("x-request-id") {
        if let Ok(v) = axum::http::HeaderValue::from_str(&request_id) {
            resp.headers_mut().insert("x-request-id", v);
        }
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_id_resolution_rules() {
        // Valid client IDs are honored verbatim.
        let mut rng = seeded_rng(7);
        assert_eq!(
            resolve_request_id(Some("client-abc"), &mut rng),
            "client-abc"
        );
        assert_eq!(resolve_request_id(Some("a"), &mut rng), "a");
        let max_ok = "x".repeat(128);
        assert_eq!(resolve_request_id(Some(&max_ok), &mut rng), max_ok);

        // Everything else is replaced by a generated req_<32hex>.
        for bad in ["", "has space", "tab\there", "snowman-â˜ƒ"] {
            let id = resolve_request_id(Some(bad), &mut rng);
            assert!(id.starts_with("req_"), "bad input {bad:?} -> {id}");
            assert_eq!(id.len(), 36);
            assert!(id[4..]
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        }
        let too_long = "x".repeat(129);
        assert!(resolve_request_id(Some(&too_long), &mut rng).starts_with("req_"));

        // Absent -> generated; successive generates differ.
        let a = resolve_request_id(None, &mut rng);
        let b = resolve_request_id(None, &mut rng);
        assert!(a.starts_with("req_") && b.starts_with("req_"));
        assert_ne!(a, b);

        // Validation helper agrees.
        assert!(is_valid_client_request_id("req_1-2_3"));
        assert!(!is_valid_client_request_id("a b"));
        assert!(!is_valid_client_request_id(""));
    }

    #[test]
    fn error_body_shape() {
        let b = json_error_body(429);
        let v: Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["error"]["type"], "upstream_error");
        assert_eq!(v["error"]["code"], "rate_limit_exceeded");
        assert!(v["error"]["param"].is_null());
        assert!(v["error"]["message"].as_str().unwrap().contains("429"));
    }

    #[test]
    fn error_envelope_full_shape_and_defaults() {
        // Explicit-param variant.
        let v = error_body(
            "unknown model alias",
            "invalid_request_error",
            "unknown_model_alias",
            Some("model"),
        );
        assert_eq!(v["error"]["code"], "unknown_model_alias");
        assert_eq!(v["error"]["param"], "model");
        assert_eq!(v["error"]["type"], "invalid_request_error");

        // Null param is explicit, not absent.
        let v = error_body("m", "server_error", "upstream_error", None);
        let err = v["error"].as_object().unwrap();
        assert!(err.contains_key("param") && err["param"].is_null());
        assert!(err.contains_key("code"));

        // Status defaults used by the legacy json_error helper.
        assert_eq!(
            default_error_identity(StatusCode::UNAUTHORIZED),
            ("invalid_request_error", "invalid_api_key")
        );
        assert_eq!(
            default_error_identity(StatusCode::TOO_MANY_REQUESTS),
            ("rate_limit_error", "rate_limit_exceeded")
        );
        assert_eq!(
            default_error_identity(StatusCode::SERVICE_UNAVAILABLE),
            ("server_error", "upstream_error")
        );
    }

    #[test]
    fn parse_retry_after_table() {
        let with = |v: &str| {
            let mut hm = HeaderMap::new();
            hm.insert("retry-after", axum::http::HeaderValue::from_str(v).unwrap());
            parse_retry_after(&hm)
        };
        assert_eq!(with("120"), Some(std::time::Duration::from_secs(120)));
        assert_eq!(with(" 45 "), Some(std::time::Duration::from_secs(45)));
        assert_eq!(with("0"), Some(std::time::Duration::ZERO));
        // HTTP-date form is deliberately not honored.
        assert_eq!(with("Wed, 21 Oct 2015 07:28:00 GMT"), None);
        assert_eq!(with("abc"), None);
        assert_eq!(with(""), None);
        assert_eq!(with("-5"), None);
        // Absent header.
        assert_eq!(parse_retry_after(&HeaderMap::new()), None);
    }

    #[test]
    fn backoff_cap_escalates_and_clamps() {
        // attempts_done: 1 -> base, 2 -> 2x, 3 -> 4x, clamped at max.
        assert_eq!(backoff_cap_ms(1, 100, 2000), 100);
        assert_eq!(backoff_cap_ms(2, 100, 2000), 200);
        assert_eq!(backoff_cap_ms(3, 100, 2000), 400);
        assert_eq!(backoff_cap_ms(10, 100, 2000), 2000);
        // Degenerate inputs saturate instead of overflowing.
        assert_eq!(backoff_cap_ms(usize::MAX, u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(backoff_cap_ms(0, 100, 2000), 100);
    }

    #[test]
    fn preserve_headers_filters_hop_by_hop() {
        let mut hm = HeaderMap::new();
        hm.insert("x-request-id", axum::http::HeaderValue::from_static("abc"));
        hm.insert(
            "transfer-encoding",
            axum::http::HeaderValue::from_static("chunked"),
        );
        hm.insert("content-length", axum::http::HeaderValue::from_static("10"));
        let out = preserve_headers(&hm);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, "x-request-id");
    }
}
