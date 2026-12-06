use std::sync::Arc;

use crate::config::AppConfig;

/// Root application state shared across handlers and background tasks.
/// The HTTP client lives inside `AppConfig` (reload-client change) so
/// config, pool, and client always swap as one consistent unit.
pub struct SharedState {
    pub config: Arc<AppConfig>,
    /// Admin API state (audit ring; admin-api change).
    pub admin: Arc<crate::admin::AdminState>,
}

impl SharedState {
    pub fn new(config: Arc<AppConfig>) -> SharedState {
        SharedState {
            config,
            admin: Arc::new(crate::admin::AdminState::new()),
        }
    }
}
