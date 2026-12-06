//! Exact-match response cache (Tahap 4.6): in-memory, TTL + bounded
//! size with simple insertion-order eviction. Only non-streaming 2xx
//! responses are ever stored (enforced by the caller); keys are
//! SHA-256 over (path, deployment_id, final upstream body) so an
//! entry is only ever served for a byte-identical upstream request.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use dashmap::DashMap;
use sha2::{Digest, Sha256};

/// One cached response, ready to replay verbatim (model already
/// rewritten to the client alias by the storing path).
#[derive(Debug, Clone)]
pub struct CachedResponse {
    pub status: u16,
    pub headers: Vec<(String, axum::http::HeaderValue)>,
    pub body: Vec<u8>,
    pub stored_at: Instant,
}

pub struct ResponseCache {
    entries: DashMap<String, CachedResponse>,
    order: Mutex<VecDeque<String>>,
    ttl: Duration,
    max_entries: usize,
}

impl ResponseCache {
    pub fn new(ttl: Duration, max_entries: usize) -> ResponseCache {
        ResponseCache {
            entries: DashMap::new(),
            order: Mutex::new(VecDeque::new()),
            ttl,
            max_entries: max_entries.max(1),
        }
    }

    /// Cache key for one upstream attempt.
    pub fn key_for(path: &str, deployment_id: &str, body: &serde_json::Value) -> String {
        let mut h = Sha256::new();
        h.update(path.as_bytes());
        h.update(b"\0");
        h.update(deployment_id.as_bytes());
        h.update(b"\0");
        // Canonical-enough serialization: serde_json Value's Display is
        // deterministic for a given parsed structure (map order is
        // insertion order from parsing, stable for identical inputs).
        h.update(body.to_string().as_bytes());
        hex::encode(h.finalize())
    }

    pub fn get(&self, key: &str, now: Instant) -> Option<CachedResponse> {
        let entry = self.entries.get(key)?;
        if now.saturating_duration_since(entry.stored_at) >= self.ttl {
            drop(entry);
            self.entries.remove(key);
            return None;
        }
        Some(entry.value().clone())
    }

