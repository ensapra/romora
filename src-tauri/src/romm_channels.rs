//! RomM 5.5+ save channels ("playthroughs") and snapshots.
//!
//! A channel is one account's playthrough of one ROM file, with a name ("default" is the one
//! other RomM apps use). Its current snapshot holds the save; every push adds a snapshot, so
//! RomM keeps each version. A push names the snapshot it expects to replace: when another
//! device moved the channel meanwhile, RomM keeps the push as a branch and answers 409.
//! Servers without channels (before 5.5) answer 404 and saves stay plain uploads.

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::config::RommAuth;
use crate::romm::{self, RemoteSave, SIGN_IN_EXPIRED};

/// The channel other RomM apps sync with when nobody picked another.
pub const DEFAULT_LABEL: &str = "default";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub current_snapshot_id: Option<i64>,
    #[serde(default)]
    pub current: Option<Snapshot>,
    #[serde(default)]
    pub snapshot_count: u64,
    /// Another user's public channel shows up too; only own ones are playthroughs here.
    #[serde(default = "yes")]
    pub is_own: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: i64,
    pub created_at: String,
    #[serde(default)]
    pub save: Option<SnapshotSave>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotSave {
    pub id: i64,
    pub file_name: String,
    #[serde(default)]
    pub file_size_bytes: u64,
    #[serde(default)]
    pub download_path: Option<String>,
}

impl Snapshot {
    /// The snapshot's save as a save file of the game, by the name it has on this device.
    pub fn as_remote_save(&self, rom_id: i64) -> Option<RemoteSave> {
        let s = self.save.as_ref()?;
        Some(RemoteSave {
            id: s.id,
            rom_id,
            file_name: untagged(&s.file_name),
            emulator: None,
            file_size_bytes: s.file_size_bytes,
            updated_at: self.created_at.clone(),
            download_path: s.download_path.clone(),
            missing_from_fs: false,
        })
    }
}

/// A file name without the version tag RomM adds (`Game [2026-12-16_14-39-12-000].sav`).
pub fn untagged(name: &str) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    if let Some(open) = stem.rfind(" [") {
        let tag = &stem[open + 2..];
        let is_tag = tag.ends_with(']')
            && tag.len() == 24
            && tag[..tag.len() - 1].chars().all(|c| c.is_ascii_digit() || c == '-' || c == '_');
        if is_tag {
            return format!("{}{ext}", &stem[..open]);
        }
    }
    name.to_string()
}

/// RomM's content hash of a save: md5 of the file, or for a zip, md5 over its entries' names and
/// md5s in name order (what RomM checks a pushed save against).
pub fn content_hash(bytes: &[u8]) -> String {
    use md5::{Digest, Md5};
    if let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) {
        let mut names: Vec<String> = (0..zip.len())
            .filter_map(|i| zip.by_index(i).ok().and_then(|f| f.name().ok().map(|n| n.to_string())))
            .filter(|n| !n.ends_with('/'))
            .collect();
        names.sort();
        let mut lines = Vec::new();
        let mut ok = true;
        for name in &names {
            let Ok(mut f) = zip.by_name(name) else { ok = false; break };
            let mut hasher = Md5::new();
            if std::io::copy(&mut f, &mut hasher).is_err() {
                ok = false;
                break;
            }
            lines.push(format!("{name}:{:x}", hasher.finalize()));
        }
        if ok {
            return format!("{:x}", Md5::digest(lines.join("\n").as_bytes()));
        }
    }
    format!("{:x}", Md5::digest(bytes))
}

/// The id of the ROM file a game's channels belong to: the file named like the game, else its
/// first file. None for a game without files.
pub async fn rom_file_id(auth: &RommAuth, rom: &romm::Rom) -> Result<Option<i64>, String> {
    #[derive(Deserialize)]
    struct File {
        id: i64,
        #[serde(default)]
        file_name: String,
    }
    #[derive(Deserialize)]
    struct Detail {
        #[serde(default)]
        files: Vec<File>,
    }
    let d: Detail = romm::get(auth, &format!("/api/roms/{}", rom.id)).await?.json().await.map_err(|e| e.to_string())?;
    Ok(d.files.iter().find(|f| f.file_name == rom.fs_name).or(d.files.first()).map(|f| f.id))
}

/// The account's channels on a ROM file. None when the server has no channels (before 5.5).
pub async fn list(auth: &RommAuth, rom_file_id: i64) -> Result<Option<Vec<Channel>>, String> {
    let url = romm::api_url(auth, &format!("/api/channels?rom_file_id={rom_file_id}"))?;
    let r = romm::http().get(url).bearer_auth(&auth.access_token).send().await.map_err(|e| format!("RomM can't be reached: {e}"))?;
    match r.status() {
        s if s.is_success() => {
            let all: Vec<Channel> = r.json().await.map_err(|e| format!("RomM answered the channel list oddly: {e}"))?;
            Ok(Some(all))
        }
        StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => Ok(None),
        StatusCode::UNAUTHORIZED => Err(SIGN_IN_EXPIRED.into()),
        s => Err(format!("RomM answered {s} for the game's playthroughs")),
    }
}

