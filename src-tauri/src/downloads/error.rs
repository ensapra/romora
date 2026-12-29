//! Typed download errors. Logic matches on the variant; the UI only sees the message.

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Paused or cancelled by the player. The stop reason says which.
    #[error("Stopped")]
    Stopped,
    #[error("Could not reach the server: {0}")]
    Network(String),
    #[error("The server answered {0}")]
    Status(u16),
    #[error("Your RomM sign-in expired. Sign in again.")]
    Unauthorized,
    #[error("The download ended early ({received} of {total} bytes). Resume to continue.")]
    Incomplete { received: u64, total: u64 },
    #[error("The file does not match its published checksum, so it was deleted. Try again.")]
    Checksum,
    #[error("Could not unpack: {0}")]
    Extract(String),
    /// Finding what to download failed (no release, not signed in, not in the catalog).
    #[error("{0}")]
    Source(String),
    /// Android: the copy of the app installed now is signed with another key. The download is
    /// kept, so trying again once that copy is gone installs it straight away.
    #[error("The {0} on this device is signed with a different key, so Android won't let this one replace it. Back up its saves and uninstall it, then try again.")]
    Clash(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        let mut msg = e.to_string();
        let mut src = std::error::Error::source(&e);
        // reqwest's top-level message is vague; the innermost cause says what went wrong.
        while let Some(s) = src {
            msg = s.to_string();
            src = s.source();
        }
        Error::Network(msg)
    }
}

impl From<String> for Error {
    fn from(e: String) -> Self {
        Error::Source(e)
    }
}

impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
