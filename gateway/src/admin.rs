//! Admin API (Tahap 4.5): `/_admin/v1/*`, master-key only.
//!
//! Every mutation goes through the same validated `AppConfig::swap`
//! as file hot-reload: clone the active config, modify, validate,
//! swap — a rejected mutation leaves the previous configuration
//! fully active. Mutations live in memory only (a later file reload
//! overwrites them); this is stated in every mutating response as
//! `applied: "memory-only"` and in docs/04.
//!
//! Secrets: client-key tokens are shown exactly once at creation
//! (`token_once`); listings never contain hashes or tokens.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rand::RngCore;
use serde_json::{json, Value};

use crate::auth::{authenticate, hash_token};
use crate::config::{ClientKeyEntry, Config};
use crate::pool::seeded_rng;
use crate::state::SharedState;

pub const AUDIT_CAP: usize = 256;

#[derive(Debug, Clone)]
pub struct AuditEntry {
    pub ts_unix: u64,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub request_id: String,
}

/// Bounded in-memory audit ring + admin-local state.
#[derive(Default)]
pub struct AdminState {
    audit: Mutex<VecDeque<AuditEntry>>,
}

impl AdminState {
    pub fn new() -> AdminState {
        AdminState::default()
    }

    fn record(&self, actor: &str, action: &str, target: &str, request_id: &str) {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut ring = self.audit.lock().unwrap();
        // guardrails: free-text fields entering records pass the
        // central scrubber first (second line behind ADR-0006).
        ring.push_back(AuditEntry {
            ts_unix: ts,
            actor: crate::util::scrub_secrets(actor),
            action: action.to_string(),
            target: crate::util::scrub_secrets(target),
            request_id: request_id.to_string(),
        });
        while ring.len() > AUDIT_CAP {
            ring.pop_front();
        }
    }

    fn entries(&self) -> Vec<AuditEntry> {
        self.audit.lock().unwrap().iter().cloned().collect()
    }

    /// Record a share read (7e): actor only, target is the share id.
    pub fn record_read(&self, actor: &str, share_id: &str) {
        self.record(actor, "share.read", share_id, "");
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AdminAccess {
    /// Mutations (POST/DELETE/PATCH): master or role Admin.
    Write,
    /// General reads (list keys, audit): + Member.
    Read,
    /// Usage/pricing reads: + Viewer.
    UsageRead,
}

/// Gate by role (tenancy-rbac change): unauthenticated → 401,
/// authenticated-but-insufficient → 403. Returns the identity.
async fn require_admin(
    state: &SharedState,
    headers: &axum::http::HeaderMap,
    access: AdminAccess,
) -> Result<crate::auth::ClientIdentity, Response> {
    let authorization = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let identity = {
        let cfg = state.config.cfg.read().await;
        authenticate(&cfg, authorization, now_unix())
    };
    let Some(id) = identity else {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            "invalid gateway key",
            "invalid_api_key",
            None,
        ));
    };
    let allowed = match access {
        AdminAccess::Write => id.can_admin_write(),
        AdminAccess::Read => id.can_admin_read(),
        AdminAccess::UsageRead => id.can_usage_read(),
    };
    if allowed {
        Ok(id)
    } else {
        Err(error_response(
            StatusCode::FORBIDDEN,
            "insufficient role for this admin operation",
            "forbidden",
            None,
        ))
    }
}

fn error_response(status: StatusCode, message: &str, code: &str, param: Option<&str>) -> Response {
    (
        status,
        Json(json!({
            "error": {"message": message, "type": "admin_error", "code": code, "param": param}
        })),
    )
        .into_response()
}

fn request_id_of(headers: &axum::http::HeaderMap) -> String {
    headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string()
}

/// Clone-modify-validate-swap. On failure the caller gets the error
/// message and the previous configuration remains fully active.
async fn mutate_config(
    state: &SharedState,
    mutate: impl FnOnce(&mut Config),
) -> Result<(), Response> {
    let mut next = state.config.cfg.read().await.clone();
    mutate(&mut next);
    // resolve_env_refs is idempotent for already-resolved secrets and
    // re-resolves any env references the mutation introduced.
    next.resolve_env_refs().map_err(|e| {
        error_response(
            StatusCode::BAD_REQUEST,
            &e.to_string(),
            "invalid_config",
            None,
        )
    })?;
    next.validate().map_err(|e| {
        error_response(
            StatusCode::BAD_REQUEST,
            &e.to_string(),
            "invalid_config",
            None,
        )
    })?;
    state.config.swap(next).await.map_err(|e| {
        error_response(
            StatusCode::BAD_REQUEST,
            &e.to_string(),
            "invalid_config",
            None,
        )
    })
}

