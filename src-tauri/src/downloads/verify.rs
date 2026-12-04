//! Checks a downloaded file against a published digest such as GitHub's `sha256:…`.

use std::io::Read;
use std::path::Path;

use sha2::{Digest as _, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Digest {
    Sha256(String),
    Sha1(String),
}

impl Digest {
    /// `sha256:<hex>` or `sha1:<hex>`, as GitHub publishes them. Anything else is ignored.
    pub fn parse(s: &str) -> Option<Self> {
        let (algo, hex) = s.trim().split_once(':')?;
        let hex = hex.trim().to_ascii_lowercase();
        if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        match algo.to_ascii_lowercase().as_str() {
            "sha256" if hex.len() == 64 => Some(Digest::Sha256(hex)),
            "sha1" if hex.len() == 40 => Some(Digest::Sha1(hex)),
            _ => None,
        }
    }
}

/// True when `path` hashes to `digest`. Blocking: run it off the async runtime.
pub fn matches(path: &Path, digest: &Digest) -> std::io::Result<bool> {
    let mut file = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 16];
    let actual = match digest {
        Digest::Sha256(_) => {
            let mut h = Sha256::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
            }
            hex(&h.finalize())
        }
        Digest::Sha1(_) => {
            let mut h = sha1_smol::Sha1::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
            }
            h.digest().to_string()
        }
    };
    let expected = match digest {
        Digest::Sha256(h) | Digest::Sha1(h) => h,
    };
    Ok(&actual == expected)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_digests() {
        let h = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(Digest::parse(&format!("sha256:{h}")), Some(Digest::Sha256(h.into())));
        assert_eq!(Digest::parse(&format!("SHA256:{}", h.to_uppercase())), Some(Digest::Sha256(h.into())));
        assert_eq!(Digest::parse("sha256:abc"), None);
        assert_eq!(Digest::parse("md5:d41d8cd98f00b204e9800998ecf8427e"), None);
        assert_eq!(Digest::parse(""), None);
    }

    #[test]
    fn checks_files() {
        let path = std::env::temp_dir().join(format!("romora-verify-{}", std::process::id()));
        std::fs::write(&path, b"hello").unwrap();
        let good = Digest::parse("sha256:2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824").unwrap();
        let bad = Digest::parse("sha256:0000000000000000000000000000000000000000000000000000000000000000").unwrap();
        let sha1 = Digest::parse("sha1:aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d").unwrap();
        assert!(matches(&path, &good).unwrap());
        assert!(!matches(&path, &bad).unwrap());
        assert!(matches(&path, &sha1).unwrap());
        std::fs::remove_file(path).ok();
    }
}