/// Every save version in a channel, newest first. Follow RomM's history cursor.
pub async fn history(auth: &RommAuth, channel: &str) -> Result<Vec<Snapshot>, String> {
    let mut snapshots = Vec::new();
    let mut cursor = None;
    loop {
        let mut url = romm::api_url(auth, "/api/snapshots")?;
        url.query_pairs_mut().append_pair("channel_id", channel).append_pair("limit", "50");
        if let Some(id) = cursor { url.query_pairs_mut().append_pair("cursor", &format!("{id}")); }
        let page: Vec<Snapshot> = romm::get(auth, &format!("/api/snapshots?{}", url.query().unwrap_or_default())).await?.json().await.map_err(|e| format!("RomM answered the channel history oddly: {e}"))?;
        let next = page.last().map(|s| s.id);
        let done = page.len() < 50 || next == cursor;
        snapshots.extend(page);
        if done { break; }
        cursor = next;
    }
    Ok(snapshots)
}

/// Makes a new, empty playthrough on a ROM file.
pub async fn create(auth: &RommAuth, rom_file_id: i64, label: &str) -> Result<Channel, String> {
    let url = romm::api_url(auth, "/api/channels")?;
    let r = romm::http()
        .post(url)
        .bearer_auth(&auth.access_token)
        .json(&serde_json::json!({ "rom_file_id": rom_file_id, "label": label }))
        .send()
        .await
        .map_err(|e| format!("RomM can't be reached: {e}"))?;
    match r.status() {
        s if s.is_success() => r.json().await.map_err(|e| format!("RomM answered oddly: {e}")),
        StatusCode::UNAUTHORIZED => Err(SIGN_IN_EXPIRED.into()),
        s => Err(format!("RomM refused the new playthrough ({s})")),
    }
}

/// How a push went.
#[derive(Debug)]
pub enum Pushed {
    /// The channel's new current.
    Stored(Snapshot),
    /// Another device moved the channel first: RomM kept the push as a branch. `current` is the
    /// channel's current now.
    Moved { current: Option<Snapshot> },
}

/// Where a push goes: an existing channel, or a new one by name.
pub enum Target<'a> {
    Channel(&'a str),
    New(&'a str),
}

/// Pushes a save as a new snapshot. `expected`: the snapshot the push replaces (None: the
/// channel is expected to be empty).
pub async fn push(
    auth: &RommAuth,
    rom_file_id: i64,
    target: Target<'_>,
    expected: Option<i64>,
    file_name: &str,
    bytes: Vec<u8>,
) -> Result<Pushed, String> {
    let hash = content_hash(&bytes);
    let shape = if zip::ZipArchive::new(std::io::Cursor::new(&bytes)).is_ok() { "MULTI" } else { "SINGLE" };
    let mut manifest = serde_json::json!({
        "rom_file_id": rom_file_id,
        "expected_current_id": expected,
        "save": { "hash": hash, "shape": shape, "format": "native" },
    });
    match target {
        Target::Channel(id) => manifest["channel_id"] = id.into(),
        Target::New(label) => manifest["label"] = label.into(),
    }
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(file_name.to_string())
        .mime_str("application/octet-stream")
        .map_err(|e| e.to_string())?;
    let form = reqwest::multipart::Form::new().text("manifest", manifest.to_string()).part("save", part);
    let r = romm::http()
        .post(romm::api_url(auth, "/api/snapshots")?)
        .bearer_auth(&auth.access_token)
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("RomM can't be reached: {e}"))?;
    match r.status() {
        s if s.is_success() => Ok(Pushed::Stored(r.json().await.map_err(|e| format!("RomM answered the upload oddly: {e}"))?)),
        StatusCode::CONFLICT => {
            #[derive(Deserialize)]
            struct Conflict {
                #[serde(default)]
                current: Option<Snapshot>,
                #[serde(default)]
                hardcore_downgrade: bool,
            }
            let c: Conflict = r.json().await.map_err(|e| format!("RomM answered the upload oddly: {e}"))?;
            if c.hardcore_downgrade {
                return Err("RomM keeps this playthrough's save in hardcore mode and refused a non-hardcore one".into());
            }
            Ok(Pushed::Moved { current: c.current })
        }
        StatusCode::UNAUTHORIZED => Err(SIGN_IN_EXPIRED.into()),
        StatusCode::PAYLOAD_TOO_LARGE => Err(format!("{file_name} is larger than your RomM server accepts")),
        s => {
            let body = r.text().await.unwrap_or_default();
            Err(format!("RomM refused to store {file_name} ({s}) {}", body.chars().take(200).collect::<String>()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_tags_come_off() {
        assert_eq!(untagged("Card A [2026-12-16_14-39-12-000].zip"), "Card A.zip");
        assert_eq!(untagged("Zelda (USA) [2026-01-02_03-04-05-678].srm"), "Zelda (USA).srm");
        assert_eq!(untagged("Game [USA].sav"), "Game [USA].sav");
        assert_eq!(untagged("plain.sav"), "plain.sav");
    }

    #[test]
    fn hashes_like_romm() {
        // md5 of the bytes for a plain file.
        assert_eq!(content_hash(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        // A zip: md5 over "name:md5" lines in name order, whatever order it was written in.
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            for (n, b) in [("b.sav", b"abc".as_slice()), ("a.sav", b"".as_slice())] {
                z.start_file(n, o).unwrap();
                std::io::Write::write_all(&mut z, b).unwrap();
            }
            z.finish().unwrap();
        }
        use md5::{Digest, Md5};
        let want = format!("{:x}", Md5::digest(b"a.sav:d41d8cd98f00b204e9800998ecf8427e\nb.sav:900150983cd24fb0d6963f7d28e17f72"));
        assert_eq!(content_hash(&buf.into_inner()), want);
    }
}
