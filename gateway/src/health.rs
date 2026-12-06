use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tracing::{info, warn};

use crate::shutdown;
use crate::state::SharedState;

/// Background probe ticker. Stops when the shared shutdown flag flips
/// (graceful-shutdown change) instead of outliving the server.
pub fn spawn(state: Arc<SharedState>, interval_secs: u64, mut shutdown_rx: watch::Receiver<bool>) {
    tokio::spawn(async move {
        let interval = Duration::from_secs(interval_secs.max(1));
        let mut ticker = tokio::time::interval(interval);
        loop {
            tokio::select! {
                _ = shutdown::wait_for_shutdown(&mut shutdown_rx) => {
                    info!("health probe stopping (shutdown)");
                    break;
                }
                _ = ticker.tick() => {
                    let reenabled = state.config.pool.probe();
                    if reenabled > 0 {
                        info!("health probe re-enabled {reenabled} key(s)");
                    } else {
                        let stats = state.config.pool.snapshot_stats();
                        let busy = stats.values().filter(|(_, u, _)| *u).count();
                        if busy > 0 {
                            warn!("health probe: {busy}/{} keys unavailable", stats.len());
                        }
                    }
                }
            }
        }
    });
}