    pub fn put(&self, key: String, resp: CachedResponse) {
        let is_new = !self.entries.contains_key(&key);
        self.entries.insert(key.clone(), resp);
        let mut order = self.order.lock().unwrap();
        order.push_back(key);
        if is_new {
            while self.entries.len() > self.max_entries {
                match order.pop_front() {
                    Some(old) => {
                        self.entries.remove(&old);
                    }
                    None => break,
                }
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Semantic cache (Tahap 7c): per-(client, alias) partitions of
// embedding vectors with cosine lookup. Deliberately separate from
// the exact-match cache above: entries are keyed by partition, and
// a lookup returns the best-scoring live entry at/above threshold.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct SemanticEntry {
    /// L2-normalized embedding.
    vector: Vec<f32>,
    response: CachedResponse,
    ttl: Duration,
}

/// Partition key for the semantic cache: never crosses clients.
pub fn semantic_partition(client: &str, alias: &str) -> String {
    format!("{client}\u{1f}{alias}")
}

/// L2-normalize; the zero vector stays zero (never matches).
fn normalize(v: &[f32]) -> Vec<f32> {
    let norm = v
        .iter()
        .map(|x| (*x as f64) * (*x as f64))
        .sum::<f64>()
        .sqrt();
    if norm == 0.0 || !norm.is_finite() {
        return vec![0.0; v.len()];
    }
    v.iter().map(|x| (*x as f64 / norm) as f32).collect()
}

fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (*x as f64) * (*y as f64))
        .sum()
}

/// In-memory semantic cache: global insertion-order eviction at
/// `max_entries` (counted across partitions, like the exact cache).
pub struct SemanticCache {
    entries: DashMap<String, Vec<SemanticEntry>>,
    order: Mutex<VecDeque<String>>,
    max_entries: usize,
}

impl SemanticCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: DashMap::new(),
            order: Mutex::new(VecDeque::new()),
            max_entries: max_entries.max(1),
        }
    }

    fn total(&self) -> usize {
        self.entries.iter().map(|e| e.value().len()).sum()
    }

    /// Best live entry in the partition at/above `threshold`
    /// (cosine over normalized vectors = dot product).
    /// Expired entries are pruned opportunistically.
    pub fn lookup(
        &self,
        partition: &str,
        query: &[f32],
        threshold: f64,
        now: Instant,
    ) -> Option<CachedResponse> {
        let q = normalize(query);
        let mut best: Option<(f64, CachedResponse)> = None;
        if let Some(mut entries) = self.entries.get_mut(partition) {
            entries.retain(|e| now.saturating_duration_since(e.response.stored_at) < e.ttl);
            for entry in entries.iter() {
                let score = dot(&q, &entry.vector);
                if score >= threshold && best.as_ref().is_none_or(|(b, _)| score > *b) {
                    best = Some((score, entry.response.clone()));
                }
            }
        }
        best.map(|(_, r)| r)
    }

    /// Store `response` under `vector` (normalized here) in the
    /// partition with the entry's own TTL.
    pub fn put(&self, partition: &str, vector: Vec<f32>, response: CachedResponse, ttl: Duration) {
        let vector = normalize(&vector);
        self.entries
            .entry(partition.to_string())
            .or_default()
            .push(SemanticEntry {
                vector,
                response,
                ttl,
            });
        let mut order = self.order.lock().unwrap();
        order.push_back(partition.to_string());
        while self.total() > self.max_entries {
            match order.pop_front() {
                Some(old_partition) => {
                    if let Some(mut entries) = self.entries.get_mut(&old_partition) {
                        // Oldest entry in that partition is at the front
                        // (insertion order); pop() would evict the newest.
                        if !entries.is_empty() {
                            entries.remove(0);
                        }
                    }
                }
                None => break,
            }
        }
    }

    pub fn len(&self) -> usize {
        self.total()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resp(body: &str) -> CachedResponse {
        CachedResponse {
            status: 200,
            headers: vec![(
                "content-type".to_string(),
                axum::http::HeaderValue::from_static("application/json"),
            )],
            body: body.as_bytes().to_vec(),
            stored_at: Instant::now(),
        }
    }

    #[test]
    fn put_get_expire_and_evict() {
        let cache = ResponseCache::new(Duration::from_secs(60), 2);
        let t0 = Instant::now();
        let k1 = ResponseCache::key_for("chat/completions", "d1", &serde_json::json!({"a": 1}));
        let k2 = ResponseCache::key_for("chat/completions", "d1", &serde_json::json!({"a": 2}));
        let k3 = ResponseCache::key_for("chat/completions", "d2", &serde_json::json!({"a": 1}));
        assert_ne!(k1, k2);
        assert_ne!(k1, k3);

        let mut r1 = resp("one");
        r1.stored_at = t0;
        cache.put(k1.clone(), r1);
        let hit = cache.get(&k1, t0 + Duration::from_secs(10)).unwrap();
        assert_eq!(hit.body, b"one");
        // Expired after TTL.
        assert!(cache.get(&k1, t0 + Duration::from_secs(61)).is_none());

        // Capacity eviction (max 2): k1 expired away above; inserting
        // k2 and k3 fills the cache, and a fourth distinct key evicts
        // the oldest live insertion (k2).
        let k4 = ResponseCache::key_for("chat/completions", "d2", &serde_json::json!({"a": 2}));
        let mut r2 = resp("two");
        r2.stored_at = t0;
        cache.put(k2.clone(), r2);
        assert!(cache.get(&k2, t0).is_some());
        let mut r3 = resp("three");
        r3.stored_at = t0;
        cache.put(k3.clone(), r3);
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&k2, t0).is_some());
        let mut r4 = resp("four");
        r4.stored_at = t0;
        cache.put(k4.clone(), r4);
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&k2, t0).is_none(), "oldest key must be evicted");
        assert!(cache.get(&k3, t0).is_some());
        assert!(cache.get(&k4, t0).is_some());
    }

    fn sem_resp(body: &str, at: Instant) -> CachedResponse {
        CachedResponse {
            status: 200,
            headers: vec![(
                "content-type".to_string(),
                axum::http::HeaderValue::from_static("application/json"),
            )],
            body: body.as_bytes().to_vec(),
            stored_at: at,
        }
    }

    #[test]
    fn semantic_lookup_cosine_threshold_and_partitions() {
        let t0 = Instant::now();
        let cache = SemanticCache::new(16);
        let part_a = semantic_partition("alice", "fast");
        let part_b = semantic_partition("bob", "fast");
        cache.put(
            &part_a,
            vec![1.0, 0.0],
            sem_resp("answer-a", t0),
            Duration::from_secs(60),
        );

        // Identical direction (scaled) -> cosine 1 hit.
        let hit = cache.lookup(&part_a, &[3.0, 0.0], 0.95, t0).unwrap();
        assert_eq!(hit.body, b"answer-a");
        // Orthogonal -> cosine 0, below threshold.
        assert!(cache.lookup(&part_a, &[0.0, 1.0], 0.95, t0).is_none());
        // Zero vector never matches.
        assert!(cache.lookup(&part_a, &[0.0, 0.0], 0.95, t0).is_none());
        // Other client partition is isolated even at cosine 1.
        assert!(cache.lookup(&part_b, &[1.0, 0.0], 0.95, t0).is_none());
        // Expired entries are gone (TTL was 60s).
        assert!(cache
            .lookup(&part_a, &[1.0, 0.0], 0.95, t0 + Duration::from_secs(61))
            .is_none());
    }

    #[test]
    fn semantic_best_match_and_eviction() {
        let t0 = Instant::now();
        let cache = SemanticCache::new(2);
        let p = semantic_partition("alice", "fast");
        cache.put(
            &p,
            vec![1.0, 0.0],
            sem_resp("x-axis", t0),
            Duration::from_secs(60),
        );
        cache.put(
            &p,
            vec![0.0, 1.0],
            sem_resp("y-axis", t0),
            Duration::from_secs(60),
        );
        // Near y-axis wins over x-axis for a mostly-y query.
        let hit = cache.lookup(&p, &[0.1, 1.0], 0.5, t0).unwrap();
        assert_eq!(hit.body, b"y-axis");
        // Third insert evicts the oldest (x-axis).
        cache.put(
            &p,
            vec![1.0, 1.0],
            sem_resp("diag", t0),
            Duration::from_secs(60),
        );
        assert_eq!(cache.len(), 2);
        let hit = cache.lookup(&p, &[1.0, 0.0], 0.5, t0).unwrap();
        assert_eq!(
            hit.body, b"diag",
            "x-axis evicted; diagonal is the best left"
        );
    }
}
