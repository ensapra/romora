//! Text made safe for web addresses and file names.

/// Percent-encodes everything but letters, digits and the characters in `keep`, as UTF-8.
pub fn percent_encode(text: &str, keep: &[u8]) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || keep.contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Text as one part of an address: a path segment or a query value.
pub fn url_escape(text: &str) -> String {
    percent_encode(text, b"-_.~")
}

/// A file name for an id such as `romm:123`. Files on players' disks are named by it, so it
/// must keep giving the same names.
pub fn id_file_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_become_safe_file_names() {
        assert_eq!(id_file_name("romm:123"), "romm_123");
        assert_eq!(id_file_name("folder:snes/Chrono Quest.sfc"), "folder_snes_Chrono_Quest_sfc");
    }

    #[test]
    fn addresses_are_encoded_as_utf8() {
        assert_eq!(url_escape("Pokémon & co.zip"), "Pok%C3%A9mon%20%26%20co.zip");
        assert_eq!(percent_encode("(USA)", b"()"), "(USA)");
    }
}
