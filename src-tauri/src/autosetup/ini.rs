//! Reading and changing single values in an INI file while keeping everything else (other
//! keys, comments, order, line endings) exactly as the emulator wrote it.

/// A line's section header name, for `[Name]`.
fn header(line: &str) -> Option<&str> {
    let t = line.trim();
    t.strip_prefix('[')?.strip_suffix(']').map(str::trim)
}

/// The key of a `key = value` line.
fn key_of(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if t.starts_with(';') || t.starts_with('#') {
        return None;
    }
    t.split_once('=').map(|(k, _)| k.trim())
}

/// Line ranges of a section: the header's index (None for keys before any header) and the
/// index just past its last line.
fn section_bounds(lines: &[&str], section: Option<&str>) -> Option<(Option<usize>, usize)> {
    let start = match section {
        None => None,
        Some(name) => Some(lines.iter().position(|l| header(l) == Some(name))?),
    };
    let body = start.map_or(0, |s| s + 1);
    let end = lines[body..].iter().position(|l| header(l).is_some()).map_or(lines.len(), |p| body + p);
    Some((start, end))
}

fn find_key(lines: &[&str], section: Option<&str>, key: &str) -> Option<usize> {
    let (start, end) = section_bounds(lines, section)?;
    let body = start.map_or(0, |s| s + 1);
    (body..end).find(|&i| key_of(lines[i]) == Some(key))
}

/// The value of `key` in `section` (None: before any section header).
pub fn get(text: &str, section: Option<&str>, key: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let i = find_key(&lines, section, key)?;
    lines[i].split_once('=').map(|(_, v)| v.trim().to_string())
}

/// Every `key = value` line of `section` (None: before any section header), in file order.
pub fn section(text: &str, section: Option<&str>) -> Vec<(String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((start, end)) = section_bounds(&lines, section) else { return Vec::new() };
    let body = start.map_or(0, |s| s + 1);
    lines[body..end]
        .iter()
        .filter(|l| key_of(l).is_some())
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
        .collect()
}

/// `text` with `key` in `section` set to `value`, adding the key or section when missing.
pub fn set(text: &str, section: Option<&str>, key: &str, value: &str) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let line = format!("{key} = {value}");
    let view: Vec<&str> = lines.iter().map(String::as_str).collect();
    if let Some(i) = find_key(&view, section, key) {
        lines[i] = line;
    } else if let Some((start, end)) = section_bounds(&view, section) {
        // After the section's last non-blank line, so blank separators stay between sections.
        let body = start.map_or(0, |s| s + 1);
        let at = (body..end).rev().find(|&i| !view[i].trim().is_empty()).map_or(body, |i| i + 1);
        lines.insert(at, line);
    } else {
        // `section` is Some here: keys without a section always have bounds.
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(format!("[{}]", section.unwrap_or_default()));
        lines.push(line);
    }
    let mut out = lines.join(newline);
    out.push_str(newline);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "; made by the emulator\n[Main]\nStartFullscreen = false\nOther=1\n\n[BIOS]\nSearchDirectory = bios\n";

    #[test]
    fn reads_values() {
        assert_eq!(get(FILE, Some("Main"), "Other").as_deref(), Some("1"));
        assert_eq!(get(FILE, Some("BIOS"), "SearchDirectory").as_deref(), Some("bios"));
        assert_eq!(get(FILE, Some("BIOS"), "Other"), None);
        assert_eq!(get(FILE, Some("Nope"), "Other"), None);
    }

    #[test]
    fn lists_a_section() {
        assert_eq!(section(FILE, Some("Main")), [("StartFullscreen".to_string(), "false".to_string()), ("Other".into(), "1".into())]);
        assert_eq!(section("a = \"1\"\n[S]\nb=2\n", None), [("a".to_string(), "\"1\"".to_string())]);
        assert!(section(FILE, Some("Nope")).is_empty());
    }

    #[test]
    fn changes_one_line_and_keeps_the_rest() {
        let out = set(FILE, Some("Main"), "StartFullscreen", "true");
        assert_eq!(out, FILE.replace("StartFullscreen = false", "StartFullscreen = true"));
    }

    #[test]
    fn adds_keys_to_the_right_section() {
        let out = set(FILE, Some("Main"), "New", "x");
        assert_eq!(get(&out, Some("Main"), "New").as_deref(), Some("x"));
        assert!(out.contains("Other=1\nNew = x\n\n[BIOS]"), "{out}");
    }

    #[test]
    fn adds_missing_sections_and_works_on_empty_files() {
        let out = set(FILE, Some("Pad1"), "Up", "SDL-0/DPadUp");
        assert!(out.ends_with("SearchDirectory = bios\n\n[Pad1]\nUp = SDL-0/DPadUp\n"), "{out}");
        assert_eq!(set("", Some("ports.qt"), "savegamePath", "/s"), "[ports.qt]\nsavegamePath = /s\n");
        assert_eq!(set("", None, "a", "1"), "a = 1\n");
    }

    #[test]
    fn keeps_windows_line_endings_and_ignores_comments() {
        let text = "[Main]\r\n;Key = old\r\nKey = 1\r\n";
        let out = set(text, Some("Main"), "Key", "2");
        assert_eq!(out, "[Main]\r\n;Key = old\r\nKey = 2\r\n");
    }
}
