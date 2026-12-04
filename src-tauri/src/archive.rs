//! Unpacking downloaded archives: zip, 7z and tar (plain, .gz or .xz), and macOS disk images
//! (.dmg). Every format refuses entries that would land outside the output folder.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    SevenZip,
    Tar,
    TarGz,
    TarXz,
    /// A macOS disk image: its apps are copied out. Only a Mac can open one.
    Dmg,
}

/// The archive format of a download, from its name. None: not an archive (an AppImage,
/// exe or apk), kept as it is.
pub fn format(file_name: &str) -> Option<Format> {
    let n = file_name.to_lowercase();
    // Some projects publish `.tar_.xz`-style names (`xenia_canary_linux.tar_.xz`).
    let n = n.replace(".tar_.", ".tar.").replace("_.xz", ".xz");
    if n.ends_with(".zip") {
        Some(Format::Zip)
    } else if n.ends_with(".7z") {
        Some(Format::SevenZip)
    } else if n.ends_with(".tar") {
        Some(Format::Tar)
    } else if n.ends_with(".tar.gz") || n.ends_with(".tgz") {
        Some(Format::TarGz)
    } else if n.ends_with(".tar.xz") || n.ends_with(".txz") {
        Some(Format::TarXz)
    } else if n.ends_with(".dmg") {
        Some(Format::Dmg)
    } else {
        None
    }
}

pub fn is_archive(file_name: &str) -> bool {
    format(file_name).is_some()
}

/// `name` as a path inside `out`, or None when it would escape (absolute, `..`, drive).
fn inside(out: &Path, name: &str) -> Option<PathBuf> {
    let rel = Path::new(name.trim_start_matches(['/', '\\']));
    let mut path = out.to_path_buf();
    for c in rel.components() {
        match c {
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (path != out).then_some(path)
}

fn unpack_7z(archive: &Path, out: &Path) -> Result<(), String> {
    let mut reader = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty())
        .map_err(|e| format!("Could not open the 7z file: {e}"))?;
    let mut problem = None;
    reader
        .for_each_entries(|entry, data| {
            // Windows-style separators inside 7z files.
            let name = entry.name().replace('\\', "/");
            let Some(path) = inside(out, &name) else {
                problem = Some(format!("The 7z file has an unsafe entry: {name}"));
                return Ok(false);
            };
            if entry.is_directory() {
                std::fs::create_dir_all(&path)?;
                return Ok(true);
            }
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut file = File::create(&path)?;
            std::io::copy(data, &mut file)?;
            Ok(true)
        })
        .map_err(|e| format!("Could not unpack the 7z file: {e}"))?;
    problem.map_or(Ok(()), Err)
}

fn unpack_tar(reader: impl Read, out: &Path) -> Result<(), String> {
    let mut archive = tar::Archive::new(reader);
    archive.set_overwrite(true);
    for entry in archive.entries().map_err(|e| format!("Could not read the tar file: {e}"))? {
        let mut entry = entry.map_err(|e| format!("Could not read the tar file: {e}"))?;
        // `unpack_in` refuses entries (and links) that would land outside `out`.
        let unpacked = entry.unpack_in(out).map_err(|e| format!("Could not unpack the tar file: {e}"))?;
        if !unpacked {
            let name = entry.path().map(|p| p.display().to_string()).unwrap_or_default();
            return Err(format!("The tar file has an unsafe entry: {name}"));
        }
    }
    Ok(())
}

/// Unpacks `archive` into `out`, which is created. Blocking; run it off the async runtime.
pub fn unpack(archive: &Path, out: &Path) -> Result<(), String> {
    let format = format(&archive.file_name().unwrap_or_default().to_string_lossy())
        .ok_or_else(|| format!("{} is not an archive Romora can unpack", archive.display()))?;
    std::fs::create_dir_all(out).map_err(|e| format!("Could not create {}: {e}", out.display()))?;
    let open = || File::open(archive).map(BufReader::new).map_err(|e| format!("Could not open {}: {e}", archive.display()));
    let unpacked = match format {
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(open()?).map_err(|e| format!("Could not open the zip: {e}"))?;
            // `extract` refuses entries that would land outside `out`.
            zip.extract(out).map_err(|e| format!("Could not unpack: {e}"))
        }
        Format::SevenZip => unpack_7z(archive, out),
        Format::Tar => unpack_tar(open()?, out),
        Format::TarGz => unpack_tar(flate2::read::GzDecoder::new(open()?), out),
        Format::TarXz => unpack_tar(lzma_rust2::XzReader::new(open()?, true), out),
        Format::Dmg => unpack_dmg(archive, out),
    };
    unpacked?;
    if cfg!(target_os = "macos") && format != Format::Dmg {
        open_inner_images(out)?;
    }
    Ok(())
}