fn public_key_view(entry: &ClientKeyEntry) -> Value {
    json!({
        "name": entry.name,
        "allowed_models": entry.allowed_models,
        "expires_at": entry.expires_at,
        "budget_usd_micro": entry.budget_usd_micro,
        "rate_limit": entry.rate_limit,
        // Fingerprint only: first 8 hex chars of the stored hash.
        "key_fingerprint": entry.key_hash.as_ref().map(|h| &h[..h.len().min(8)]),
        "auth": if entry.resolved_hash.is_some() { "usable" } else { "unresolved" },
    })
}

pub async fn list_client_keys(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state, &headers, AdminAccess::Read).await {
        return e;
    }
    let cfg = state.config.cfg.read().await;
    let keys: Vec<Value> = cfg.auth.client_keys.iter().map(public_key_view).collect();
    Json(json!({"keys": keys})).into_response()
}

pub async fn create_client_key(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match require_admin(&state, &headers, AdminAccess::Write).await {
        Ok(id) => id,
        Err(e) => return e,
    };
    let rid = request_id_of(&headers);

    let name = body
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        state
            .admin
            .record(&actor.name, "client_key.create.rejected", &name, &rid);
        return error_response(
            StatusCode::BAD_REQUEST,
            "name is required",
            "invalid_request",
            Some("name"),
        );
    }
    {
        let cfg = state.config.cfg.read().await;
        if cfg.auth.client_keys.iter().any(|e| e.name == name) {
            state
                .admin
                .record(&actor.name, "client_key.create.rejected", &name, &rid);
            return error_response(
                StatusCode::CONFLICT,
                "client key name already exists",
                "duplicate_name",
                Some("name"),
            );
        }
    }

    // Token: caller-supplied or generated. Shown exactly once.
    let token = match body.get("token").and_then(Value::as_str) {
        Some(t) if !t.trim().is_empty() => t.to_string(),
        _ => {
            let mut rng = seeded_rng(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(1),
            );
            let mut bytes = [0u8; 16];
            rng.fill_bytes(&mut bytes);
            format!("sk-gw-{}", hex::encode(bytes))
        }
    };
    let token_hash = hash_token(&token);
    let allowed_models = body
        .get("allowed_models")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        });
    let expires_at = body.get("expires_at").and_then(Value::as_u64).or_else(|| {
        body.get("expires_in_days")
            .and_then(Value::as_u64)
            .map(|d| now_unix() + d.saturating_mul(86_400))
    });
    let budget = body.get("budget_usd_micro").and_then(Value::as_u64);
    let rate_limit: Option<crate::config::RateLimitConfig> = body
        .get("rate_limit")
        .and_then(|v| serde_json::from_value(v.clone()).ok());

    let entry_name = name.clone();
    let allowed_ips = body.get("allowed_ips").and_then(Value::as_array).map(|a| {
        a.iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect::<Vec<_>>()
    });
    let entry = ClientKeyEntry {
        name: entry_name.clone(),
        key_hash: Some(token_hash),
        key_env: None,
        allowed_models,
        expires_at,
        budget_usd_micro: budget,
        rate_limit,
        allowed_ips,
        org: body.get("org").and_then(Value::as_str).map(str::to_string),
        team: body.get("team").and_then(Value::as_str).map(str::to_string),
        role: body.get("role").and_then(Value::as_str).map(str::to_string),
        resolved_hash: None,
    };
    if let Err(e) = mutate_config(&state, |cfg| cfg.auth.client_keys.push(entry)).await {
        state
            .admin
            .record(&actor.name, "client_key.create.rejected", &entry_name, &rid);
        return e;
    }
    state
        .admin
        .record(&actor.name, "client_key.create", &entry_name, &rid);
    (
        StatusCode::CREATED,
        Json(json!({
            "name": entry_name,
            "token_once": token,
            "applied": "memory-only",
        })),
    )
        .into_response()
}

pub async fn delete_client_key(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let actor = match require_admin(&state, &headers, AdminAccess::Write).await {
        Ok(id) => id,
        Err(e) => return e,
    };
    let rid = request_id_of(&headers);
    let target = name.clone();
    let existed = {
        let cfg = state.config.cfg.read().await;
        cfg.auth.client_keys.iter().any(|e| e.name == name)
    };
    if !existed {
        state
            .admin
            .record(&actor.name, "client_key.delete.rejected", &target, &rid);
        return error_response(
            StatusCode::NOT_FOUND,
            "client key not found",
            "not_found",
            Some("name"),
        );
    }
    if let Err(e) = mutate_config(&state, |cfg| {
        cfg.auth.client_keys.retain(|e| e.name != name);
    })
    .await
    {
        state
            .admin
            .record(&actor.name, "client_key.delete.rejected", &target, &rid);
        return e;
    }
    state
        .admin
        .record(&actor.name, "client_key.delete", &target, &rid);
    Json(json!({"deleted": target, "applied": "memory-only"})).into_response()
}

