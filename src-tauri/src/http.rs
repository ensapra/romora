//! One shared HTTP client for the whole app: connections are reused, and connect and read
//! timeouts mean a stalled server can't hang a command or a download forever.

use std::sync::OnceLock;
use std::time::Duration;

use reqwest::Client;

pub fn client() -> Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .user_agent(concat!("Romora/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(15))
                // Time allowed between two reads, not for the whole transfer.
                .read_timeout(Duration::from_secs(60))
                .build()
                .expect("HTTP client builds")
        })
        .clone()
}