/// macOS: some projects zip their disk image. Its apps are copied out next to it.
fn open_inner_images(out: &Path) -> Result<(), String> {
    let mut images = Vec::new();
    for dir in [out.to_path_buf()].into_iter().chain(subfolders(out)) {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".app") {
                return Ok(());
            }
            if name.ends_with(".dmg") && e.path().is_file() {
                images.push(e.path());
            }
        }
    }
    for image in images {
        unpack_dmg(&image, image.parent().unwrap_or(out))?;
        let _ = std::fs::remove_file(&image);
    }
    Ok(())
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|it| it.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}

/// Mounts the disk image read-only and out of sight, copies every app on it (`ditto` keeps
/// the bundle's links, permissions and signature intact), then unmounts it.
#[cfg(target_os = "macos")]
fn unpack_dmg(image: &Path, out: &Path) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    // Mounted outside the download folder, so nothing ever copies from a volume left behind.
    let mount = std::env::temp_dir().join(format!("romora-dmg-{}-{}", std::process::id(), out.file_name().unwrap_or_default().to_string_lossy()));
    let _ = std::fs::remove_dir_all(&mount);
    std::fs::create_dir_all(&mount).map_err(|e| format!("Could not create {}: {e}", mount.display()))?;
    let mut attach = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-noverify", "-mountpoint"])
        .arg(&mount)
        .arg(image)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not open the disk image: {e}"))?;
    // Images with a licence ask to agree on the terminal first.
    if let Some(mut stdin) = attach.stdin.take() {
        let _ = stdin.write_all(b"Y\n");
    }
    let attached = attach.wait_with_output().map_err(|e| format!("Could not open the disk image: {e}"))?;
    if !attached.status.success() {
        let _ = std::fs::remove_dir(&mount);
        return Err(format!("Could not open the disk image: {}", String::from_utf8_lossy(&attached.stderr).trim()));
    }

    let copied = (|| {
        let apps = apps_on_image(&mount, 0);
        if apps.is_empty() {
            return Err("The disk image has no app on it".to_string());
        }
        for app in apps {
            let dest = out.join(app.file_name().unwrap_or_default());
            let status = Command::new("/usr/bin/ditto")
                .arg(&app)
                .arg(&dest)
                .status()
                .map_err(|e| format!("Could not copy {}: {e}", app.display()))?;
            if !status.success() {
                return Err(format!("Could not copy {} from the disk image", app.display()));
            }
        }
        Ok(())
    })();

    // A volume Spotlight or Finder is still reading may refuse once; try again before giving up.
    let detached = (0..3).any(|attempt| {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        Command::new("/usr/bin/hdiutil").args(["detach", "-quiet", "-force"]).arg(&mount).status().is_ok_and(|s| s.success())
    });
    if detached {
        let _ = std::fs::remove_dir(&mount);
    }
    copied?;
    if !detached {
        return Err(format!("Could not close the disk image at {}", mount.display()));
    }
    Ok(())
}

/// Apps on a mounted image, at its root or in folders a few levels down. Links (such as the
/// usual `Applications` shortcut) are not followed.
#[cfg(target_os = "macos")]
fn apps_on_image(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.flatten() {
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = e.path();
        if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("app")) {
            out.push(path);
        } else if depth < 2 {
            out.extend(apps_on_image(&path, depth + 1));
        }
    }
    out
}

