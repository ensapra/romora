//! JSON files that scheduled Actions publish on a branch of this repo, such as `scores.json`
//! and `virustotal.json`. Reading needs no account. Each is used from memory while fresh,
//! else downloaded, else the last copy on disk, else empty, so callers work offline.

use crate::locks::MutexExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;

pub struct Published<T> {
    url: &'static str,
    cache: PathBuf,
    fresh_for: Duration,
    state: Mutex<Option<(Instant, T)>>,
}

impl<T: DeserializeOwned + Clone + Default> Published<T> {
    /// `cache` is the file on disk that keeps the last good copy.
    pub fn new(url: &'static str, cache: PathBuf, fresh_for: Duration) -> Self {
        Self { url, cache, fresh_for, state: Mutex::new(None) }
    }

    /// The file, and whether it was just downloaded. Never fails.
    pub async fn get(&self) -> (T, bool) {
        if let Some((at, file)) = &*self.state.locked() {
            if at.elapsed() < self.fresh_for {
                return (file.clone(), false);
            }
        }
        let (file, fresh) = match download::<T>(self.url).await {
            Ok((file, text)) => {
                if let Some(dir) = self.cache.parent() {
                    std::fs::create_dir_all(dir).ok();
                }
                std::fs::write(&self.cache, text).ok();
                (file, true)
            }
            Err(_) => (read(&self.cache).unwrap_or_default(), false),
        };
        *self.state.locked() = Some((Instant::now(), file.clone()));
        (file, fresh)
    }
}

fn read<T: DeserializeOwned>(path: &std::path::Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

async fn download<T: DeserializeOwned>(url: &str) -> Result<(T, String), String> {
    let r = crate::http::client()
        .get(url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("answered {}", r.status()));
    }
    let text = r.text().await.map_err(|e| e.to_string())?;
    let file = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok((file, text))
}