pub async fn get_pricing(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state, &headers, AdminAccess::UsageRead).await {
        return e;
    }
    let cfg = state.config.cfg.read().await;
    Json(json!({"pricing": cfg.pricing})).into_response()
}

pub async fn patch_pricing(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match require_admin(&state, &headers, AdminAccess::Write).await {
        Ok(id) => id,
        Err(e) => return e,
    };
    let rid = request_id_of(&headers);
    let Some(obj) = body.as_object() else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "pricing body must be an object",
            "invalid_request",
            None,
        );
    };
    let mut parsed: crate::config::PricingConfig = Default::default();
    for (model, price) in obj {
        let prompt = price
            .get("prompt_per_1k_micro_usd")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let completion = price
            .get("completion_per_1k_micro_usd")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        parsed.insert(
            model.clone(),
            crate::config::ModelPrice {
                prompt_per_1k_micro_usd: prompt,
                completion_per_1k_micro_usd: completion,
            },
        );
    }
    if let Err(e) = mutate_config(&state, |cfg| cfg.pricing = parsed).await {
        state
            .admin
            .record(&actor.name, "pricing.update.rejected", "pricing", &rid);
        return e;
    }
    state
        .admin
        .record(&actor.name, "pricing.update", "pricing", &rid);
    Json(json!({"applied": "memory-only"})).into_response()
}

pub async fn get_usage_snapshot(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state, &headers, AdminAccess::UsageRead).await {
        return e;
    }
    let snap = state.config.usage_store.snapshot();
    let mut rows: Vec<Value> = snap
        .iter()
        .map(|((client, alias, upstream), agg)| {
            json!({
                "client": client,
                "alias": alias,
                "upstream_model": upstream,
                "requests": agg.requests,
                "prompt_tokens": agg.prompt_tokens,
                "completion_tokens": agg.completion_tokens,
                "total_tokens": agg.total_tokens,
                "cost_micro_usd": agg.cost_micro_usd,
                "priced": agg.priced,
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        let ka = (
            a["client"].as_str().unwrap_or(""),
            a["alias"].as_str().unwrap_or(""),
            a["upstream_model"].as_str().unwrap_or(""),
        );
        let kb = (
            b["client"].as_str().unwrap_or(""),
            b["alias"].as_str().unwrap_or(""),
            b["upstream_model"].as_str().unwrap_or(""),
        );
        ka.cmp(&kb)
    });
    Json(json!({"aggregates": rows})).into_response()
}

pub async fn get_audit(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state, &headers, AdminAccess::Read).await {
        return e;
    }
    let entries: Vec<Value> = state
        .admin
        .entries()
        .iter()
        .map(|e| {
            json!({
                "ts_unix": e.ts_unix,
                "actor": e.actor,
                "action": e.action,
                "target": e.target,
                "request_id": e.request_id,
            })
        })
        .collect();
    Json(json!({"audit": entries})).into_response()
}

/// Create a persistent share (7e): master/admin only. Body:
/// `{aliases: [...], title?, expires_in_days?}`. The snapshot is
/// secret-free by construction (`share::build_snapshot`).
pub async fn create_share(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match require_admin(&state, &headers, AdminAccess::Write).await {
        Ok(id) => id,
        Err(e) => return e,
    };
    let rid = request_id_of(&headers);
    let aliases: Vec<String> = body
        .get("aliases")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if aliases.is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            "aliases is required (non-empty list)",
            "invalid_request",
            Some("aliases"),
        );
    }
    let title = body
        .get("title")
        .and_then(Value::as_str)
        .map(str::to_string);
    let expires_at_unix = body
        .get("expires_in_days")
        .and_then(Value::as_u64)
        .filter(|d| *d > 0)
        .map(|d| now_unix().saturating_add(d.saturating_mul(86_400)));

    let id = crate::share::generate_id();
    let snap = {
        let cfg = state.config.cfg.read().await;
        crate::share::build_snapshot(
            &cfg,
            id.clone(),
            title,
            actor.name.clone(),
            &aliases,
            expires_at_unix,
        )
    };
    let snap = match snap {
        Ok(s) => s,
        Err(unknown) => {
            state
                .admin
                .record(&actor.name, "share.create.rejected", &unknown, &rid);
            return error_response(
                StatusCode::BAD_REQUEST,
                &format!("unknown alias '{unknown}'"),
                "unknown_alias",
                Some("aliases"),
            );
        }
    };
    if let Err(e) = state.config.share_store.put(&snap) {
        state
            .admin
            .record(&actor.name, "share.create.rejected", &id, &rid);
        return error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("failed to persist share: {e}"),
            "share_store_error",
            None,
        );
    }
    state.admin.record(&actor.name, "share.create", &id, &rid);
    (
        StatusCode::CREATED,
        Json(json!({
            "id": id,
            "url": format!("/share/{id}"),
            "created_at_unix": snap.created_at_unix,
            "expires_at_unix": snap.expires_at_unix,
            "aliases": aliases,
        })),
    )
        .into_response()
}

