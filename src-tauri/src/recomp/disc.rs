//! Bounded reads of disc images. No mounting, shell commands, or modifications to dumps.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use xdvdfs::blockdev::{BlockDeviceRead, OffsetWrapper};
use super::paths::relative;

#[derive(Clone, Debug)]
pub struct Track { pub path: std::path::PathBuf, pub offset: u64, pub stride: u64, pub prefix: u64 }

pub struct Cd { file: File, stride: u64, prefix: u64, start: u64, position: u64, size: u64 }
impl Cd {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_track(&Track { path: path.to_path_buf(), offset: 0, stride: 0, prefix: 0 })
    }
    pub fn open_track(track: &Track) -> Result<Self, String> {
        let path = &track.path;
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let size = file.metadata().map_err(|e| e.to_string())?.len();
        let mut sig = [0u8; 5];
        let candidates = if track.stride != 0 { vec![(track.stride, track.prefix)] } else { vec![(2048, 0), (2352, 16), (2352, 24)] };
        for (stride, preferred) in candidates {
            let prefixes = if preferred != 0 || stride == 2048 { vec![preferred] } else { vec![0, 16, 24] };
            for prefix in prefixes {
                let start = track.offset.saturating_add(prefix);
                if start.checked_add(16 * stride + 6).is_some_and(|end| end <= size) && file.seek(SeekFrom::Start(start + 16 * stride + 1)).is_ok() && file.read_exact(&mut sig).is_ok() && &sig == b"CD001" {
                    let sectors = size.saturating_sub(track.offset) / stride;
                    return Ok(Self { file, stride, prefix, start: track.offset, position: 0, size: sectors * 2048 });
                }
            }
        }
        Err("This file has no supported ISO 9660 data track".into())
    }
}
impl Read for Cd {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.position >= self.size || out.is_empty() { return Ok(0); }
        let count = out.len().min((2048 - self.position % 2048) as usize).min((self.size - self.position) as usize);
        self.file.seek(SeekFrom::Start(self.start + self.position / 2048 * self.stride + self.prefix + self.position % 2048))?;
        let n = std::io::Read::read(&mut self.file, &mut out[..count])?;
        self.position += n as u64;
        Ok(n)
    }
}
impl Seek for Cd {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        let next = match from { SeekFrom::Start(v) => i128::from(v), SeekFrom::Current(v) => i128::from(self.position) + i128::from(v), SeekFrom::End(v) => i128::from(self.size) + i128::from(v) };
        self.position = u64::try_from(next).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid disc offset"))?;
        Ok(self.position)
    }
}

pub fn tracks(path: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    Ok(data_tracks(path)?.into_iter().map(|t| t.path).collect())
}

pub fn data_tracks(path: &Path) -> Result<Vec<Track>, String> {
    data_tracks_inner(path, 0)
}

