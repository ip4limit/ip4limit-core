use axum::{Router, extract::State, http::StatusCode, routing::post};
use ip4limit::{
    controllers,
    models::{AppState, Mode},
    services::{rate_limiter::FixedWindowRateLimiter, webhook::BlockedWebhook},
};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio::{sync::mpsc, task::JoinHandle, time::timeout};

/// Running local HTTP server that is stopped when its test ends.
struct TestServer {
    address: SocketAddr,
    task: JoinHandle<()>,
}

impl Drop for TestServer {
    /// Stops the local server.
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Starts an Axum router on an available IPv4 loopback port.
///
/// # Arguments
///
/// * `app` - Router to serve.
///
/// # Returns
///
/// A running test server and its resolved socket address.
async fn start_server(app: Router) -> TestServer {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test listener should bind");
    let address = listener
        .local_addr()
        .expect("test listener should have an address");
    let task = tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("test server should run");
    });
    TestServer { address, task }
}

/// Starts ip4limit with the requested limit and optional webhook.
///
/// # Arguments
///
/// * `limit` - Requests allowed per address.
/// * `webhook` - Optional blocked-IP callback sender.
///
/// # Returns
///
/// A running ip4limit test server using a 60-second window.
async fn start_ip4limit(limit: u64, webhook: Option<BlockedWebhook>) -> TestServer {
    start_ip4limit_with_mode(limit, webhook, Mode::Enforce).await
}

/// Starts ip4limit with an explicit enforcement mode.
async fn start_ip4limit_with_mode(
    limit: u64,
    webhook: Option<BlockedWebhook>,
    mode: Mode,
) -> TestServer {
    let limiter = FixedWindowRateLimiter::new(limit, 60);
    let state = Arc::new(AppState::with_mode(limiter, webhook, mode));
    start_server(controllers::router(state)).await
}

/// Calls a URL and returns only its HTTP status.
///
/// # Arguments
///
/// * `client` - Reusable HTTP client.
/// * `url` - Local test URL.
///
/// # Returns
///
/// The response status.
async fn get_status(client: &reqwest::Client, url: &str) -> StatusCode {
    client
        .get(url)
        .send()
        .await
        .expect("local request should succeed")
        .status()
}

/// Receives a callback body for webhook assertions.
///
/// # Arguments
///
/// * `sender` - Channel used by the test to observe callbacks.
/// * `body` - Webhook request body.
///
/// # Returns
///
/// Always returns `204 No Content`.
async fn capture_webhook(State(sender): State<mpsc::Sender<String>>, body: String) -> StatusCode {
    let _ = sender.send(body).await;
    StatusCode::NO_CONTENT
}

/// Verifies the exact limit, rejection, and independent-address behavior.
#[tokio::test]
async fn check_uses_the_supplied_ipv4_address() {
    let server = start_ip4limit(2, None).await;
    let client = reqwest::Client::new();
    let first_ip = format!("http://{}/check/203.0.113.10", server.address);
    let second_ip = format!("http://{}/check/198.51.100.20", server.address);

    assert_eq!(get_status(&client, &first_ip).await, StatusCode::OK);
    assert_eq!(get_status(&client, &first_ip).await, StatusCode::OK);
    assert_eq!(
        get_status(&client, &first_ip).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(get_status(&client, &second_ip).await, StatusCode::OK);
}

/// Verifies that malformed addresses and IPv6 are rejected.
#[tokio::test]
async fn check_accepts_only_ipv4() {
    let server = start_ip4limit(2, None).await;
    let client = reqwest::Client::new();

    for address in ["not-an-ip", "2001:db8::1"] {
        let url = format!("http://{}/check/{address}", server.address);
        assert_eq!(get_status(&client, &url).await, StatusCode::BAD_REQUEST);
    }
}

/// Verifies that health checks remain unmetered after an address is blocked.
#[tokio::test]
async fn health_is_always_ok_and_does_not_consume_quota() {
    let server = start_ip4limit(1, None).await;
    let client = reqwest::Client::new();
    let health = format!("http://{}/health", server.address);
    let check = format!("http://{}/check/203.0.113.10", server.address);

    assert_eq!(get_status(&client, &health).await, StatusCode::OK);
    assert_eq!(get_status(&client, &health).await, StatusCode::OK);
    assert_eq!(get_status(&client, &check).await, StatusCode::OK);
    assert_eq!(
        get_status(&client, &check).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(get_status(&client, &health).await, StatusCode::OK);
}

/// Verifies that observe mode counts over-limit requests without rejecting them.
#[tokio::test]
async fn observe_mode_returns_ok_after_the_limit() {
    let server = start_ip4limit_with_mode(1, None, Mode::Observe).await;
    let client = reqwest::Client::new();
    let check = format!("http://{}/check/203.0.113.10", server.address);

    assert_eq!(get_status(&client, &check).await, StatusCode::OK);
    assert_eq!(get_status(&client, &check).await, StatusCode::OK);
    assert_eq!(get_status(&client, &check).await, StatusCode::OK);
}

/// Verifies that observe mode still sends the first-over-limit notification.
#[tokio::test]
async fn observe_mode_sends_the_blocked_webhook_once() {
    let (sender, mut receiver) = mpsc::channel(4);
    let callback = start_server(
        Router::new()
            .route("/blocked", post(capture_webhook))
            .with_state(sender),
    )
    .await;
    let webhook_url = format!("http://{}/blocked", callback.address);
    let webhook = BlockedWebhook::new(&webhook_url).expect("webhook should be valid");
    let server = start_ip4limit_with_mode(1, Some(webhook), Mode::Observe).await;
    let client = reqwest::Client::new();
    let check = format!("http://{}/check/203.0.113.10", server.address);

    assert_eq!(get_status(&client, &check).await, StatusCode::OK);
    assert_eq!(get_status(&client, &check).await, StatusCode::OK);
    assert_eq!(get_status(&client, &check).await, StatusCode::OK);

    let body = timeout(Duration::from_secs(2), receiver.recv())
        .await
        .expect("webhook should arrive")
        .expect("webhook channel should remain open");
    assert_eq!(body, r#"{"ip":"203.0.113.10"}"#);
    assert!(
        timeout(Duration::from_millis(150), receiver.recv())
            .await
            .is_err(),
        "observe mode should notify only once per window"
    );
}

/// Verifies that one JSON callback is sent for repeated blocked requests.
#[tokio::test]
async fn webhook_is_sent_once_when_an_address_becomes_blocked() {
    let (sender, mut receiver) = mpsc::channel(4);
    let callback = start_server(
        Router::new()
            .route("/blocked", post(capture_webhook))
            .with_state(sender),
    )
    .await;
    let webhook_url = format!("http://{}/blocked", callback.address);
    let webhook = BlockedWebhook::new(&webhook_url).expect("webhook should be valid");
    let server = start_ip4limit(1, Some(webhook)).await;
    let client = reqwest::Client::new();
    let check = format!("http://{}/check/203.0.113.10", server.address);

    assert_eq!(get_status(&client, &check).await, StatusCode::OK);
    assert_eq!(
        get_status(&client, &check).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        get_status(&client, &check).await,
        StatusCode::TOO_MANY_REQUESTS
    );

    let body = timeout(Duration::from_secs(2), receiver.recv())
        .await
        .expect("webhook should arrive")
        .expect("webhook channel should remain open");
    assert_eq!(body, r#"{"ip":"203.0.113.10"}"#);
    assert!(
        timeout(Duration::from_millis(150), receiver.recv())
            .await
            .is_err(),
        "a blocked address should notify only once per window"
    );
}
