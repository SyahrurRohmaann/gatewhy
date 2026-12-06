use std::collections::HashMap;
use std::time::{Duration, Instant};

use dashmap::DashMap;
use rand::rngs::StdRng;
use rand::Rng;
use rand::SeedableRng;
use serde::Deserialize;

use crate::config::Config;
use crate::secret::SecretString;

/// Cooldown backoff ladder for 429 responses (seconds).
pub const COOLDOWN_STEPS: [u64; 4] = [60, 120, 240, 300];
/// Long retirement for 401/402/403 (seconds).
pub const RETIRE_SECS: u64 = 30 * 60;

#[derive(Debug, Clone, Deserialize)]
pub struct KeyEntry {
    pub name: String,
    pub key: SecretString,
    #[serde(default = "default_weight")]
    pub weight: u32,
    /// Per-key in-flight attempt cap (ADR-0008). Absent = unlimited.
    #[serde(default)]
    pub max_concurrency: Option<u32>,
}

fn default_weight() -> u32 {
    1
}

#[derive(Debug, Clone)]
pub struct KeyState {
    pub name: String,
    pub key: SecretString,
    pub weight: u32,
    // retries tracked in proxy loop, not here
    pub next_allowed_at: Instant,
    pub backoff_level: u32,
    pub retired_until: Option<Instant>,
}

impl KeyState {
    fn available(&self, now: Instant) -> bool {
        self.next_allowed_at <= now && self.retired_until.is_none_or(|r| r <= now)
    }
}

/// Thread-safe key pool partitioned by deployment (ADR-0007):
/// cooldown/retire state keyed by `(deployment_id, SHA-256(key)[..16])`.
/// The implicit legacy deployment (`IMPLICIT_DEPLOYMENT_ID`) always
/// exists and owns the global `[[pool.keys]]`.
/// Per-deployment circuit breaker state (deployment-resilience change).
#[derive(Debug, Clone, Default)]
struct BreakerState {
    consecutive_failures: u32,
    open_until: Option<Instant>,
}

impl BreakerState {
    fn is_open(&self, now: Instant) -> bool {
        self.open_until.is_some_and(|t| t > now)
    }
}

pub struct PoolState {
    /// (deployment_id, key hash) -> state
    map: DashMap<(String, String), KeyState>,
    /// Per-alias round-robin counters (deployment-selection change).
    rr_counters: DashMap<String, std::sync::atomic::AtomicU64>,
    /// Per-deployment circuit breaker state (deployment-resilience).
    breakers: DashMap<String, BreakerState>,
    /// Per-deployment in-flight semaphore (deployment-resilience
    /// policy, ADR-0008). Absent = unlimited for that deployment.
    dep_semaphores: DashMap<String, std::sync::Arc<tokio::sync::Semaphore>>,
    /// Per-(deployment,key) in-flight semaphore (ADR-0008).
    key_semaphores: DashMap<(String, String), std::sync::Arc<tokio::sync::Semaphore>>,
    /// Selection metrics (selection-metrics, 6b): per-deployment
    /// in-flight attempt count and latency EMA (microseconds;
    /// `u64::MAX` = no sample yet). Read by `least_busy` /
    /// `lowest_latency` ordering and the metrics endpoint.
    metrics: DashMap<String, DeploymentMetrics>,
    /// Per-key in-flight attempt counts (provider-model-alias, 7a):
    /// keyed by (partition, key hash); drives least-loaded key choice.
    key_loads: DashMap<(String, String), std::sync::atomic::AtomicU64>,
}

/// Per-deployment selection metrics (selection-metrics, 6b).
#[derive(Debug)]
struct DeploymentMetrics {
    in_flight: std::sync::atomic::AtomicU64,
    latency_us: std::sync::atomic::AtomicU64,
}

impl Default for DeploymentMetrics {
    fn default() -> Self {
        Self {
            in_flight: std::sync::atomic::AtomicU64::new(0),
            latency_us: std::sync::atomic::AtomicU64::new(u64::MAX),
        }
    }
}

/// EMA smoothing divisor (alpha = 1/8): a new sample moves the
/// estimate one eighth of the way toward itself.
const LATENCY_EMA_DIVISOR: u64 = 8;

/// RAII handle for one in-flight attempt (selection-metrics, 6b).
/// Created by `begin_attempt` right after a key is selected:
/// raises the deployment's in-flight count until `finish` (or
/// drop). `finish` records the attempt's latency sample into the
/// EMA; drop without `finish` only lowers the count (no honest
/// outcome to sample). Dropping is always safe — every proxy exit
/// path (return, error, stream disconnect) releases exactly once.
pub struct AttemptGuard {
    pool: std::sync::Arc<PoolState>,
    deployment_id: String,
    started: Instant,
    finished: bool,
}

impl AttemptGuard {
    /// Record completion: lower in-flight, sample latency.
    pub fn finish(mut self) {
        self.finish_inner();
    }

