//! Cooperative process shutdown (graceful-shutdown change).
//!
//! One `watch<bool>` channel is the single "please stop" signal shared
//! by the HTTP server (`with_graceful_shutdown`), the config watcher,
//! and the health probe. OS termination signals flip the channel.

use tokio::sync::watch;

/// Sender/receiver pair for the process-wide stop flag.
pub fn channel() -> (watch::Sender<bool>, watch::Receiver<bool>) {
    watch::channel(false)
}

/// Flip the stop flag (idempotent).
pub fn trigger(tx: &watch::Sender<bool>) {
    let _ = tx.send(true);
}

/// True once shutdown has been triggered.
pub fn is_triggered(rx: &watch::Receiver<bool>) -> bool {
    *rx.borrow()
}

/// Wait until the stop flag flips. Returns immediately if already set.
pub async fn wait_for_shutdown(rx: &mut watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    let _ = rx.changed().await;
}

/// The future handed to `axum::serve(...).with_graceful_shutdown(...)`:
/// resolves on the first of {stop channel flipped, SIGINT/SIGTERM}.
/// Resolving also flips the channel so background tasks wind down.
pub async fn shutdown_signal(mut rx: watch::Receiver<bool>, tx: watch::Sender<bool>) {
    let from_channel = async {
        wait_for_shutdown(&mut rx).await;
    };
    #[cfg(unix)]
    let fut = async {
        tokio::select! {
            _ = from_channel => {}
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm() => {}
        }
    };
    #[cfg(not(unix))]
    let fut = async {
        tokio::select! {
            _ = from_channel => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    };
    fut.await;
    trigger(&tx);
}

#[cfg(unix)]
async fn sigterm() {
    use tokio::signal::unix::{signal, SignalKind};
    match signal(SignalKind::terminate()) {
        Ok(mut s) => {
            s.recv().await;
        }
        Err(_) => futures_util::future::pending::<()>().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn trigger_and_wait_roundtrip() {
        let (tx, mut rx) = channel();
        assert!(!is_triggered(&rx));
        let waiter = tokio::spawn(async move { wait_for_shutdown(&mut rx).await });
        tokio::task::yield_now().await;
        trigger(&tx);
        tokio::time::timeout(std::time::Duration::from_secs(2), waiter)
            .await
            .expect("waiter should finish after trigger")
            .expect("waiter task panicked");
        assert!(is_triggered(&tx.subscribe()));
    }

    #[tokio::test]
    async fn wait_returns_immediately_when_already_triggered() {
        let (tx, mut rx) = channel();
        trigger(&tx);
        tokio::time::timeout(
            std::time::Duration::from_millis(200),
            wait_for_shutdown(&mut rx),
        )
        .await
        .expect("should resolve immediately");
    }
}
