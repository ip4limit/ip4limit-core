use ip4limit::{
    controllers,
    models::{AppState, Config, SharedState},
    services::rate_limiter::FixedWindowRateLimiter,
    services::webhook::BlockedWebhook,
};
use std::{
    error::Error,
    net::{Ipv4Addr, SocketAddrV4},
    sync::Arc,
};

/// Starts the service and reports startup or server failures.
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("ip4limit: {error}");
        std::process::exit(1);
    }
}

/// Configures and runs the HTTP server until graceful shutdown.
///
/// # Returns
///
/// Returns `Ok(())` after shutdown completes.
///
/// # Errors
///
/// Returns an error when configuration, socket binding, or serving fails.
async fn run() -> Result<(), Box<dyn Error>> {
    let config = Config::from_env()?;
    let limiter = FixedWindowRateLimiter::new(config.limit, config.interval);
    let blocked_webhook = config
        .blocked_webhook_url
        .as_deref()
        .map(BlockedWebhook::new)
        .transpose()?;
    if !config.mode.enforces() && blocked_webhook.is_none() {
        eprintln!(
            "ip4limit: warning: MODE=observe without BLOCKED_WEBHOOK_URL; over-limit events will not be externally visible"
        );
    }
    let state: SharedState = Arc::new(AppState::with_mode(limiter, blocked_webhook, config.mode));
    let app = controllers::router(state);

    // Binding an IPv4 socket rejects IPv6 connections before Axum sees them.
    let address = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, config.port);
    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!("listening on http://{address}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

/// Waits for Ctrl-C or SIGTERM to begin graceful shutdown.
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            eprintln!("failed to install Ctrl-C handler: {error}");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => eprintln!("failed to install SIGTERM handler: {error}"),
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
