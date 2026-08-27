use crate::{models::SharedState, services::rate_limiter::CheckResult};
use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    routing::get,
};
use std::{
    net::Ipv4Addr,
    time::{SystemTime, UNIX_EPOCH},
};

/// Builds the HTTP router for the service.
///
/// # Arguments
///
/// * `state` - Shared limiter and optional webhook state.
///
/// # Returns
///
/// An Axum router containing the `/check` and `/health` routes.
pub fn router(state: SharedState) -> Router {
    Router::new()
        .route("/check/{ip}", get(check))
        .route("/health", get(health))
        .with_state(state)
}

/// Applies the rate limit for an IPv4 address supplied by a trusted backend.
///
/// # Arguments
///
/// * `State(state)` - Shared application state.
/// * `Path(ip)` - Client IPv4 address supplied in the URL path.
///
/// # Returns
///
/// `200 OK` when allowed or observing, `429 Too Many Requests` when over the
/// limit in enforce mode, or an error status when the supplied address or
/// process state is invalid.
async fn check(
    State(state): State<SharedState>,
    Path(ip): Path<Ipv4Addr>,
) -> (StatusCode, &'static str) {
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "system clock error\n");
    };

    let result = {
        let Ok(mut limiter) = state.limiter.lock() else {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "rate limiter unavailable\n",
            );
        };
        limiter.check_result(ip, now.as_secs())
    };

    let over_limit_response = || {
        if state.mode.enforces() {
            (StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded\n")
        } else {
            (StatusCode::OK, "OK\n")
        }
    };

    match result {
        CheckResult::Allowed => (StatusCode::OK, "OK\n"),
        CheckResult::NewlyBlocked => {
            if let Some(webhook) = &state.blocked_webhook {
                webhook.notify(ip);
            }
            over_limit_response()
        }
        CheckResult::Blocked => over_limit_response(),
    }
}

/// Reports that the process is healthy without consuming rate-limit quota.
///
/// # Returns
///
/// Always returns `200 OK`.
async fn health() -> (StatusCode, &'static str) {
    (StatusCode::OK, "OK\n")
}
