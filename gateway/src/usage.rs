//! In-memory usage store, pricing, and budgets (Tahap 4.3).
//!
//! Aggregates are keyed by (client_name, alias, upstream_model) and
//! survive config swaps (process-lifetime history); a process restart
//! starts empty — persistence is the Admin API change's decision
//! (Tahap 4 poin 5), stated here rather than hidden.

use std::collections::VecDeque;
use std::sync::Mutex;

use dashmap::DashMap;

use crate::config::PricingConfig;
use crate::prompt::Usage;

/// Maximum retained recent events (ring buffer for later inspection
/// via Admin API; aggregates are the durable-in-process record).
pub const RECENT_EVENTS_CAP: usize = 1024;

/// One recorded completion (log-safe fields only — never bodies).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageEvent {
    pub client_name: String,
    pub alias: String,
    pub upstream_model: String,
    pub key_name: String,
    pub stream: bool,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub cost_micro_usd: u64,
    pub priced: bool,
}

/// Accumulated counters for one (client, alias, upstream model).
#[derive(Debug, Clone, Default)]
pub struct UsageAggregate {
    pub requests: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    pub cost_micro_usd: u64,
    /// False when any contributing request's model had no price entry.
    pub priced: bool,
}

#[derive(Default)]
pub struct UsageStore {
    aggregates: DashMap<(String, String, String), UsageAggregate>,
    recent: Mutex<VecDeque<UsageEvent>>,
}

impl UsageStore {
    pub fn new() -> UsageStore {
        UsageStore {
            aggregates: DashMap::new(),
            recent: Mutex::new(VecDeque::new()),
        }
    }

    /// Record one completed request. Returns its computed cost.
    pub fn record(&self, event: UsageEvent) -> u64 {
        let cost = event.cost_micro_usd;
        let key = (
            event.client_name.clone(),
            event.alias.clone(),
            event.upstream_model.clone(),
        );
        let mut agg = self.aggregates.entry(key).or_default();
        agg.requests += 1;
        agg.prompt_tokens += event.prompt_tokens.unwrap_or(0);
        agg.completion_tokens += event.completion_tokens.unwrap_or(0);
        agg.total_tokens += event.total_tokens.unwrap_or(0);
        agg.cost_micro_usd += cost;
        if !event.priced {
            agg.priced = false;
        } else if agg.requests == 1 {
            agg.priced = true;
        }
        let mut recent = self.recent.lock().unwrap();
        recent.push_back(event);
        while recent.len() > RECENT_EVENTS_CAP {
            recent.pop_front();
        }
        cost
    }

    /// Total accumulated cost (micro-USD) for one identity.
    pub fn identity_cost(&self, client_name: &str) -> u64 {
        self.aggregates
            .iter()
            .filter(|e| e.key().0 == client_name)
            .map(|e| e.value().cost_micro_usd)
            .sum()
    }

    /// Snapshot of all aggregates (for metrics/admin reads).
    pub fn snapshot(&self) -> Vec<((String, String, String), UsageAggregate)> {
        self.aggregates
            .iter()
            .map(|e| (e.key().clone(), e.value().clone()))
            .collect()
    }

    /// Most recent events, oldest first.
    pub fn recent(&self) -> Vec<UsageEvent> {
        self.recent.lock().unwrap().iter().cloned().collect()
    }
}

/// Compute one request's cost in micro-USD:
/// `ceil(prompt/1000)*prompt_price + ceil(completion/1000)*completion_price`.
/// Returns (cost, priced). Unpriced model → (0, false).
/// Zero-token components cost zero regardless of price.
pub fn cost_for(usage: &Usage, pricing: &PricingConfig, upstream_model: &str) -> (u64, bool) {
    let Some(price) = pricing.get(upstream_model) else {
        return (0, false);
    };
    let ceil_k = |tokens: Option<u64>| -> u64 {
        match tokens {
            None | Some(0) => 0,
            Some(t) => t.div_ceil(1000),
        }
    };
    let cost = ceil_k(usage.prompt_tokens) * price.prompt_per_1k_micro_usd
        + ceil_k(usage.completion_tokens) * price.completion_per_1k_micro_usd;
    (cost, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pricing() -> PricingConfig {
        let mut p = PricingConfig::new();
        p.insert(
            "m1".to_string(),
            crate::config::ModelPrice {
                prompt_per_1k_micro_usd: 1500,
                completion_per_1k_micro_usd: 2000,
            },
        );
        p
    }

    fn usage(p: u64, c: u64) -> Usage {
        Usage {
            prompt_tokens: Some(p),
            completion_tokens: Some(c),
            total_tokens: Some(p + c),
        }
    }

    fn event(client: &str, model: &str, cost: u64, priced: bool) -> UsageEvent {
        UsageEvent {
            client_name: client.to_string(),
            alias: "alias".to_string(),
            upstream_model: model.to_string(),
            key_name: "k1".to_string(),
            stream: false,
            prompt_tokens: Some(1000),
            completion_tokens: Some(500),
            total_tokens: Some(1500),
            cost_micro_usd: cost,
            priced,
        }
    }

    #[test]
    fn cost_computation_and_rounding() {
        let p = pricing();
        // Exact thousands.
        assert_eq!(cost_for(&usage(1000, 1000), &p, "m1"), (3500, true));
        // Ceil per component: 1 prompt token still bills a whole 1k unit.
        assert_eq!(cost_for(&usage(1, 1), &p, "m1"), (3500, true));
        // Zero tokens cost zero.
        assert_eq!(cost_for(&usage(0, 0), &p, "m1"), (0, true));
        // Missing completion counts as zero for that component.
        let u = Usage {
            prompt_tokens: Some(2000),
            completion_tokens: None,
            total_tokens: None,
        };
        assert_eq!(cost_for(&u, &p, "m1"), (3000, true));
        // Unpriced model.
        assert_eq!(cost_for(&usage(1000, 1000), &p, "nope"), (0, false));
    }

    #[test]
    fn store_aggregates_and_budget_sum() {
        let store = UsageStore::new();
        store.record(event("alice", "m1", 3500, true));
        store.record(event("alice", "m1", 3500, true));
        store.record(event("alice", "m2", 0, false));
        store.record(event("bob", "m1", 100, true));
        assert_eq!(store.identity_cost("alice"), 7000);
        assert_eq!(store.identity_cost("bob"), 100);
        assert_eq!(store.identity_cost("nobody"), 0);
        let snap = store.snapshot();
        assert_eq!(snap.len(), 3);
        let alice_m1 = snap
            .iter()
            .find(|(k, _)| k.0 == "alice" && k.2 == "m1")
            .unwrap();
        assert_eq!(alice_m1.1.requests, 2);
        assert_eq!(alice_m1.1.total_tokens, 3000);
        assert!(alice_m1.1.priced);
        let alice_m2 = snap
            .iter()
            .find(|(k, _)| k.0 == "alice" && k.2 == "m2")
            .unwrap();
        assert!(!alice_m2.1.priced);
        assert_eq!(store.recent().len(), 4);
    }
}