#[cfg(not(target_os = "macos"))]
fn unpack_dmg(image: &Path, _out: &Path) -> Result<(), String> {
    Err(format!("{} is a macOS disk image; only a Mac can open it", image.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-archive-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn knows_formats_by_name() {
        assert_eq!(format("mGBA-0.10.5-win64.7z"), Some(Format::SevenZip));
        assert_eq!(format("X.ZIP"), Some(Format::Zip));
        assert_eq!(format("xenia_canary_linux.tar_.xz"), Some(Format::TarXz));
        assert_eq!(format("app.tar.gz"), Some(Format::TarGz));
        assert_eq!(format("a.tar"), Some(Format::Tar));
        assert_eq!(format("DuckStation-x64.AppImage"), None);
        assert_eq!(format("ares-macos-universal.DMG"), Some(Format::Dmg));
        assert_eq!(format("azahar.apk"), None);
    }

    #[test]
    fn keeps_entries_inside_the_folder() {
        let out = Path::new("/out");
        assert_eq!(inside(out, "bin/run"), Some(PathBuf::from("/out/bin/run")));
        assert_eq!(inside(out, "/abs/run"), Some(PathBuf::from("/out/abs/run")));
        assert_eq!(inside(out, "../evil"), None);
        assert_eq!(inside(out, "a/../../evil"), None);
        assert_eq!(inside(out, "./"), None);
    }

    fn tar_bytes() -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_size(2);
        h.set_mode(0o755);
        h.set_cksum();
        b.append_data(&mut h, "xenia/xenia_canary", &b"hi"[..]).unwrap();
        b.into_inner().unwrap()
    }

    #[test]
    fn unpacks_tar_gz_and_xz() {
        let dir = tmp("tar");
        let gz = dir.join("a.tar.gz");
        let mut enc = flate2::write::GzEncoder::new(File::create(&gz).unwrap(), flate2::Compression::fast());
        enc.write_all(&tar_bytes()).unwrap();
        enc.finish().unwrap();
        unpack(&gz, &dir.join("gz")).unwrap();
        assert_eq!(std::fs::read(dir.join("gz/xenia/xenia_canary")).unwrap(), b"hi");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("gz/xenia/xenia_canary")).unwrap().permissions().mode();
            assert!(mode & 0o111 != 0, "execute bit kept");
        }

        let xz = dir.join("b.tar_.xz");
        let mut w = lzma_rust2::XzWriter::new(File::create(&xz).unwrap(), lzma_rust2::XzOptions::default()).unwrap();
        w.write_all(&tar_bytes()).unwrap();
        w.finish().unwrap();
        unpack(&xz, &dir.join("xz")).unwrap();
        assert_eq!(std::fs::read(dir.join("xz/xenia/xenia_canary")).unwrap(), b"hi");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn unpacks_zip() {
        let dir = tmp("zip");
        let archive = dir.join("app.zip");
        let mut w = zip::ZipWriter::new(File::create(&archive).unwrap());
        w.start_file("bin/run.txt", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b"hi").unwrap();
        w.finish().unwrap();
        unpack(&archive, &dir.join("out")).unwrap();
        assert_eq!(std::fs::read(dir.join("out/bin/run.txt")).unwrap(), b"hi");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn unpacks_7z() {
        let dir = tmp("7z");
        std::fs::create_dir_all(dir.join("src/mGBA")).unwrap();
        std::fs::write(dir.join("src/mGBA/mGBA.exe"), b"hi").unwrap();
        let archive = dir.join("mGBA-win64.7z");
        sevenz_rust2::compress_to_path(dir.join("src"), &archive).unwrap();
        unpack(&archive, &dir.join("out")).unwrap();
        assert_eq!(std::fs::read(dir.join("out/mGBA/mGBA.exe")).unwrap(), b"hi");
        std::fs::remove_dir_all(dir).ok();
    }
}
