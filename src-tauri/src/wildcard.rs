//! Name patterns where `*` stands for any run of characters, case ignored.

/// Whether `name` matches a pattern where `*` stands for any run of characters.
pub fn wildcard(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern.eq_ignore_ascii_case(name);
    }
    let name = name.to_lowercase();
    let mut rest = name.as_str();
    for (i, part) in parts.iter().map(|p| p.to_lowercase()).enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part.as_str()) else { return false };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part.as_str());
        } else {
            let Some(at) = rest.find(part.as_str()) else { return false };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_runs_and_ignores_case() {
        assert!(wildcard("ULUS*", "ulus10041DATA") && !wildcard("ULUS*", "NPJH5") && wildcard("a*c", "abc"));
        assert!(wildcard("resolution_factor*", "resolution_factor\\default") && wildcard("*", "x") && !wildcard("Key", "Key2"));
    }

    #[test]
    fn matches_bios_file_names() {
        assert!(wildcard("*.bin", "SCPH5501.BIN"));
        assert!(wildcard("complex_4627*.bin", "Complex_4627v1.03.bin"));
        assert!(wildcard("mcpx_1.0.bin", "MCPX_1.0.bin"));
        assert!(!wildcard("*.bin", "scph5501.bin.txt"));
        assert!(!wildcard("mcpx_1.0.bin", "mcpx_1.0.bin.bak"));
        assert!(wildcard("*", ""));
    }
}
