//! One file fetched straight away, outside the queue, for Romora's own needs (its Android
//! update). Same resumable fetch and checksum check as queued jobs, so nothing is written twice.

use std::path::Path;

use super::fetch::{self, Observer, Request};
use super::stop::Stop;
use super::verify::{self, Digest};

struct Report<F: FnMut(u64, Option<u64>) + Send>(F);

impl<F: FnMut(u64, Option<u64>) + Send> Observer for Report<F> {
    fn started(&mut self, _validator: Option<String>, _total: Option<u64>) {}
    fn progress(&mut self, received: u64, total: Option<u64>) {
        (self.0)(received, total);
    }
}

/// Downloads `url` to `target` (through `target.part`, resuming one left by an earlier try)
/// and keeps it only when it matches `digest`. `progress` gets (received, total) bytes.
pub async fn download_verified(
    url: &str,
    target: &Path,
    digest: &Digest,
    progress: impl FnMut(u64, Option<u64>) + Send,
) -> Result<(), String> {
    download(url, target, Some(digest), progress).await
}

/// `download_verified`, for files that may have no published digest: checked only when
/// `digest` is given. The catalog verification in CI fetches releases with it.
pub async fn download(
    url: &str,
    target: &Path,
    digest: Option<&Digest>,
    progress: impl FnMut(u64, Option<u64>) + Send,
) -> Result<(), String> {
    let part = super::recipe::part_path(target);
    let request = Request { url: url.to_owned(), bearer: None };
    fetch::fetch(&crate::http::client(), &request, &part, None, &Stop::new(), &mut Report(progress))
        .await
        .map_err(|e| e.to_string())?;
    if let Some(wanted) = digest.cloned() {
        let checked = part.clone();
        let ok = tauri::async_runtime::spawn_blocking(move || verify::matches(&checked, &wanted))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        if !ok {
            tokio::fs::remove_file(&part).await.ok();
            return Err(super::error::Error::Checksum.to_string());
        }
    }
    tokio::fs::rename(&part, target).await.map_err(|e| e.to_string())
}