fn data_tracks_inner(path: &Path, depth: usize) -> Result<Vec<Track>, String> {
    if depth > 8 { return Err("Disc sheets are nested too deeply".into()); }
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    if !matches!(ext.as_str(), "cue" | "gdi" | "m3u") {
        return Ok(vec![Track { path: path.to_path_buf(), offset: 0, stride: 0, prefix: 0 }]);
    }
    if ext == "m3u" {
        let parent = path.parent().ok_or("Disc sheet has no folder")?;
        let file = File::open(path).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() > 1024 * 1024 { return Err("Disc sheet exceeds 1 MiB".into()); }
        let mut text = String::new(); file.take(1024 * 1024).read_to_string(&mut text).map_err(|e| e.to_string())?;
        if text.starts_with('\u{feff}') { text.remove(0); }
        let mut out = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let f = relative(parent, line)?; out.extend(data_tracks_inner(&f, depth + 1)?);
        }
        if out.is_empty() { return Err("The M3U sheet has no data tracks".into()); }
        return Ok(out);
    }
    let parent = path.parent().ok_or("Disc sheet has no folder")?;
    let file = File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 1024 * 1024 { return Err("Disc sheet exceeds 1 MiB".into()); }
    let mut text = String::new(); file.take(1024 * 1024).read_to_string(&mut text).map_err(|e| e.to_string())?;
    if text.starts_with('\u{feff}') { text.remove(0); }
    if ext == "cue" {
        let mut current_file: Option<std::path::PathBuf> = None;
        let mut current_track: Option<(u64, u64, u64)> = None; // stride, payload prefix, INDEX 01 frame
        let mut result = Vec::new();
        for line in text.lines().map(str::trim) {
            let upper = line.to_ascii_uppercase();
            if upper.starts_with("FILE ") {
                if let Some((stride, prefix, index)) = current_track.take() {
                    if let Some(file) = &current_file { result.push(Track { path: file.clone(), offset: index.checked_mul(stride).ok_or("CUE track offset overflow")?, stride, prefix }); }
                }
                let tail = line[5..].trim();
                let name = if let Some(q) = tail.strip_prefix('"') { q.split_once('"').map(|(v, _)| v) } else { tail.split_whitespace().next() }.ok_or("Invalid CUE FILE line")?;
                current_file = Some(relative(parent, name)?);
                current_track = None;
            } else if upper.starts_with("TRACK ") {
                if let Some((stride, prefix, index)) = current_track.take() {
                    if let Some(file) = &current_file { result.push(Track { path: file.clone(), offset: index.checked_mul(stride).ok_or("CUE track offset overflow")?, stride, prefix }); }
                }
                let mode = upper.split_whitespace().nth(2).ok_or("Invalid CUE TRACK line")?;
                current_track = if mode.starts_with("MODE1/") || mode.starts_with("MODE2/") {
                    let stride = mode.split('/').nth(1).and_then(|s| s.parse::<u64>().ok()).ok_or("Invalid CUE sector mode")?;
                    if ![2048, 2352].contains(&stride) { return Err("Unsupported CUE sector size".into()); }
                    Some((stride, if stride == 2048 { 0 } else if mode.starts_with("MODE2/") { 24 } else { 16 }, 0))
                } else { None };
            } else if upper.starts_with("INDEX 01 ") {
                if let Some((stride, prefix, _)) = current_track {
                    let frames = line.split_whitespace().nth(2).ok_or("Invalid CUE INDEX line")?;
                    let mut parts = frames.split(':').map(|p| p.parse::<u64>().map_err(|_| "Invalid CUE timestamp"));
                    let m = parts.next().transpose()?.ok_or("Invalid CUE timestamp")?;
                    let s = parts.next().transpose()?.ok_or("Invalid CUE timestamp")?;
                    let f = parts.next().transpose()?.ok_or("Invalid CUE timestamp")?;
                    if parts.next().is_some() || s >= 60 || f >= 75 { return Err("Invalid CUE timestamp".into()); }
                    let index = m.checked_mul(60 * 75).and_then(|v| v.checked_add(s * 75 + f)).ok_or("CUE track offset overflow")?;
                    current_track = Some((stride, prefix, index));
                }
            }
        }
        if let Some((stride, prefix, index)) = current_track { if let Some(file) = current_file { result.push(Track { path: file, offset: index.checked_mul(stride).ok_or("CUE track offset overflow")?, stride, prefix }); } }
        if result.is_empty() { return Err("The CUE sheet has no supported data track".into()); }
        return Ok(result);
    }
    let mut result = Vec::new();
    for (line_index, line) in text.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
        if line_index == 0 && line.parse::<usize>().is_ok() { continue; } // GDI track count
        let mut fields = line.split_whitespace();
        let _number = fields.next(); let lba = fields.next().and_then(|v| v.parse::<u64>().ok());
        let kind = fields.next(); let stride = fields.next().and_then(|v| v.parse::<u64>().ok());
        let (name, rest) = if let Some((_, q)) = line.split_once('"') { q.split_once('"').map(|(n, tail)| (n.to_string(), tail.to_string())).ok_or("Invalid GDI filename")? }
            else { let f = line.split_whitespace().collect::<Vec<_>>(); (f.get(4).ok_or("Invalid GDI track line")?.to_string(), line.to_string()) };
        if kind != Some("4") { continue; }
        let lba = lba.ok_or("Invalid GDI LBA")?; let stride = stride.ok_or("Invalid GDI sector size")?;
        if ![2048, 2352].contains(&stride) { return Err("Unsupported GDI sector size".into()); }
        let offset = if rest.trim().is_empty() { 0 } else { rest.split_whitespace().last().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) };
        result.push(Track { path: relative(parent, &name)?, offset, stride, prefix: if stride == 2048 { 0 } else { 16 } });
        let _ = lba; // LBA is metadata; each GDI track file starts at its own track origin.
    }
    if result.is_empty() { return Err("The GDI sheet has no supported data track".into()); }
    Ok(result)
}

/// The selected input is the useful handoff when it is a playlist/sheet: emulators
/// understand those files and use their INDEX/LBA metadata. A bare image stays itself.
pub fn delivery_path(path: &Path) -> Result<std::path::PathBuf, String> {
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    if matches!(ext.as_str(), "cue" | "gdi" | "m3u") { return Ok(path.to_path_buf()); }
    tracks(path)?.into_iter().next().ok_or_else(|| "The disc sheet has no data files".into())
}

