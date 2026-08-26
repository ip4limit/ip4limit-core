use reqwest::{Client, Url};
use std::{net::Ipv4Addr, time::Duration};
use tokio::sync::mpsc;

const QUEUE_CAPACITY: usize = 1_024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(1);

/// Non-blocking sender for newly blocked IPv4 notifications.
#[derive(Clone)]
pub struct BlockedWebhook {
    sender: mpsc::Sender<Ipv4Addr>,
}

impl BlockedWebhook {
    /// Creates a bounded notification queue and starts its single worker.
    ///
    /// # Arguments
    ///
    /// * `url` - HTTP or HTTPS endpoint that receives blocked addresses.
    ///
    /// # Returns
    ///
    /// A non-blocking webhook sender.
    ///
    /// # Errors
    ///
    /// Returns an error when the URL or HTTP client configuration is invalid.
    pub fn new(url: &str) -> Result<Self, String> {
        let url =
            Url::parse(url).map_err(|error| format!("invalid BLOCKED_WEBHOOK_URL: {error}"))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err("BLOCKED_WEBHOOK_URL must use http or https".to_owned());
        }
        let client = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| format!("cannot create blocked webhook client: {error}"))?;
        let (sender, receiver) = mpsc::channel(QUEUE_CAPACITY);

        tokio::spawn(deliver(client, url, receiver));
        Ok(Self { sender })
    }

    /// Queues an IPv4 notification without waiting or allocating.
    ///
    /// # Arguments
    ///
    /// * `ip` - Newly blocked client IPv4 address.
    ///
    /// A full or closed queue silently drops the notification so callback
    /// failures can never delay or exhaust the request path.
    #[inline]
    pub fn notify(&self, ip: Ipv4Addr) {
        let _ = self.sender.try_send(ip);
    }
}

/// Delivers queued notifications sequentially and ignores callback results.
///
/// # Arguments
///
/// * `client` - Reusable HTTP client with a bounded request timeout.
/// * `url` - Callback destination.
/// * `receiver` - Bounded queue receiving newly blocked addresses.
async fn deliver(client: Client, url: Url, mut receiver: mpsc::Receiver<Ipv4Addr>) {
    while let Some(ip) = receiver.recv().await {
        let body = format!(r#"{{"ip":"{ip}"}}"#);
        let _ = client
            .post(url.clone())
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await;
    }
}
