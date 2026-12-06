//! Generic webhook exporter for usage records (telemetry-webhook
//! change, Tahap 4 poin 8 langkah pertama).
//!
//! Fire-and-forget by design: the request path only ever does a
//! bounded `try_send`; a background task POSTs each event with the
//! configured timeout. Full queue → drop + count (logged rarely),
//! never a blocked or failed client request. Payloads contain names
//! and numbers only — never bodies, prompts, or secrets.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::mpsc;
use tracing::warn;

use crate::usage::UsageEvent;

/// Bounded queue + drop accounting for the background exporter.
pub struct TelemetryQueue {
    tx: mpsc::Sender<UsageEvent>,
    dropped: AtomicU64,
}

impl TelemetryQueue {
    pub fn new(capacity: usize) -> (TelemetryQueue, mpsc::Receiver<UsageEvent>) {
        let (tx, rx) = mpsc::channel(capacity.max(1));
        (
            TelemetryQueue {
                tx,
                dropped: AtomicU64::new(0),
            },
            rx,
        )
    }

    /// Non-blocking enqueue. Returns false when the queue is full
    /// (event dropped and counted).
    pub fn enqueue(&self, event: UsageEvent) -> bool {
        match self.tx.try_send(event) {
            Ok(()) => true,
            Err(_) => {
                let n = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
                if n % 1000 == 1 {
                    warn!("telemetry webhook queue full; dropped {n} events so far");
                }
                false
            }
        }
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

fn event_json(e: &UsageEvent) -> serde_json::Value {
    serde_json::json!({
        "ts_unix": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        "client_name": e.client_name,
        "alias": e.alias,
        "upstream_model": e.upstream_model,
        "key_name": e.key_name,
        "stream": e.stream,
        "prompt_tokens": e.prompt_tokens,
        "completion_tokens": e.completion_tokens,
        "total_tokens": e.total_tokens,
        "cost_micro_usd": e.cost_micro_usd,
        "priced": e.priced,
    })
}

/// Spawn the background sender. Ends when `rx` closes (all senders
/// dropped) — the caller keeps the TelemetryQueue in AppConfig and
/// the task naturally ends with the process via the runtime.
pub fn spawn_exporter(
    client: reqwest::Client,
    url: String,
    timeout: Duration,
    mut rx: mpsc::Receiver<UsageEvent>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            let payload = event_json(&event);
            let send = client.post(&url).json(&payload).timeout(timeout).send();
            match send.await {
                Ok(resp) if resp.status().is_success() => {}
                Ok(resp) => {
                    warn!("telemetry webhook answered {}", resp.status());
                }
                Err(e) => {
                    warn!("telemetry webhook delivery failed: {e}");
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev() -> UsageEvent {
        UsageEvent {
            client_name: "alice".to_string(),
            alias: "fast".to_string(),
            upstream_model: "m1".to_string(),
            key_name: "k1".to_string(),
            stream: false,
            prompt_tokens: Some(10),
            completion_tokens: Some(5),
            total_tokens: Some(15),
            cost_micro_usd: 3500,
            priced: true,
        }
    }

    #[test]
    fn queue_drops_when_full_without_blocking() {
        let (q, mut rx) = TelemetryQueue::new(2);
        assert!(q.enqueue(ev()));
        assert!(q.enqueue(ev()));
        assert!(!q.enqueue(ev()), "third enqueue must drop, not block");
        assert_eq!(q.dropped(), 1);
        assert_eq!(rx.try_recv().unwrap().client_name, "alice");
        assert!(q.enqueue(ev()), "slot freed after recv");
    }

    #[test]
    fn event_json_shape_has_no_body_fields() {
        let v = event_json(&ev());
        let obj = v.as_object().unwrap();
        assert!(!obj.contains_key("body"));
        assert!(!obj.contains_key("prompt"));
        assert_eq!(obj["cost_micro_usd"], 3500);
        assert_eq!(obj["total_tokens"], 15);
    }
}