    fn finish_inner(&mut self) {
        use std::sync::atomic::Ordering;
        if self.finished {
            return;
        }
        self.finished = true;
        if let Some(entry) = self.pool.metrics.get(&self.deployment_id) {
            let m = entry.value();
            m.in_flight.fetch_sub(1, Ordering::Relaxed);
            let sample = self.started.elapsed().as_micros().min(u64::MAX as u128) as u64;
            let current = m.latency_us.load(Ordering::Relaxed);
            let next = if current == u64::MAX {
                sample
            } else {
                // ema + (sample - ema)/8, saturating both ways.
                current
                    .saturating_add(sample.saturating_sub(current) / LATENCY_EMA_DIVISOR)
                    .min(if sample < current {
                        current - (current - sample) / LATENCY_EMA_DIVISOR
                    } else {
                        u64::MAX
                    })
            };
            m.latency_us.store(next, Ordering::Relaxed);
        }
    }
}

impl Drop for AttemptGuard {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;
        if self.finished {
            return;
        }
        self.finished = true;
        if let Some(entry) = self.pool.metrics.get(&self.deployment_id) {
            entry.value().in_flight.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// Pure ordering of eligible deployment indexes for one request
/// (deployment-selection change; metrics added by selection-metrics,
/// 6b). `weights` and `metrics` align with the eligible deployments
/// in list order: `metrics[i]` is `(in_flight, latency_us)` for
/// deployment `i`; `rr_start` is the round-robin counter value for
/// this request. Weighted sampling is without replacement:
/// repeatedly draw proportional to remaining weights.
/// `least_busy` / `lowest_latency` sort stably by their metric
/// (ties keep list order); deployments without a latency sample
/// sort as latency 0 (exploration, stated in the change design).
pub fn order_deployments(
    strategy: crate::config::SelectionStrategy,
    weights: &[u32],
    metrics: &[(u64, Option<u64>)],
    rr_start: u64,
    rng: &mut StdRng,
) -> Vec<usize> {
    use crate::config::SelectionStrategy as S;
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    match strategy {
        S::Priority => (0..n).collect(),
        S::RoundRobin => {
            let start = (rr_start as usize) % n;
            (0..n).map(|i| (start + i) % n).collect()
        }
        S::LeastBusy => {
            let mut idx: Vec<usize> = (0..n).collect();
            idx.sort_by_key(|&i| metrics.get(i).map(|m| m.0).unwrap_or(0));
            idx
        }
        S::LowestLatency => {
            let mut idx: Vec<usize> = (0..n).collect();
            idx.sort_by_key(|&i| metrics.get(i).and_then(|m| m.1).unwrap_or(0));
            idx
        }
        S::Weighted => {
            let mut remaining: Vec<usize> = (0..n).collect();
            let mut out = Vec::with_capacity(n);
            while !remaining.is_empty() {
                let total: u64 = remaining.iter().map(|&i| weights[i] as u64).sum();
                if total == 0 {
                    out.extend(remaining.iter().copied());
                    break;
                }
                let mut pick = rng.gen_range(0..total);
                let mut chosen_pos = remaining.len() - 1;
                for (pos, &idx) in remaining.iter().enumerate() {
                    let w = weights[idx] as u64;
                    if pick < w {
                        chosen_pos = pos;
                        break;
                    }
                    pick -= w;
                }
                out.push(remaining.remove(chosen_pos));
            }
            out
        }
    }
}

fn fresh_state(name: &str, key: &crate::secret::SecretString, weight: u32) -> KeyState {
    KeyState {
        name: name.to_string(),
        key: key.clone(),
        weight,
        next_allowed_at: Instant::now(),
        backoff_level: 0,
        retired_until: None,
    }
}

impl PoolState {
    pub fn new(cfg: &Config) -> PoolState {
        let pool = PoolState {
            map: DashMap::new(),
            rr_counters: DashMap::new(),
            breakers: DashMap::new(),
            dep_semaphores: DashMap::new(),
            key_semaphores: DashMap::new(),
            metrics: DashMap::new(),
            key_loads: DashMap::new(),
        };
        pool.rebuild(cfg);
        pool
    }

    /// Next round-robin ticket for an alias (monotonic; reset on rebuild).
    pub fn next_rr_ticket(&self, alias: &str) -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        self.rr_counters
            .entry(alias.to_string())
            .or_insert_with(|| AtomicU64::new(0))
            .fetch_add(1, Ordering::Relaxed)
    }

    pub fn rebuild(&self, cfg: &Config) {
        self.map.clear();
        self.rr_counters.clear();
        self.breakers.clear();
        self.dep_semaphores.clear();
        self.key_semaphores.clear();
        self.metrics.clear();
        self.key_loads.clear();
        // Implicit deployment: the global pool, always present.
        for k in &cfg.pool.keys {
            let hash = crate::util::key_hash(k.key.expose());
            if let Some(max) = k.max_concurrency {
                self.key_semaphores.insert(
                    (
                        crate::config::IMPLICIT_DEPLOYMENT_ID.to_string(),
                        hash.clone(),
                    ),
                    std::sync::Arc::new(tokio::sync::Semaphore::new(max.max(1) as usize)),
                );
            }
            self.map.insert(
                (crate::config::IMPLICIT_DEPLOYMENT_ID.to_string(), hash),
                fresh_state(&k.name, &k.key, k.weight),
            );
        }
        // provider-model-alias (7a): shared provider pools, one
        // partition per `[providers.<name>]` profile.
        for (name, profile) in &cfg.providers {
            let partition = crate::config::provider_pool_id(name);
            for k in &profile.keys {
                let hash = crate::util::key_hash(k.key.expose());
                if let Some(max) = k.max_concurrency {
                    self.key_semaphores.insert(
                        (partition.clone(), hash.clone()),
                        std::sync::Arc::new(tokio::sync::Semaphore::new(max.max(1) as usize)),
                    );
                }
                self.map.insert(
                    (partition.clone(), hash),
                    fresh_state(&k.name, &k.key, k.weight),
                );
            }
        }
        // Explicit deployments with their own keys.
        for (alias, deps) in &cfg.models.deployments {
            for dep in deps {
                let dep_id = format!("{alias}/{}", dep.name);
                if let Some(max) = dep.max_concurrency {
                    self.dep_semaphores.insert(
                        dep_id.clone(),
                        std::sync::Arc::new(tokio::sync::Semaphore::new(max.max(1) as usize)),
                    );
                }
                for k in &dep.keys {
                    let hash = crate::util::key_hash(k.key.expose());
                    if let Some(max) = k.max_concurrency {
                        self.key_semaphores.insert(
                            (dep_id.clone(), hash.clone()),
                            std::sync::Arc::new(tokio::sync::Semaphore::new(max.max(1) as usize)),
                        );
                    }
                    self.map.insert(
                        (dep_id.clone(), hash),
                        fresh_state(&k.name, &k.key, k.weight),
                    );
                }
            }
        }
    }

    /// Begin one attempt against a deployment (selection-metrics,
    /// 6b): raises its in-flight count and returns the RAII guard
    /// the caller must finish (or drop) exactly once. Call right
    /// after `select_in` succeeds.
    pub fn begin_attempt(self: &std::sync::Arc<Self>, deployment_id: &str) -> AttemptGuard {
        use std::sync::atomic::Ordering;
        self.metrics
            .entry(deployment_id.to_string())
            .or_default()
            .in_flight
            .fetch_add(1, Ordering::Relaxed);
        AttemptGuard {
            pool: self.clone(),
            deployment_id: deployment_id.to_string(),
            started: Instant::now(),
            finished: false,
        }
    }

    /// Current selection metrics for a deployment:
    /// `(in_flight, latency_us)`; latency is `None` until the first
    /// finished attempt (selection-metrics, 6b).
    pub fn deployment_metrics(&self, deployment_id: &str) -> (u64, Option<u64>) {
        use std::sync::atomic::Ordering;
        match self.metrics.get(deployment_id) {
            Some(entry) => {
                let m = entry.value();
                let latency = m.latency_us.load(Ordering::Relaxed);
                (
                    m.in_flight.load(Ordering::Relaxed),
                    if latency == u64::MAX {
                        None
                    } else {
                        Some(latency)
                    },
                )
            }
            None => (0, None),
        }
    }

    /// Weighted-random selection of a key that is currently available
    /// **within one deployment**. Delegates here for the implicit
    /// global deployment via [`PoolState::select`]. Takes `Arc<Self>`
    /// so the returned `SelectedKey` can decrement the per-key
    /// in-flight counter on drop (7a).
    pub fn select_in(
        self: &std::sync::Arc<Self>,
        deployment_id: &str,
        rng: &mut StdRng,
    ) -> Option<SelectedKey> {
        let now = Instant::now();
        if self
            .breakers
            .get(deployment_id)
            .is_some_and(|b| b.is_open(now))
        {
            return None;
        }
        // ADR-0008: deployment-level in-flight permit first.
        let dep_permit = match self.dep_semaphores.get(deployment_id) {
            Some(sem) => match sem.clone().try_acquire_owned() {
                Ok(p) => Some(p),
                Err(_) => return None,
            },
            None => None,
        };
        let mut eligible: Vec<KeyState> = Vec::new();
        for s in self.map.iter() {
            if s.key().0 == deployment_id && s.value().available(now) {
                eligible.push(s.value().clone());
            }
        }
        if eligible.is_empty() {
            return None;
        }
        // provider-model-alias (7a): health first (eligibility above),
        // then least in-flight load, then weight as the tie-break
        // distribution. With all keys idle this is exactly the old
        // weighted-random selection.
        let total: u64 = eligible.iter().map(|s| s.weight as u64).sum();
        if total == 0 {
            return None;
        }
        let mut remaining: Vec<KeyState> = eligible;
        loop {
            if remaining.is_empty() {
                return None;
            }
            let least_loaded = remaining
                .iter()
                .map(|s| self.key_in_flight(deployment_id, s))
                .min()
                .unwrap_or(0);
            let candidates: Vec<KeyState> = remaining
                .iter()
                .filter(|s| self.key_in_flight(deployment_id, s) == least_loaded)
                .cloned()
                .collect();
            let cand_total: u64 = candidates.iter().map(|s| s.weight as u64).sum();
            if cand_total == 0 {
                return None;
            }
            let mut pick = rng.gen_range(0..cand_total);
            let mut chosen = candidates[candidates.len() - 1].clone();
            for s in &candidates {
                if pick < s.weight as u64 {
                    chosen = s.clone();
                    break;
                }
                pick -= s.weight as u64;
            }
            // Remove the chosen key from the retry pool before pushing
            // it into the attempt (semaphore may still reject it).
            let chosen_pos = remaining
                .iter()
                .position(|s| s.name == chosen.name && s.key.expose() == chosen.key.expose())
                .unwrap_or(remaining.len() - 1);
            remaining.remove(chosen_pos);
            let hash = crate::util::key_hash(chosen.key.expose());
            let key_permit = match self
                .key_semaphores
                .get(&(deployment_id.to_string(), hash.clone()))
            {
                Some(sem) => match sem.clone().try_acquire_owned() {
                    Ok(p) => Some(p),
                    Err(_) => continue,
                },
                None => None,
            };
            self.note_key_attempt_start(deployment_id, &hash);
            return Some(SelectedKey {
                deployment_id: deployment_id.to_string(),
                hash,
                state: chosen,
                _dep_permit: dep_permit,
                _key_permit: key_permit,
                pool: Some(self.clone()),
            });
        }
    }

    /// Current in-flight attempt count for one key (7a).
    fn key_in_flight(&self, deployment_id: &str, state: &KeyState) -> u64 {
        use std::sync::atomic::Ordering;
        let hash = crate::util::key_hash(state.key.expose());
        self.key_loads
            .get(&(deployment_id.to_string(), hash))
            .map(|e| e.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    fn note_key_attempt_start(&self, deployment_id: &str, hash: &str) {
        use std::sync::atomic::Ordering;
        self.key_loads
            .entry((deployment_id.to_string(), hash.to_string()))
            .or_default()
            .fetch_add(1, Ordering::Relaxed);
    }

    fn note_key_attempt_end(&self, deployment_id: &str, hash: &str) {
        use std::sync::atomic::Ordering;
        if let Some(entry) = self
            .key_loads
            .get(&(deployment_id.to_string(), hash.to_string()))
        {
            entry.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// Legacy entry point: selection within the implicit deployment.
    pub fn select(self: &std::sync::Arc<Self>, rng: &mut StdRng) -> Option<SelectedKey> {
        self.select_in(crate::config::IMPLICIT_DEPLOYMENT_ID, rng)
    }

    /// Whether this deployment's circuit is currently open
    /// (metrics-ready change; false when never tripped/absent).
    pub fn circuit_open(&self, deployment_id: &str) -> bool {
        self.breakers
            .get(deployment_id)
            .is_some_and(|b| b.is_open(Instant::now()))
    }

    /// Whether any key is currently selectable in this deployment,
    /// and its circuit is not open. (Used by deployment eligibility
    /// checks in the proxy layer.)
    pub fn has_available(&self, deployment_id: &str) -> bool {
        let now = Instant::now();
        if self
            .breakers
            .get(deployment_id)
            .is_some_and(|b| b.is_open(now))
        {
            return false;
        }
        if let Some(sem) = self.dep_semaphores.get(deployment_id) {
            if sem.available_permits() == 0 {
                return false;
            }
        }
        self.map.iter().any(|s| {
            s.key().0 == deployment_id
                && s.value().available(now)
                && self
                    .key_semaphores
                    .get(s.key())
                    .is_none_or(|sem| sem.available_permits() > 0)
        })
    }

    /// Mark outcome of an upstream call for the selected key.
    /// `max_cooldown` caps a single 429 cooldown (config
    /// `[upstream].max_cooldown_secs`, read by the caller from the active
    /// config snapshot — the pool deliberately holds no config).
    pub fn report(&self, hash: &str, outcome: Outcome, max_cooldown: Duration) {
        self.report_in(
            crate::config::IMPLICIT_DEPLOYMENT_ID,
            hash,
            outcome,
            max_cooldown,
            crate::config::CircuitConfig::default(),
        )
    }

    /// Mark outcome within a specific deployment (ADR-0007), updating
    /// both the key state and the deployment circuit breaker
    /// (deployment-resilience). `circuit` comes from the caller's
    /// config snapshot — the pool holds no config, same as before.
    pub fn report_in(
        &self,
        deployment_id: &str,
        hash: &str,
        outcome: Outcome,
        max_cooldown: Duration,
        circuit: crate::config::CircuitConfig,
    ) {
        let now = Instant::now();
        let composite = (deployment_id.to_string(), hash.to_string());
        if let Some(mut s) = self.map.get_mut(&composite) {
            match outcome {
                Outcome::Success => {
                    s.next_allowed_at = now;
                    s.backoff_level = 0;
                    s.retired_until = None;
                }
                Outcome::RateLimited { retry_after } => {
                    let step = COOLDOWN_STEPS
                        .get(s.backoff_level as usize)
                        .copied()
                        .unwrap_or(*COOLDOWN_STEPS.last().unwrap());
                    s.backoff_level = s.backoff_level.saturating_add(1).min(3);
                    s.next_allowed_at = now + resolve_cooldown(step, retry_after, max_cooldown);
                }
                Outcome::AuthFailed => {
                    s.retired_until = Some(now + Duration::from_secs(RETIRE_SECS));
                }
            }
        }
        // Breaker bookkeeping: success resets; any failure outcome
        // counts toward opening. (FailFast is reported as Success by
        // the proxy, so client errors never trip the breaker.)
        let mut entry = self.breakers.entry(deployment_id.to_string()).or_default();
        match outcome {
            Outcome::Success => {
                entry.consecutive_failures = 0;
                entry.open_until = None;
            }
            Outcome::RateLimited { .. } | Outcome::AuthFailed => {
                entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
                if entry.consecutive_failures >= circuit.failure_threshold.max(1) {
                    entry.open_until = Some(now + Duration::from_secs(circuit.open_secs.max(1)));
                }
            }
        }
    }

    /// Record a transport/5xx failure against a deployment's breaker
    /// without punishing the individual key (deployment-resilience:
    /// `Retryable` outcomes previously reported nothing at all).
    pub fn record_deployment_failure(
        &self,
        deployment_id: &str,
        circuit: crate::config::CircuitConfig,
    ) {
        let now = Instant::now();
        let mut entry = self.breakers.entry(deployment_id.to_string()).or_default();
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        if entry.consecutive_failures >= circuit.failure_threshold.max(1) {
            entry.open_until = Some(now + Duration::from_secs(circuit.open_secs.max(1)));
        }
    }

    /// Reset all retirement windows (called on config reload).
    pub fn reset_retirements(&self) {
        let now = Instant::now();
        for mut s in self.map.iter_mut() {
            s.retired_until = None;
            s.backoff_level = 0;
            s.next_allowed_at = now;
        }
    }

    /// Re-enable keys whose cooldown/retirement window has elapsed.
    pub fn probe(&self) -> usize {
        let now = Instant::now();
        let mut reenabled = 0;
        for mut s in self.map.iter_mut() {
            let was_restricted =
                s.retired_until.is_some() || s.next_allowed_at > now || s.backoff_level > 0;
            if was_restricted && s.available(now) {
                s.next_allowed_at = now;
                s.retired_until = None;
                s.backoff_level = 0;
                reenabled += 1;
            }
        }
        reenabled
    }

    pub fn snapshot_stats(&self) -> HashMap<String, (u32, bool, bool)> {
        let now = Instant::now();
        let mut out = HashMap::new();
        for s in self.map.iter() {
            let unavailable = !s.available(now);
            let retired = s.retired_until.is_some_and(|r| r > now);
            // Keyed by bare name for the implicit deployment (legacy
            // shape); deployment keys are prefixed `dep_id/name` so
            // same-named keys in different deployments never collide.
            let label = if s.key().0.is_empty() {
                s.name.clone()
            } else {
                format!("{}/{}", s.key().0, s.name)
            };
            out.insert(label, (s.weight, unavailable, retired));
        }
        out
    }
}

pub struct SelectedKey {
    pub deployment_id: String,
    pub hash: String,
    pub state: KeyState,
    /// In-flight permits (ADR-0008): held for the attempt's lifetime,
    /// released on drop (including disconnect/drop paths).
    #[allow(dead_code)]
    _dep_permit: Option<tokio::sync::OwnedSemaphorePermit>,
    #[allow(dead_code)]
    _key_permit: Option<tokio::sync::OwnedSemaphorePermit>,
    /// Pool back-reference for the per-key in-flight counter (7a):
    /// incremented at selection, decremented at drop, exactly once.
    pool: Option<std::sync::Arc<PoolState>>,
}

impl Drop for SelectedKey {
    fn drop(&mut self) {
        if let Some(pool) = &self.pool {
            pool.note_key_attempt_end(&self.deployment_id, &self.hash);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success,
    /// Upstream replied 429. `retry_after` carries the parsed delta-seconds
    /// hint when present; the pool resolves it against the backoff ladder
    /// and the configured ceiling (retry-after-backoff change).
    RateLimited {
        retry_after: Option<Duration>,
    },
    AuthFailed,
}

impl Outcome {
    /// Convenience constructor for the common no-hint case.
    pub fn rate_limited() -> Outcome {
        Outcome::RateLimited { retry_after: None }
    }
}

/// Resolve one 429 cooldown duration (pure; unit-tested directly).
///
/// `ladder_secs` is the step for the key's current backoff level;
/// the result is `min(max(ladder, retry_after), max_cooldown)`.
pub fn resolve_cooldown(
    ladder_secs: u64,
    retry_after: Option<Duration>,
    max_cooldown: Duration,
) -> Duration {
    let ladder = Duration::from_secs(ladder_secs);
    let hinted = retry_after.unwrap_or(Duration::ZERO);
    ladder.max(hinted).min(max_cooldown)
}

/// Deterministic RNG for tests and per-request selection.
pub fn seeded_rng(seed: u64) -> StdRng {
    StdRng::seed_from_u64(seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Generous ceiling for tests that exercise the plain ladder.
    const MAX_CD: Duration = Duration::from_secs(1800);

    fn test_cfg_with_weights(weights: &[(u32, &str)]) -> Config {
        let mut keys_toml = String::new();
        for (i, (w, name)) in weights.iter().enumerate() {
            keys_toml.push_str(&format!(
                "[[pool.keys]]\nname = \"{name}\"\nkey = \"sk-key-{i}\"\nweight = {w}\n"
            ));
        }
        let toml_in = format!(
            "[auth]\ngateway_key = \"k\"\n[pool]\n{keys_toml}\n[models.aliases]\n\"m\" = \"gpt-4o\"\n"
        );
        toml::from_str(&toml_in).unwrap()
    }

    #[test]
    fn weighted_selection_distribution() {
        // A weight 3, B weight 1 -> over 10k draws, A ≈ 3/4.
        let cfg = test_cfg_with_weights(&[(3, "A"), (1, "B")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let mut rng = seeded_rng(42);
        let mut a = 0usize;
        let mut b = 0usize;
        for _ in 0..10_000 {
            match pool.select(&mut rng).unwrap().state.name.as_str() {
                "A" => a += 1,
                "B" => b += 1,
                _ => panic!("unknown key"),
            }
        }
        let frac = a as f64 / (a + b) as f64;
        assert!((0.70..=0.80).contains(&frac), "A fraction was {frac}");
    }

    #[test]
    fn all_keys_cooldown_returns_none() {
        let cfg = test_cfg_with_weights(&[(1, "A"), (1, "B")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let first = pool.select(&mut seeded_rng(1)).unwrap();
        pool.report(&first.hash.clone(), Outcome::rate_limited(), MAX_CD);
        let second = pool.select(&mut seeded_rng(2));
        if let Some(s) = second {
            // Only one of two keys was cooldowned; the other must be selectable.
            pool.report(&s.hash.clone(), Outcome::rate_limited(), MAX_CD);
        }
        let third = pool.select(&mut seeded_rng(3));
        // Both now cooldowned (cooldown ≥ 60s) -> None.
        assert!(third.is_none());
    }

    #[test]
    fn backoff_escalates_on_repeat_429() {
        let cfg = test_cfg_with_weights(&[(1, "A")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let hash = crate::util::key_hash("sk-key-0");
        // 4 reports: 60s, 120s, 240s, then capped at 300s.
        for _ in 0..4 {
            pool.report(&hash, Outcome::rate_limited(), MAX_CD);
        }
        let stats = pool.snapshot_stats();
        let (_, unavailable, _) = stats.get("A").unwrap();
        assert!(unavailable);
        let now = Instant::now();
        let s = pool
            .map
            .get(&(
                crate::config::IMPLICIT_DEPLOYMENT_ID.to_string(),
                hash.clone(),
            ))
            .unwrap();
        assert_eq!(s.backoff_level, 3);
        let remaining = s.next_allowed_at.saturating_duration_since(now).as_secs();
        assert!(
            (280..=300).contains(&remaining),
            "remaining was {remaining}"
        );
    }

    #[test]
    fn resolve_cooldown_honors_retry_after_and_cap() {
        let cap = Duration::from_secs(1800);
        // Hint longer than ladder wins.
        assert_eq!(
            resolve_cooldown(60, Some(Duration::from_secs(300)), cap),
            Duration::from_secs(300)
        );
        // Ladder longer than hint wins.
        assert_eq!(
            resolve_cooldown(240, Some(Duration::from_secs(30)), cap),
            Duration::from_secs(240)
        );
        // Cap clamps an absurd hint.
        assert_eq!(
            resolve_cooldown(60, Some(Duration::from_secs(86_400)), cap),
            Duration::from_secs(1800)
        );
        // No hint -> ladder exactly (legacy behavior).
        assert_eq!(resolve_cooldown(120, None, cap), Duration::from_secs(120));
        // Zero hint never shortens below the ladder.
        assert_eq!(
            resolve_cooldown(60, Some(Duration::ZERO), cap),
            Duration::from_secs(60)
        );
    }

    #[test]
    fn retry_after_extends_cooldown_beyond_ladder() {
        let cfg = test_cfg_with_weights(&[(1, "A")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let hash = crate::util::key_hash("sk-key-0");
        pool.report(
            &hash,
            Outcome::RateLimited {
                retry_after: Some(Duration::from_secs(600)),
            },
            MAX_CD,
        );
        let s = pool
            .map
            .get(&(
                crate::config::IMPLICIT_DEPLOYMENT_ID.to_string(),
                hash.clone(),
            ))
            .unwrap();
        let remaining = s.next_allowed_at.saturating_duration_since(Instant::now());
        assert!(
            remaining > Duration::from_secs(590) && remaining <= Duration::from_secs(600),
            "remaining was {remaining:?}"
        );
        // Level still escalates even though the hint drove the duration.
        assert_eq!(s.backoff_level, 1);
    }

    #[test]
    fn order_deployments_strategies() {
        use crate::config::SelectionStrategy as S;
        // Metric slice aligned with weights: no busy, no samples.
        let none_metrics = |n: usize| vec![(0u64, None); n];

        // Priority = list order.
        assert_eq!(
            order_deployments(
                S::Priority,
                &[5, 1, 1],
                &none_metrics(3),
                0,
                &mut seeded_rng(1)
            ),
            vec![0, 1, 2]
        );
        // Round-robin rotates starting point.
        assert_eq!(
            order_deployments(
                S::RoundRobin,
                &[1, 1, 1],
                &none_metrics(3),
                0,
                &mut seeded_rng(1)
            ),
            vec![0, 1, 2]
        );
        assert_eq!(
            order_deployments(
                S::RoundRobin,
                &[1, 1, 1],
                &none_metrics(3),
                1,
                &mut seeded_rng(1)
            ),
            vec![1, 2, 0]
        );
        assert_eq!(
            order_deployments(
                S::RoundRobin,
                &[1, 1],
                &none_metrics(2),
                3,
                &mut seeded_rng(1)
            ),
            vec![1, 0]
        );
        // Weighted without replacement: heavier deployment tends to
        // come first over many seeded draws (statistical, loose bound).
        let mut firsts = 0usize;
        for seed in 0..200u64 {
            let order = order_deployments(
                S::Weighted,
                &[3, 1],
                &none_metrics(2),
                0,
                &mut seeded_rng(seed),
            );
            assert_eq!(order.len(), 2);
            assert!(order.contains(&0) && order.contains(&1));
            if order[0] == 0 {
                firsts += 1;
            }
        }
        let frac = firsts as f64 / 200.0;
        assert!(
            (0.60..=0.90).contains(&frac),
            "weight 3:1 should lead ~75% of the time, got {frac}"
        );
        // Empty and single inputs are safe.
        assert!(order_deployments(S::Weighted, &[], &[], 0, &mut seeded_rng(1)).is_empty());
        assert_eq!(
            order_deployments(S::Weighted, &[7], &none_metrics(1), 0, &mut seeded_rng(1)),
            vec![0]
        );
    }

    #[test]
    fn order_deployments_metric_strategies() {
        use crate::config::SelectionStrategy as S;

        // least_busy: fewest in-flight first; ties keep list order.
        let busy = vec![(3u64, None), (0u64, None), (1u64, None)];
        assert_eq!(
            order_deployments(S::LeastBusy, &[1, 1, 1], &busy, 0, &mut seeded_rng(1)),
            vec![1, 2, 0]
        );
        let tied = vec![(0u64, None), (0u64, None), (0u64, None)];
        assert_eq!(
            order_deployments(S::LeastBusy, &[1, 1, 1], &tied, 0, &mut seeded_rng(1)),
            vec![0, 1, 2]
        );

        // lowest_latency: lowest EMA first; no sample sorts as 0.
        let lat = vec![(0u64, Some(500)), (0u64, None), (0u64, Some(100))];
        assert_eq!(
            order_deployments(S::LowestLatency, &[1, 1, 1], &lat, 0, &mut seeded_rng(1)),
            vec![1, 2, 0]
        );
        let all_none = vec![(0u64, None), (0u64, None)];
        assert_eq!(
            order_deployments(S::LowestLatency, &[1, 1], &all_none, 0, &mut seeded_rng(1)),
            vec![0, 1]
        );

        // Metrics are ignored by the other strategies (weights
        // still decide): weighted with lopsided metrics still draws
        // by weight over seeds.
        let skewed = vec![(99u64, Some(1)), (0u64, Some(9_999_999))];
        let order = order_deployments(S::Weighted, &[1, 1], &skewed, 0, &mut seeded_rng(3));
        assert_eq!(order.len(), 2);
    }

    #[test]
    fn attempt_guard_tracks_in_flight_and_latency() {
        use std::sync::Arc;
        let cfg = test_cfg_with_weights(&[(1, "A")]);
        let pool = Arc::new(PoolState::new(&cfg));
        let dep = crate::config::IMPLICIT_DEPLOYMENT_ID;

        assert_eq!(pool.deployment_metrics(dep), (0, None));

        // finish(): in-flight returns to 0 and a latency sample lands.
        let guard = pool.begin_attempt(dep);
        assert_eq!(pool.deployment_metrics(dep).0, 1);
        guard.finish();
        let (in_flight, latency) = pool.deployment_metrics(dep);
        assert_eq!(in_flight, 0);
        assert!(latency.is_some(), "first finished attempt seeds the EMA");

        // Drop without finish(): count lowers, no new sample needed
        // (EMA value must be unchanged by the mere drop).
        let before = pool.deployment_metrics(dep).1;
        let guard2 = pool.begin_attempt(dep);
        assert_eq!(pool.deployment_metrics(dep).0, 1);
        drop(guard2);
        assert_eq!(pool.deployment_metrics(dep), (0, before));

        // Two concurrent guards stack.
        let g1 = pool.begin_attempt(dep);
        let g2 = pool.begin_attempt(dep);
        assert_eq!(pool.deployment_metrics(dep).0, 2);
        g1.finish();
        g2.finish();
        assert_eq!(pool.deployment_metrics(dep).0, 0);
    }

    #[test]
    fn circuit_breaker_opens_and_recovers() {
        use crate::config::CircuitConfig;
        let cfg = test_cfg_with_weights(&[(1, "A")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let sel = pool.select(&mut seeded_rng(5)).unwrap();
        let circuit = CircuitConfig {
            failure_threshold: 2,
            open_secs: 30,
        };
        // Transport failures isolate breaker eligibility from per-key
        // retirement (AuthFailed would retire the only key and mask
        // the breaker signal entirely).
        pool.record_deployment_failure(&sel.deployment_id, circuit);
        assert!(pool.has_available(&sel.deployment_id));
        // Second consecutive failure: circuit opens.
        pool.record_deployment_failure(&sel.deployment_id, circuit);
        assert!(!pool.has_available(&sel.deployment_id));
        assert!(pool
            .select_in(&sel.deployment_id, &mut seeded_rng(6))
            .is_none());
        // Success (half-open probe) closes and resets.
        pool.report_in(
            &sel.deployment_id,
            &sel.hash,
            Outcome::Success,
            MAX_CD,
            circuit,
        );
        assert!(pool.has_available(&sel.deployment_id));
        assert!(pool
            .select_in(&sel.deployment_id, &mut seeded_rng(7))
            .is_some());
    }

    #[test]
    fn transport_failure_counts_toward_breaker() {
        use crate::config::CircuitConfig;
        let cfg = test_cfg_with_weights(&[(1, "A")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let circuit = CircuitConfig {
            failure_threshold: 2,
            open_secs: 30,
        };
        let dep = pool
            .select(&mut seeded_rng(3))
            .unwrap()
            .deployment_id
            .clone();
        pool.record_deployment_failure(&dep, circuit);
        assert!(pool.has_available(&dep));
        pool.record_deployment_failure(&dep, circuit);
        assert!(!pool.has_available(&dep));
    }

    #[test]
    fn least_loaded_key_preferred_among_healthy() {
        // provider-model-alias (7a): with one key holding an
        // in-flight attempt, selection must pick the idle key; the
        // counter must fall back on drop.
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[[pool.keys]]
name = "b"
key = "sk-b"
weight = 1
[models.aliases]
"m" = "gpt-4o"
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        // Hold one selected key (in-flight = 1 for that key).
        let held = pool.select(&mut seeded_rng(1)).unwrap();
        let held_name = held.state.name.clone();
        for _ in 0..8 {
            let s = pool.select(&mut seeded_rng(2)).unwrap();
            assert_ne!(
                s.state.name, held_name,
                "selection must avoid the busy key while it holds an attempt"
            );
            drop(s);
        }
        // Releasing the held attempt balances the counter again.
        drop(held);
        let mut names = std::collections::HashSet::new();
        for seed in 0..20u64 {
            if let Some(s) = pool.select(&mut seeded_rng(seed)) {
                names.insert(s.state.name.clone());
                drop(s);
            }
        }
        assert_eq!(names.len(), 2, "both keys selectable when idle: {names:?}");
    }

    #[test]
    fn per_key_concurrency_permit_gates_selection() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
max_concurrency = 1
[models.aliases]
"m" = "gpt-4o"
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let first = pool.select(&mut seeded_rng(1)).unwrap();
        // Permit held by `first`: the only key is now at capacity.
        assert!(pool.select(&mut seeded_rng(2)).is_none());
        let dep_id = first.deployment_id.clone();
        assert!(!pool.has_available(&dep_id));
        // Dropping the snapshot releases the permit.
        drop(first);
        assert!(pool.has_available(&dep_id));
        assert!(pool.select(&mut seeded_rng(3)).is_some());
    }

    #[test]
    fn success_resets_backoff_and_retirement() {
        let cfg = test_cfg_with_weights(&[(1, "A")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let s = pool.select(&mut seeded_rng(7)).unwrap();
        pool.report(&s.hash, Outcome::AuthFailed, MAX_CD);
        pool.report(&s.hash, Outcome::Success, MAX_CD);
        let stats = pool.snapshot_stats();
        let (_, unavailable, retired) = stats.get("A").unwrap();
        assert!(!unavailable && !retired);
    }

    #[test]
    fn probe_reenables_expired_keys() {
        let cfg = test_cfg_with_weights(&[(1, "A")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let s = pool.select(&mut seeded_rng(9)).unwrap();
        pool.report(&s.hash, Outcome::rate_limited(), MAX_CD);

        // Force window to the past to simulate time passing.
        let now = Instant::now();
        pool.map
            .get_mut(&(s.deployment_id.clone(), s.hash.clone()))
            .unwrap()
            .next_allowed_at = now - Duration::from_secs(1);

        let reenabled = pool.probe();
        assert_eq!(reenabled, 1);
        let stats = pool.snapshot_stats();
        assert!(!stats.get("A").unwrap().1);
    }

    #[test]
    fn reset_retirements_clears_long_retire() {
        let cfg = test_cfg_with_weights(&[(1, "A")]);
        let pool = std::sync::Arc::new(PoolState::new(&cfg));
        let s = pool.select(&mut seeded_rng(4)).unwrap();
        pool.report(&s.hash, Outcome::AuthFailed, MAX_CD);
        pool.reset_retirements();
        let stats = pool.snapshot_stats();
        let (_, unavailable, retired) = stats.get("A").unwrap();
        assert!(!unavailable && !retired);
    }
}
