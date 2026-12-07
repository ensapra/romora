//! Resumable HTTP download into a `.part` file.
//!
//! If the `.part` file already holds bytes, it asks for the rest with a `Range` request,
//! guarded by `If-Range` with the validator (ETag or Last-Modified) seen the first time, so
//! a file that changed on the server starts over instead of being stitched together.

use std::path::Path;

use futures_util::StreamExt;
use reqwest::header::{CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE};
use reqwest::{Client, StatusCode};
use tokio::io::AsyncWriteExt;

use super::error::Error;
use super::stop::Stop;

#[derive(Debug, Clone)]
pub struct Request {
    pub url: String,
    pub bearer: Option<String>,
}

/// What the fetcher tells its caller as it goes.
pub trait Observer: Send {
    /// The server answered; `validator` should be kept for the next resume.
    fn started(&mut self, validator: Option<String>, total: Option<u64>);
    /// `received` counts everything in the `.part` file, including earlier sessions.
    fn progress(&mut self, received: u64, total: Option<u64>);
}

/// Downloads `req` into `part`, continuing from whatever `part` already holds.
/// Returns the final size. Stops early with `Error::Stopped` when `stop` is requested.
pub async fn fetch(
    client: &Client,
    req: &Request,
    part: &Path,
    validator: Option<&str>,
    stop: &Stop,
    observer: &mut dyn Observer,
) -> Result<u64, Error> {
    if let Some(dir) = part.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    // One retry: a 416 for a part file the server no longer agrees with starts over.
    for _ in 0..2 {
        let have = tokio::fs::metadata(part).await.map(|m| m.len()).unwrap_or(0);
        let mut rb = client.get(&req.url);
        if let Some(token) = &req.bearer {
            rb = rb.bearer_auth(token);
        }
        if have > 0 {
            rb = rb.header(RANGE, format!("bytes={have}-"));
            if let Some(v) = validator {
                rb = rb.header(IF_RANGE, v);
            }
        }
        let response = tokio::select! {
            biased;
            _ = stop.wait() => return Err(Error::Stopped),
            r = rb.send() => r?,
        };
        let status = response.status();
        let (start, total) = match status {
            StatusCode::PARTIAL_CONTENT => {
                let range = response
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_content_range);
                match range {
                    Some((start, total)) if start == have => {
                        (have, total.or(response.content_length().map(|n| have + n)))
                    }
                    // A range we did not ask for: safer to start over.
                    _ => {
                        tokio::fs::remove_file(part).await.ok();
                        continue;
                    }
                }
            }
            s if s.is_success() => (0, response.content_length()),
            StatusCode::RANGE_NOT_SATISFIABLE => {
                let total = response
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_unsatisfied_total);
                if total == Some(have) {
                    observer.progress(have, Some(have));
                    return Ok(have);
                }
                tokio::fs::remove_file(part).await.ok();
                continue;
            }
            StatusCode::UNAUTHORIZED => return Err(Error::Unauthorized),
            s => return Err(Error::Status(s.as_u16())),
        };
        observer.started(validator_of(&response), total);

        let mut file = if start == 0 {
            tokio::fs::File::create(part).await?
        } else {
            tokio::fs::OpenOptions::new().append(true).open(part).await?
        };
        let mut received = start;
        observer.progress(received, total);
        let mut stream = response.bytes_stream();
        loop {
            let chunk = tokio::select! {
                biased;
                _ = stop.wait() => {
                    file.flush().await?;
                    return Err(Error::Stopped);
                }
                c = stream.next() => c,
            };
            let Some(chunk) = chunk else { break };
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    // Keep what arrived; the next attempt resumes from here.
                    file.flush().await?;
                    return Err(e.into());
                }
            };
            file.write_all(&chunk).await?;
            received += chunk.len() as u64;
            super::throttle::take(chunk.len() as u64).await;
            observer.progress(received, total);
        }
        file.flush().await?;
        file.sync_all().await.ok();
        if let Some(total) = total
            && received != total
        {
            return Err(Error::Incomplete { received, total });
        }
        return Ok(received);
    }
    Err(Error::Network("the server kept refusing to resume this download".into()))
}

