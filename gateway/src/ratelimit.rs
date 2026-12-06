//! Per-client rate limiting (Tahap 4.2): token buckets for RPM/TPM and
//! a concurrency semaphore, keyed by authenticated client identity.
//!
//! Buckets are pure with respect to time: callers pass `now`, which
//! makes refill behavior deterministically unit-testable. State lives
//! in `AppConfig` (rebuilt from the config snapshot on swap; buckets
//! for identities that still exist are kept).

use std::sync::Arc;
use std::time::Instant;

use dashmap::DashMap;
use tokio::sync::Semaphore;

use crate::config::RateLimitConfig;

/// Classic token bucket with continuous refill.
#[derive(Debug, Clone)]
pub struct TokenBucket {
    capacity: f64,
    refill_per_sec: f64,
    tokens: f64,
    last: Instant,
}

impl TokenBucket {
    pub fn new(capacity: u64, per_minute: u64, now: Instant) -> TokenBucket {
        TokenBucket {
            capacity: capacity as f64,
            refill_per_sec: per_minute as f64 / 60.0,
            tokens: capacity as f64,
            last: now,
        }
    }

    fn refill(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        if elapsed > 0.0 {
            self.tokens = (self.tokens + elapsed * self.refill_per_sec).min(self.capacity);
            self.last = now;
        }
    }

    /// Try to take `n` tokens. Ok(remaining) or Err(seconds until enough).
    pub fn try_take(&mut self, n: f64, now: Instant) -> Result<f64, u64> {
        self.refill(now);
        if self.tokens >= n {
            self.tokens -= n;
            Ok(self.tokens)
        } else {
            let deficit = n - self.tokens;
            let wait = if self.refill_per_sec > 0.0 {
                (deficit / self.refill_per_sec).ceil() as u64
            } else {
                60
            };
            Err(wait.max(1))
        }
    }

    /// Deduct without checking (TPM post-hoc accounting): tokens may go
    /// negative internally via clamping at zero — the deficit simply
    /// delays future takes through refill.
    pub fn deduct(&mut self, n: f64, now: Instant) {
        self.refill(now);
        self.tokens = (self.tokens - n).max(0.0);
    }

    pub fn available(&mut self, now: Instant) -> f64 {
        self.refill(now);
        self.tokens
    }

    pub fn capacity(&self) -> u64 {
        self.capacity as u64
    }
}

struct IdentityBuckets {
    rpm: Option<TokenBucket>,
    tpm: Option<TokenBucket>,
    semaphore: Option<Arc<Semaphore>>,
}

/// Rate limiter state for all client identities.
pub struct RateLimiter {
    by_identity: DashMap<String, std::sync::Mutex<IdentityBuckets>>,
}

impl RateLimiter {
    pub fn new() -> RateLimiter {
        RateLimiter {
            by_identity: DashMap::new(),
        }
    }

    /// Run `f` with the identity's buckets locked, creating them
    /// lazily from `cfg` on first sight.
    fn with_buckets<R>(
        &self,
        name: &str,
        cfg: &RateLimitConfig,
        now: Instant,
        f: impl FnOnce(&mut IdentityBuckets) -> R,
    ) -> R {
        let mut entry = self.by_identity.entry(name.to_string()).or_insert_with(|| {
            std::sync::Mutex::new(IdentityBuckets {
                rpm: cfg.requests_per_minute.map(|c| TokenBucket::new(c, c, now)),
                tpm: cfg.tokens_per_minute.map(|c| TokenBucket::new(c, c, now)),
                semaphore: cfg
                    .max_concurrency
                    .map(|c| Arc::new(Semaphore::new(c.max(1) as usize))),
            })
        });
        // The DashMap entry itself is exclusively borrowed here, so
        // `Mutex::get_mut` reaches the contents without locking.
        let buckets = entry.value_mut().get_mut().unwrap();
        f(buckets)
    }

    /// Take one RPM token. Ok(remaining) / Err(retry_after_secs).
    /// Unlimited identities always succeed with remaining = u64::MAX-ish
    /// sentinel handled by callers via `has_limits` checks.
    pub fn take_request(
        &self,
        name: &str,
        cfg: &RateLimitConfig,
        now: Instant,
    ) -> Result<RateSnapshot, u64> {
        self.with_buckets(name, cfg, now, |buckets| {
            let mut snap = RateSnapshot {
                limit_requests: cfg.requests_per_minute,
                limit_tokens: cfg.tokens_per_minute,
                ..Default::default()
            };
            if let Some(bucket) = &mut buckets.rpm {
                match bucket.try_take(1.0, now) {
                    Ok(remaining) => {
                        snap.remaining_requests = Some(remaining.floor() as u64);
                    }
                    Err(wait) => return Err(wait),
                }
            }
            if let Some(bucket) = &mut buckets.tpm {
                snap.remaining_tokens = Some(bucket.available(now).floor() as u64);
            }
            Ok(snap)
        })
    }