pub fn read_file(path: &Path, kind: &str, name: &str, limit: usize) -> Result<Vec<u8>, String> {
    if name.split(['/', '\\']).any(|p| p == "..") { return Err("Invalid disc file path".into()); }
    for track in data_tracks(path)? {
        if kind == "iso9660" {
            let Ok(reader) = Cd::open_track(&track) else { continue };
            let iso = iso9660::ISO9660::new(reader).map_err(|e| e.to_string())?;
            if let Some(iso9660::DirectoryEntry::File(file)) = iso.open(name).map_err(|e| e.to_string())? {
                let mut bytes = Vec::new();
                file.read().take(limit as u64).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                return Ok(bytes);
            }
        } else if kind == "xdvdfs" {
            let file = File::open(&track.path).map_err(|e| e.to_string())?;
            let Ok(mut reader) = OffsetWrapper::new(file) else { continue };
            let volume = xdvdfs::read::read_volume(&mut reader).map_err(|e| e.to_string())?;
            if let Ok(entry) = volume.root_table.walk_path(&mut reader, &name.replace('\\', "/")) {
                if entry.node.dirent.is_directory() { continue; }
                let mut bytes = vec![0; limit.min(entry.node.dirent.data.size as usize)];
                entry.node.dirent.read_data(&mut reader, &mut bytes).map_err(|e| e.to_string())?;
                return Ok(bytes);
            }
        } else { return Err(format!("Unknown disc filesystem {kind}")); }
    }
    Err(format!("The disc image does not contain {name}"))
}

pub fn extract(path: &Path, kind: &str, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    for track in data_tracks(path)? {
        if kind == "iso9660" {
            let Ok(reader) = Cd::open_track(&track) else { continue };
            let iso = iso9660::ISO9660::new(reader).map_err(|e| e.to_string())?;
            fn walk<R: iso9660::ISO9660Reader>(dir: &iso9660::ISODirectory<R>, out: &Path, depth: usize) -> Result<(), String> {
                if depth > 64 { return Err("Disc directories are nested too deeply".into()); }
                for entry in dir.contents() {
                    let entry = entry.map_err(|e| e.to_string())?;
                    let name = entry.identifier();
                    if name == "." || name == ".." { continue; }
                    let target = relative(out, name)?;
                    match entry {
                        iso9660::DirectoryEntry::Directory(dir) => { std::fs::create_dir_all(&target).map_err(|e| e.to_string())?; walk(&dir, &target, depth + 1)?; }
                        iso9660::DirectoryEntry::File(file) => {
                            let mut out = File::options().create_new(true).write(true).open(target).map_err(|e| e.to_string())?;
                            std::io::copy(&mut file.read(), &mut out).map_err(|e| e.to_string())?;
                        }
                    }
                }
                Ok(())
            }
            return walk(&iso.root, destination, 0);
        } else if kind == "xdvdfs" {
            let file = File::open(&track.path).map_err(|e| e.to_string())?;
            let Ok(mut reader) = OffsetWrapper::new(file) else { continue };
            let volume = xdvdfs::read::read_volume(&mut reader).map_err(|e| e.to_string())?;
            for (parent, entry) in volume.root_table.file_tree(&mut reader).map_err(|e| e.to_string())? {
                let name = entry.name_str::<std::io::Error>().map_err(|e| e.to_string())?;
                let target = relative(destination, &format!("{}/{}", parent.trim_start_matches('/'), name).trim_start_matches('/'))?;
                if entry.node.dirent.is_directory() { std::fs::create_dir_all(target).map_err(|e| e.to_string())?; }
                else {
                    if let Some(parent) = target.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
                    let mut out = File::options().create_new(true).write(true).open(target).map_err(|e| e.to_string())?;
                    let mut remaining = entry.node.dirent.data.size as usize;
                    let mut offset = entry.node.dirent.data.offset::<std::io::Error>(0).map_err(|e| e.to_string())?;
                    let mut buffer = [0u8; 65536];
                    while remaining > 0 {
                        let n = remaining.min(buffer.len());
                        reader.read(offset, &mut buffer[..n]).map_err(|e| e.to_string())?;
                        std::io::Write::write_all(&mut out, &buffer[..n]).map_err(|e| e.to_string())?;
                        offset += n as u64; remaining -= n;
                    }
                }
            }
            return Ok(());
        } else { return Err(format!("Unknown extraction format {kind}")); }
    }
    Err("No supported data track was found in the disc image".into())
}