/// List shares (7e): general admin read.
pub async fn list_shares(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state, &headers, AdminAccess::Read).await {
        return e;
    }
    let shares = state.config.share_store.list();
    Json(json!({"shares": shares})).into_response()
}

/// Revoke a share (7e): master/admin only; deletes the file so
/// reads answer 404 immediately (and after restarts).
pub async fn revoke_share(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let actor = match require_admin(&state, &headers, AdminAccess::Write).await {
        Ok(idn) => idn,
        Err(e) => return e,
    };
    let rid = request_id_of(&headers);
    if state.config.share_store.revoke(&id) {
        state.admin.record(&actor.name, "share.revoke", &id, &rid);
        Json(json!({"revoked": id})).into_response()
    } else {
        error_response(
            StatusCode::NOT_FOUND,
            "share not found",
            "share_not_found",
            None,
        )
    }
}

pub async fn openapi(
    State(state): State<Arc<SharedState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state, &headers, AdminAccess::Read).await {
        return e;
    }
    Json(openapi_document()).into_response()
}

fn openapi_document() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {"title": "Gatewhy Admin API", "version": "1.0.0"},
        "security": [{"bearerAuth": []}],
        "components": {
            "securitySchemes": {
                "bearerAuth": {"type": "http", "scheme": "bearer", "description": "Master gateway key only"}
            }
        },
        "paths": {
            "/_admin/v1/client-keys": {
                "get": {"summary": "List client keys (no secrets)", "responses": {"200": {"description": "OK"}}},
                "post": {"summary": "Create client key; token shown once", "responses": {"201": {"description": "Created, token_once present"}, "409": {"description": "Duplicate name"}}}
            },
            "/_admin/v1/client-keys/{name}": {
                "delete": {"summary": "Revoke client key", "responses": {"200": {"description": "Deleted"}, "404": {"description": "Not found"}}}
            },
            "/_admin/v1/pricing": {
                "get": {"summary": "Read pricing table", "responses": {"200": {"description": "OK"}}},
                "patch": {"summary": "Replace pricing table", "responses": {"200": {"description": "Applied (memory-only)"}}}
            },
            "/_admin/v1/usage": {
                "get": {"summary": "Usage aggregates snapshot", "responses": {"200": {"description": "OK"}}}
            },
            "/_admin/v1/audit": {
                "get": {"summary": "Admin audit ring", "responses": {"200": {"description": "OK"}}}
            },
            "/_admin/v1/shares": {
                "get": {"summary": "List persistent shares", "responses": {"200": {"description": "OK"}}},
                "post": {"summary": "Create share snapshot (secret-free, persistent)", "responses": {"201": {"description": "Created"}, "400": {"description": "Unknown alias"}}}
            },
            "/_admin/v1/shares/{id}": {
                "delete": {"summary": "Revoke share", "responses": {"200": {"description": "Revoked"}, "404": {"description": "Not found"}}}
            },
            "/share/{id}": {
                "get": {"summary": "Read a share (HTML; ?format=json for snapshot JSON)", "responses": {"200": {"description": "OK"}, "404": {"description": "Not found"}}}
            },
            "/_admin/v1/openapi.json": {
                "get": {"summary": "This document", "responses": {"200": {"description": "OK"}}}
            }
        }
    })
}

#[allow(dead_code)]
fn _unused(_b: Body) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_ring_caps() {
        let s = AdminState::new();
        for i in 0..(AUDIT_CAP + 5) {
            s.record("master", "act", &format!("t{i}"), "r");
        }
        let entries = s.entries();
        assert_eq!(entries.len(), AUDIT_CAP);
        assert_eq!(entries[0].target, "t5");
        assert_eq!(entries[AUDIT_CAP - 1].target, format!("t{}", AUDIT_CAP + 4));
    }
}