    /// Try to acquire a concurrency permit for this identity.
    /// None returned when unlimited.
    pub fn try_acquire_concurrency(
        &self,
        name: &str,
        cfg: &RateLimitConfig,
        now: Instant,
    ) -> Result<Option<tokio::sync::OwnedSemaphorePermit>, u64> {
        self.with_buckets(name, cfg, now, |buckets| match &buckets.semaphore {
            None => Ok(None),
            Some(sem) => match sem.clone().try_acquire_owned() {
                Ok(p) => Ok(Some(p)),
                Err(_) => Err(1),
            },
        })
    }

    /// Deduct TPM after a completed request's usage is known.
    pub fn deduct_tokens(&self, name: &str, cfg: &RateLimitConfig, tokens: u64, now: Instant) {
        if cfg.tokens_per_minute.is_none() || tokens == 0 {
            return;
        }
        self.with_buckets(name, cfg, now, |buckets| {
            if let Some(bucket) = &mut buckets.tpm {
                bucket.deduct(tokens as f64, now);
            }
        });
    }

    /// Current snapshot for headers (best effort; creates buckets lazily).
    pub fn snapshot(&self, name: &str, cfg: &RateLimitConfig, now: Instant) -> RateSnapshot {
        self.with_buckets(name, cfg, now, |buckets| RateSnapshot {
            limit_requests: cfg.requests_per_minute,
            remaining_requests: buckets
                .rpm
                .as_mut()
                .map(|b| b.available(now).floor() as u64),
            limit_tokens: cfg.tokens_per_minute,
            remaining_tokens: buckets
                .tpm
                .as_mut()
                .map(|b| b.available(now).floor() as u64),
        })
    }

    /// Drop identities that no longer exist in config (called on swap).
    pub fn retain(&self, keep: &std::collections::HashSet<String>) {
        let stale: Vec<String> = self
            .by_identity
            .iter()
            .filter(|e| !keep.contains(e.key().as_str()))
            .map(|e| e.key().clone())
            .collect();
        for name in stale {
            self.by_identity.remove(&name);
        }
    }
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

/// Header snapshot of an identity's current limits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RateSnapshot {
    pub limit_requests: Option<u64>,
    pub remaining_requests: Option<u64>,
    pub limit_tokens: Option<u64>,
    pub remaining_tokens: Option<u64>,
}

impl RateSnapshot {
    pub fn has_limits(&self) -> bool {
        self.limit_requests.is_some() || self.limit_tokens.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RateLimitConfig;

    fn cfg(rpm: Option<u64>, tpm: Option<u64>, conc: Option<u32>) -> RateLimitConfig {
        RateLimitConfig {
            requests_per_minute: rpm,
            tokens_per_minute: tpm,
            max_concurrency: conc,
        }
    }

    #[test]
    fn bucket_take_and_refill() {
        let t0 = Instant::now();
        let mut b = TokenBucket::new(2, 2, t0);
        assert!(b.try_take(1.0, t0).is_ok());
        assert!(b.try_take(1.0, t0).is_ok());
        let err = b.try_take(1.0, t0).unwrap_err();
        assert!((1..=60).contains(&err), "retry-after was {err}");
        // 30s at 2/min refills exactly 1 token.
        let t1 = t0 + std::time::Duration::from_secs(30);
        assert!(b.try_take(1.0, t1).is_ok());
        assert!(b.try_take(1.0, t1).is_err());
        // Full minute refills to capacity, never above.
        let t2 = t0 + std::time::Duration::from_secs(600);
        assert_eq!(b.available(t2), 2.0);
    }

    #[test]
    fn limiter_rpm_and_concurrency() {
        let limiter = RateLimiter::new();
        let now = Instant::now();
        let conf = cfg(Some(2), None, Some(1));
        assert!(limiter.take_request("alice", &conf, now).is_ok());
        assert!(limiter.take_request("alice", &conf, now).is_ok());
        assert!(limiter.take_request("alice", &conf, now).is_err());
        // Other identity unaffected.
        assert!(limiter
            .take_request("bob", &cfg(Some(2), None, None), now)
            .is_ok());
        // Concurrency permit: first ok, second rejected until dropped.
        let permit = limiter
            .try_acquire_concurrency("alice", &conf, now)
            .unwrap()
            .expect("first permit");
        assert!(limiter
            .try_acquire_concurrency("alice", &conf, now)
            .is_err());
        drop(permit);
        assert!(limiter
            .try_acquire_concurrency("alice", &conf, now)
            .unwrap()
            .is_some());
    }

    #[test]
    fn tpm_deduct_affects_snapshot() {
        let limiter = RateLimiter::new();
        let now = Instant::now();
        let conf = cfg(None, Some(100), None);
        let snap = limiter.snapshot("carol", &conf, now);
        assert_eq!(snap.limit_tokens, Some(100));
        assert_eq!(snap.remaining_tokens, Some(100));
        limiter.deduct_tokens("carol", &conf, 30, now);
        let snap = limiter.snapshot("carol", &conf, now);
        assert_eq!(snap.remaining_tokens, Some(70));
    }
}
