mod config;

use crate::services::rate_limiter::FixedWindowRateLimiter;
use crate::services::webhook::BlockedWebhook;
use std::sync::{Arc, Mutex};

pub use config::Config;

/// State shared by all Axum request handlers.
pub struct AppState {
    pub limiter: Mutex<FixedWindowRateLimiter>,
    pub blocked_webhook: Option<BlockedWebhook>,
}

impl AppState {
    /// Creates application state from the limiter and optional webhook.
    ///
    /// # Arguments
    ///
    /// * `limiter` - In-memory fixed-window limiter.
    /// * `blocked_webhook` - Optional non-blocking notification sender.
    ///
    /// # Returns
    ///
    /// Application state ready to share with Axum handlers.
    #[must_use]
    pub fn new(limiter: FixedWindowRateLimiter, blocked_webhook: Option<BlockedWebhook>) -> Self {
        Self {
            limiter: Mutex::new(limiter),
            blocked_webhook,
        }
    }
}

/// Reference-counted application state shared by Axum handlers.
pub type SharedState = Arc<AppState>;
