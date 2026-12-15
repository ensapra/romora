//! One shared HTTP client for the whole app: connections are reused, and connect and read
//! timeouts mean a stalled server can't hang a command or a download forever.

use std::sync::OnceLock;
use std::time::Duration;

use reqwest::Client;

/// How Romora names itself to servers, with where to reach its makers (Wikimedia asks for that).
pub const USER_AGENT: &str = concat!("Romora/", env!("CARGO_PKG_VERSION"), " (+https://github.com/ensapra/romora)");

pub fn client() -> Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .user_agent(USER_AGENT)
                .connect_timeout(Duration::from_secs(15))
                // Time allowed between two reads, not for the whole transfer.
                .read_timeout(Duration::from_secs(60))
                .build()
                .expect("HTTP client builds")
        })
        .clone()
}