/// A strong ETag, else Last-Modified. Weak ETags (`W/…`) are not allowed in `If-Range`.
fn validator_of(r: &reqwest::Response) -> Option<String> {
    let header = |name| r.headers().get(name).and_then(|v: &reqwest::header::HeaderValue| v.to_str().ok());
    header(ETAG)
        .filter(|e| !e.starts_with("W/"))
        .or_else(|| header(LAST_MODIFIED))
        .map(str::to_string)
}

/// `bytes 100-199/1000` → (100, Some(1000)); `bytes 100-199/*` → (100, None).
fn parse_content_range(v: &str) -> Option<(u64, Option<u64>)> {
    let rest = v.trim().strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let start = range.split_once('-')?.0.trim().parse().ok()?;
    let total = if total.trim() == "*" { None } else { Some(total.trim().parse().ok()?) };
    Some((start, total))
}

/// `bytes */1000` → 1000.
fn parse_unsatisfied_total(v: &str) -> Option<u64> {
    v.trim().strip_prefix("bytes */")?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locks::MutexExt;
    use crate::downloads::stop::Reason;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn parses_content_range() {
        assert_eq!(parse_content_range("bytes 100-199/1000"), Some((100, Some(1000))));
        assert_eq!(parse_content_range("bytes 0-9/*"), Some((0, None)));
        assert_eq!(parse_content_range("items 0-9/10"), None);
        assert_eq!(parse_unsatisfied_total("bytes */1000"), Some(1000));
    }

    #[derive(Default)]
    struct Log {
        validator: Option<String>,
        last: u64,
    }
    impl Observer for Log {
        fn started(&mut self, validator: Option<String>, _total: Option<u64>) {
            self.validator = validator;
        }
        fn progress(&mut self, received: u64, _total: Option<u64>) {
            self.last = received;
        }
    }

    #[derive(Clone, Copy)]
    enum Mode {
        /// Honours Range and If-Range like a normal file server.
        Ranges,
        /// Ignores Range and always sends the whole file.
        NoRanges,
        /// Sends only the first `n` bytes then hangs up.
        CutAfter(usize),
    }

    /// A tiny HTTP/1.1 server for one file. Returns its URL and the Range headers it saw.
    async fn serve(body: Vec<u8>, etag: &'static str, mode: Mode) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { return };
                let body = body.clone();
                let seen = seen2.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let head = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                    let header = |name: &str| {
                        head.lines().find_map(|l| l.strip_prefix(&format!("{name}: ")).map(|v| v.trim().to_string()))
                    };
                    let range = header("range");
                    seen.locked().push(range.clone().unwrap_or_default());
                    let if_range_ok = header("if-range").is_none_or(|v| v == etag);
                    let start = match (mode, range, if_range_ok) {
                        (Mode::Ranges, Some(r), true) => {
                            r.trim_start_matches("bytes=").trim_end_matches('-').parse::<usize>().unwrap()
                        }
                        _ => 0,
                    };
                    let (status, extra) = if start >= body.len() && start > 0 {
                        ("416 Range Not Satisfiable", format!("content-range: bytes */{}\r\n", body.len()))
                    } else if start > 0 {
                        ("206 Partial Content", format!("content-range: bytes {start}-{}/{}\r\n", body.len() - 1, body.len()))
                    } else {
                        ("200 OK", String::new())
                    };
                    let slice = if start >= body.len() { &body[..0] } else { &body[start..] };
                    let head = format!(
                        "HTTP/1.1 {status}\r\ncontent-length: {}\r\netag: {etag}\r\n{extra}connection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = sock.write_all(head.as_bytes()).await;
                    let send = match mode {
                        Mode::CutAfter(n) => &slice[..n.min(slice.len())],
                        _ => slice,
                    };
                    let _ = sock.write_all(send).await;
                    let _ = sock.shutdown().await;
                });
            }
        });
        (url, seen)
    }

    fn body() -> Vec<u8> {
        (0..100_000u32).map(|i| (i % 251) as u8).collect()
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("romora-fetch-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        dir.join("game.zip.part")
    }

    #[tokio::test]
    async fn downloads_whole_file() {
        let (url, _) = serve(body(), "\"v1\"", Mode::Ranges).await;
        let part = tmp("whole");
        let mut log = Log::default();
        let n = fetch(&Client::new(), &Request { url, bearer: None }, &part, None, &Stop::new(), &mut log)
            .await
            .unwrap();
        assert_eq!(n, 100_000);
        assert_eq!(std::fs::read(&part).unwrap(), body());
        assert_eq!(log.validator.as_deref(), Some("\"v1\""));
    }

    #[tokio::test]
    async fn resumes_from_part_file() {
        let (url, seen) = serve(body(), "\"v1\"", Mode::Ranges).await;
        let part = tmp("resume");
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, &body()[..30_000]).unwrap();
        let mut log = Log::default();
        fetch(&Client::new(), &Request { url, bearer: None }, &part, Some("\"v1\""), &Stop::new(), &mut log)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body());
        assert_eq!(seen.locked()[0], "bytes=30000-");
    }

    #[tokio::test]
    async fn starts_over_when_file_changed() {
        let (url, _) = serve(body(), "\"v2\"", Mode::Ranges).await;
        let part = tmp("changed");
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, vec![9u8; 30_000]).unwrap();
        fetch(&Client::new(), &Request { url, bearer: None }, &part, Some("\"v1\""), &Stop::new(), &mut Log::default())
            .await
            .unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body());
    }

    #[tokio::test]
    async fn starts_over_when_server_ignores_ranges() {
        let (url, _) = serve(body(), "\"v1\"", Mode::NoRanges).await;
        let part = tmp("noranges");
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, &body()[..30_000]).unwrap();
        fetch(&Client::new(), &Request { url, bearer: None }, &part, Some("\"v1\""), &Stop::new(), &mut Log::default())
            .await
            .unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body());
    }

    #[tokio::test]
    async fn finished_part_is_accepted() {
        let (url, _) = serve(body(), "\"v1\"", Mode::Ranges).await;
        let part = tmp("done");
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, body()).unwrap();
        let n = fetch(&Client::new(), &Request { url, bearer: None }, &part, Some("\"v1\""), &Stop::new(), &mut Log::default())
            .await
            .unwrap();
        assert_eq!(n, 100_000);
    }

    #[tokio::test]
    async fn cut_connection_keeps_bytes_then_resumes() {
        let (url, _) = serve(body(), "\"v1\"", Mode::CutAfter(40_000)).await;
        let part = tmp("cut");
        let req = Request { url, bearer: None };
        let err = fetch(&Client::new(), &req, &part, None, &Stop::new(), &mut Log::default()).await.unwrap_err();
        assert!(matches!(err, Error::Incomplete { .. } | Error::Network(_)), "{err:?}");
        let kept = std::fs::metadata(&part).unwrap().len();
        assert!(kept > 0 && kept < 100_000);

        let (url, _) = serve(body(), "\"v1\"", Mode::Ranges).await;
        fetch(&Client::new(), &Request { url, bearer: None }, &part, Some("\"v1\""), &Stop::new(), &mut Log::default())
            .await
            .unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body());
    }

    #[tokio::test]
    async fn stop_before_start_returns_stopped() {
        let (url, _) = serve(body(), "\"v1\"", Mode::Ranges).await;
        let stop = Stop::new();
        stop.request(Reason::Pause);
        let err = fetch(&Client::new(), &Request { url, bearer: None }, &tmp("stop"), None, &stop, &mut Log::default())
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Stopped));
    }
}
