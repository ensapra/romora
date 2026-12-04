//! The unpack step: zip, 7z and tar via `crate::archive`; other files are left as they are.

use std::path::{Path, PathBuf};

use super::error::Error;

pub fn is_archive(file_name: &str) -> bool {
    crate::archive::is_archive(file_name)
}

/// Unpacks `archive` into `out` (emptied first) and deletes the archive. Blocking.
pub fn unpack(archive: &Path, out: &Path) -> Result<PathBuf, Error> {
    if out.exists() {
        std::fs::remove_dir_all(out)?;
    }
    crate::archive::unpack(archive, out).map_err(Error::Extract)?;
    std::fs::remove_file(archive).ok();
    Ok(out.to_path_buf())
}

#[cfg(unix)]
pub fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
}

#[cfg(not(unix))]
pub fn make_executable(_path: &Path) {}

/// macOS: drops the "downloaded from the internet" mark from an install, if anything in
/// it carries one, so Gatekeeper does not stop the emulator on its first start. Best effort.
#[cfg(target_os = "macos")]
pub fn allow_to_run(dir: &Path) {
    let _ = std::process::Command::new("/usr/bin/xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(not(target_os = "macos"))]
pub fn allow_to_run(_dir: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn unpacks_zip_and_removes_it() {
        let dir = std::env::temp_dir().join(format!("romora-extract-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("app.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
            w.start_file("bin/run.txt", zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(b"hi").unwrap();
            w.finish().unwrap();
        }
        let out = unpack(&archive, &dir.join("app")).unwrap();
        assert_eq!(std::fs::read(out.join("bin/run.txt")).unwrap(), b"hi");
        assert!(!archive.exists());
        assert!(is_archive("X.ZIP") && !is_archive("x.AppImage"));
        std::fs::remove_dir_all(dir).ok();
    }
}
