//! BIOS and firmware files an emulator needs before a game will start. They live in one
//! folder per console (`<emulators>/bios/<console>`), which the emulator is pointed at.

use std::path::{Path, PathBuf};

use crate::catalog::Bios;

/// `*` matches any run of characters, everything else must match ignoring case.
pub fn matches(pattern: &str, name: &str) -> bool {
    fn go(p: &[u8], n: &[u8]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some((b'*', rest)) => (0..=n.len()).any(|i| go(rest, &n[i..])),
            Some((c, rest)) => n.split_first().is_some_and(|(d, tail)| c.eq_ignore_ascii_case(d) && go(rest, tail)),
        }
    }
    go(pattern.as_bytes(), name.as_bytes())
}

fn file_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The file in `dir` that satisfies an entry: the first pattern wins, then the first name.
pub fn find(entry: &Bios, dir: &Path) -> Option<PathBuf> {
    let names = file_names(dir);
    entry
        .files
        .iter()
        .find_map(|pattern| names.iter().find(|n| matches(pattern, n)))
        .map(|n| dir.join(n))
}

/// Entries for this console.
pub fn for_system<'a>(all: &'a [Bios], system: &str) -> impl Iterator<Item = &'a Bios> {
    all.iter().filter(move |b| b.system == system)
}

/// Required entries for `system` with no matching file in `dir`.
pub fn missing<'a>(all: &'a [Bios], system: &str, dir: &Path) -> Vec<&'a Bios> {
    for_system(all, system).filter(|b| !b.optional && find(b, dir).is_none()).collect()
}

/// What to tell the player when files are missing.
pub fn message(emulator: &str, missing: &[&Bios], dir: &Path) -> String {
    let what: Vec<String> = missing
        .iter()
        .map(|b| match &b.hint {
            Some(h) => format!("{} ({h})", b.name),
            None => format!("{} ({})", b.name, b.files.join(", ")),
        })
        .collect();
    format!(
        "{emulator} needs {} to play this game. Put it in {} or add it to your RomM server's firmware, then press Play again.",
        what.join(" and "),
        dir.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bios(files: &[&str], optional: bool) -> Bios {
        Bios {
            system: "xbox".into(),
            name: "Xbox flash ROM".into(),
            id: Some("flash".into()),
            files: files.iter().map(|s| s.to_string()).collect(),
            optional,
            hint: None,
        }
    }

    #[test]
    fn glob_matching() {
        assert!(matches("*.bin", "SCPH5501.BIN"));
        assert!(matches("complex_4627*.bin", "Complex_4627v1.03.bin"));
        assert!(matches("mcpx_1.0.bin", "MCPX_1.0.bin"));
        assert!(!matches("*.bin", "scph5501.bin.txt"));
        assert!(!matches("mcpx_1.0.bin", "mcpx_1.0.bin.bak"));
        assert!(matches("*", ""));
    }

    #[test]
    fn finds_and_reports_missing_files() {
        let dir = std::env::temp_dir().join(format!("romora-bios-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let all = vec![bios(&["complex_4627*.bin", "*flash*.bin"], false), bios(&["*.qcow2"], true)];
        assert_eq!(missing(&all, "xbox", &dir).len(), 1);
        assert!(missing(&all, "psx", &dir).is_empty());

        std::fs::write(dir.join("my_flash.bin"), b"x").unwrap();
        std::fs::write(dir.join("Complex_4627.bin"), b"x").unwrap();
        // The first pattern wins over a file that sorts earlier.
        assert_eq!(find(&all[0], &dir), Some(dir.join("Complex_4627.bin")));
        assert!(missing(&all, "xbox", &dir).is_empty());

        let msg = message("xemu", &[&all[0]], &dir);
        assert!(msg.contains("xemu needs Xbox flash ROM (complex_4627*.bin, *flash*.bin)"), "{msg}");
        std::fs::remove_dir_all(dir).ok();
    }
}
