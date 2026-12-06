//! What kind of program a file is, from its first bytes: Windows (PE), Linux (ELF) or macOS
//! (Mach-O, thin or universal), and for which processors. So a Linux build that is really an
//! arm64 file, or a Windows "program" that is a text file, fails before a player finds out.

use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86,
    X86_64,
    Aarch64,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Binary {
    Windows(Arch),
    Linux(Arch),
    /// Every architecture a (universal) Mach-O file holds.
    Mac(Vec<Arch>),
    /// A shell script (`#!`) or Windows batch file.
    Script,
    Unknown,
}

impl std::fmt::Display for Binary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Binary::Windows(a) => write!(f, "Windows program, {a:?}"),
            Binary::Linux(a) => write!(f, "Linux program, {a:?}"),
            Binary::Mac(archs) => write!(f, "macOS program, {archs:?}"),
            Binary::Script => write!(f, "script"),
            Binary::Unknown => write!(f, "not a program"),
        }
    }
}

pub fn read(path: &Path) -> std::io::Result<Binary> {
    // Windows batch files have no header to read.
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd")) {
        return Ok(Binary::Script);
    }
    let mut head = Vec::with_capacity(4096);
    std::fs::File::open(path)?.take(4096).read_to_end(&mut head)?;
    Ok(parse(&head))
}

fn u16_le(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u32_be(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn mach_arch(cpu: u32) -> Arch {
    match cpu {
        0x0100_0007 => Arch::X86_64,
        0x0100_000c => Arch::Aarch64,
        7 => Arch::X86,
        _ => Arch::Other,
    }
}

pub fn parse(b: &[u8]) -> Binary {
    if b.starts_with(b"MZ") {
        let machine = u32_le(b, 0x3c)
            .map(|at| at as usize)
            .filter(|&at| b.get(at..at + 4) == Some(b"PE\0\0"))
            .and_then(|at| u16_le(b, at + 4));
        return match machine {
            Some(0x8664) => Binary::Windows(Arch::X86_64),
            Some(0x14c) => Binary::Windows(Arch::X86),
            Some(0xaa64) => Binary::Windows(Arch::Aarch64),
            Some(_) => Binary::Windows(Arch::Other),
            None => Binary::Unknown,
        };
    }
    if b.starts_with(b"\x7fELF") {
        return match u16_le(b, 0x12) {
            Some(62) => Binary::Linux(Arch::X86_64),
            Some(183) => Binary::Linux(Arch::Aarch64),
            Some(3) => Binary::Linux(Arch::X86),
            _ => Binary::Linux(Arch::Other),
        };
    }
    match u32_be(b, 0) {
        // Thin 64-bit Mach-O, little-endian on disk.
        Some(0xcffa_edfe) => return Binary::Mac(vec![u32_le(b, 4).map_or(Arch::Other, mach_arch)]),
        // Universal: a big-endian list of the architectures inside (fat_arch is 20 bytes, fat_arch_64 32).
        Some(magic @ (0xcafe_babe | 0xcafe_babf)) => {
            let size = if magic == 0xcafe_babe { 20 } else { 32 };
            let count = u32_be(b, 4).unwrap_or(0).min(16) as usize;
            let archs: Vec<Arch> = (0..count).filter_map(|i| u32_be(b, 8 + i * size)).map(mach_arch).collect();
            // Java class files share the magic; they list no sane architecture.
            if !archs.is_empty() && archs.iter().any(|a| *a != Arch::Other) {
                return Binary::Mac(archs);
            }
        }
        _ => {}
    }
    if b.starts_with(b"#!") {
        return Binary::Script;
    }
    Binary::Unknown
}

/// Whether a program of this kind runs on a catalog platform id. `Ok(Some(note))`: it runs,
/// with a caveat worth a warning.
pub fn fits(platform: &str, bin: &Binary) -> Result<Option<&'static str>, String> {
    if platform == "linux-x86_64" && *bin == Binary::Linux(Arch::X86) {
        return Ok(Some("32-bit, so it only starts where 32-bit libraries are installed"));
    }
    let ok = match (platform, bin) {
        (_, Binary::Script) => true,
        ("windows-x86_64", Binary::Windows(a)) => matches!(a, Arch::X86_64 | Arch::X86),
        ("linux-x86_64", Binary::Linux(a)) => *a == Arch::X86_64,
        ("linux-aarch64", Binary::Linux(a)) => *a == Arch::Aarch64,
        // `macos` is universal, or Intel-only that Apple silicon runs through Rosetta.
        ("macos", Binary::Mac(archs)) => archs.iter().any(|a| matches!(a, Arch::X86_64 | Arch::Aarch64)),
        ("macos-aarch64", Binary::Mac(archs)) => archs.contains(&Arch::Aarch64),
        ("macos-x86_64", Binary::Mac(archs)) => archs.contains(&Arch::X86_64),
        _ => false,
    };
    if ok {
        Ok(None)
    } else {
        Err(format!("is a {bin}, which does not run on {platform}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pe(machine: u16) -> Vec<u8> {
        let mut b = vec![0u8; 0x100];
        b[..2].copy_from_slice(b"MZ");
        b[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        b
    }

    fn elf(machine: u16) -> Vec<u8> {
        let mut b = vec![0u8; 0x40];
        b[..4].copy_from_slice(b"\x7fELF");
        b[0x12..0x14].copy_from_slice(&machine.to_le_bytes());
        b
    }

    #[test]
    fn reads_windows_and_linux_programs() {
        assert_eq!(parse(&pe(0x8664)), Binary::Windows(Arch::X86_64));
        assert_eq!(parse(&elf(183)), Binary::Linux(Arch::Aarch64));
        assert!(fits("windows-x86_64", &parse(&pe(0x14c))).is_ok());
        assert!(fits("windows-x86_64", &parse(&pe(0xaa64))).is_err());
        assert!(fits("linux-x86_64", &parse(&elf(62))).is_ok());
        assert!(fits("linux-x86_64", &parse(&elf(183))).is_err());
        assert!(fits("linux-aarch64", &parse(&elf(183))).is_ok());
        assert_eq!(fits("linux-x86_64", &parse(&elf(3))).map(|n| n.is_some()), Ok(true), "32-bit runs, with a warning");
        assert!(fits("windows-x86_64", &parse(&elf(62))).is_err());
    }

    #[test]
    fn reads_thin_and_universal_mac_programs() {
        let mut thin = vec![0xcf, 0xfa, 0xed, 0xfe];
        thin.extend(0x0100_000cu32.to_le_bytes());
        assert_eq!(parse(&thin), Binary::Mac(vec![Arch::Aarch64]));
        assert!(fits("macos-aarch64", &parse(&thin)).is_ok());
        assert!(fits("macos-x86_64", &parse(&thin)).is_err());

        let mut fat = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2];
        for cpu in [0x0100_0007u32, 0x0100_000c] {
            fat.extend(cpu.to_be_bytes());
            fat.extend([0u8; 16]);
        }
        assert_eq!(parse(&fat), Binary::Mac(vec![Arch::X86_64, Arch::Aarch64]));
        assert!(fits("macos", &parse(&fat)).is_ok());
        assert!(fits("macos-x86_64", &parse(&fat)).is_ok());
    }

    #[test]
    fn text_is_not_a_program() {
        assert_eq!(parse(b"#!/bin/sh\nexec ./app"), Binary::Script);
        assert!(fits("linux-x86_64", &Binary::Script).is_ok());
        assert!(fits("linux-x86_64", &parse(b"<html>")).is_err());
    }
}
