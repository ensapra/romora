//! Config sync: the portable settings an Addon entry declares in `setup.sync` (graphics
//! options, enhancements, button bindings), read from and written into the program's own
//! config file so they follow the player between devices.
//!
//! Only declared keys are ever read or written, so a synced copy can never set anything else.
//! Values Romora owns (`setup.always`, the window setting, achievements) and anything that
//! looks like a folder path stay on each device.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::catalog::{ConfigFormat, Setup};
use crate::wildcard::wildcard;

use super::{config, ini};

/// Declared keys: section or table path (`""` for the top) to key patterns.
pub type Keys = BTreeMap<String, Vec<String>>;

/// Separates the section from the key in a synced value's name.
pub const SEP: char = '|';

/// Full dotted paths of every value Romora writes itself: never synced.
pub fn owned(setup: &Setup) -> Vec<String> {
    fn walk(table: &toml::Table, prefix: &str, out: &mut Vec<String>) {
        for (k, v) in table {
            let path = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
            match v {
                toml::Value::Table(t) => walk(t, &path, out),
                _ => out.push(path),
            }
        }
    }
    let mut out = Vec::new();
    walk(&setup.always, "", &mut out);
    for t in setup.window.all() {
        walk(t, "", &mut out);
    }
    if let Some(ra) = &setup.achievements {
        walk(&ra.values, "", &mut out);
    }
    out
}

/// A value that names a place on this device: it never syncs.
fn device_path(value: &Value) -> bool {
    let Some(s) = value.as_str() else { return false };
    let s = s.trim().trim_matches('"');
    let b = s.as_bytes();
    s.starts_with(['/', '~', '\\']) || s.contains("://") || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/'))
}

fn full(section: &str, key: &str) -> String {
    if section.is_empty() { key.to_string() } else { format!("{section}.{key}") }
}

/// Whether `key` (in `section`) is declared, not Romora's own, and `value` may travel.
fn syncs(format: ConfigFormat, keys: &Keys, owned: &[String], section: &str, key: &str, value: &Value) -> bool {
    // In TOML and JSON a declared table syncs what is inside it: match its first part.
    let head = match format {
        ConfigFormat::Ini => key,
        _ => key.split('.').next().unwrap_or(key),
    };
    let declared = keys.get(section).is_some_and(|p| p.iter().any(|p| wildcard(p, head)));
    declared && !value.is_null() && !device_path(value) && !owned.contains(&full(section, key)) && !key.contains("$__toml")
}

/// Every declared value in `text`, by `section|key`. INI values are kept as written (quotes
/// included); TOML and JSON values as JSON. Tables inside a declared key are flattened to
/// `key.inner` names.
pub fn read(format: ConfigFormat, text: &str, keys: &Keys, owned: &[String]) -> Result<BTreeMap<String, Value>, String> {
    let mut out = BTreeMap::new();
    if format == ConfigFormat::Ini {
        for section in keys.keys() {
            for (k, v) in ini::section(text, (!section.is_empty()).then_some(section.as_str())) {
                let v = Value::String(v);
                if syncs(format, keys, owned, section, &k, &v) {
                    out.insert(format!("{section}{SEP}{k}"), v);
                }
            }
        }
        return Ok(out);
    }
    let doc: Value = match format {
        ConfigFormat::Toml => {
            let t: toml::Table = text.parse().map_err(|e| format!("not valid TOML: {e}"))?;
            serde_json::to_value(t).map_err(|e| e.to_string())?
        }
        _ => serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?,
    };
    fn leaves(prefix: String, v: &Value, out: &mut Vec<(String, Value)>) {
        match v {
            Value::Object(o) => o.iter().for_each(|(k, v)| leaves(format!("{prefix}.{k}"), v, out)),
            other => out.push((prefix, other.clone())),
        }
    }
    for section in keys.keys() {
        let table = section.split('.').filter(|p| !p.is_empty()).try_fold(&doc, |t, part| t.get(part));
        let Some(Value::Object(table)) = table else { continue };
        let mut found = Vec::new();
        for (k, v) in table {
            leaves(k.clone(), v, &mut found);
        }
        for (k, v) in found {
            if syncs(format, keys, owned, section, &k, &v) {
                out.insert(format!("{section}{SEP}{k}"), v);
            }
        }
    }
    Ok(out)
}

/// `text` with the given `section|key` values written in. Anything not declared, Romora's
/// own, or a device path is left out. The text comes back unchanged when nothing changed.
pub fn write(format: ConfigFormat, text: &str, values: &BTreeMap<String, Value>, keys: &Keys, owned: &[String]) -> Result<String, String> {
    let mut entries = Vec::new();
    for (name, value) in values {
        let Some((section, key)) = name.split_once(SEP) else { continue };
        if !syncs(format, keys, owned, section, key, value) {
            continue;
        }
        let (path, value) = match format {
            ConfigFormat::Ini => {
                let Some(s) = value.as_str() else { continue };
                let mut path: Vec<String> = (!section.is_empty()).then(|| section.to_string()).into_iter().collect();
                path.push(key.to_string());
                (path, toml::Value::String(s.to_string()))
            }
            _ => {
                let path = section.split('.').chain(key.split('.')).filter(|p| !p.is_empty()).map(str::to_string).collect();
                let Ok(v) = toml::Value::try_from(value) else { continue };
                (path, v)
            }
        };
        entries.push(config::Entry { path, value });
    }
    if entries.is_empty() {
        return Ok(text.to_string());
    }
    config::apply(format, text, &entries, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn keys(pairs: &[(&str, &[&str])]) -> Keys {
        pairs.iter().map(|(s, k)| (s.to_string(), k.iter().map(|k| k.to_string()).collect())).collect()
    }

    #[test]
    fn ini_reads_and_writes_only_declared_keys() {
        let text = "[GPU]\nRenderer = Vulkan\nResolutionScale = 4\nPGXPEnable = true\n[BIOS]\nSearchDirectory = C:\\bios\n";
        let k = keys(&[("GPU", &["ResolutionScale", "PGXP*"]), ("BIOS", &["*"])]);
        let got = read(ConfigFormat::Ini, text, &k, &[]).unwrap();
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got["GPU|ResolutionScale"], json!("4"));

        let mut remote = got.clone();
        remote.insert("GPU|ResolutionScale".into(), json!("2"));
        remote.insert("GPU|Renderer".into(), json!("OpenGL"));
        remote.insert("BIOS|SearchDirectory".into(), json!("/home/x/bios"));
        let out = write(ConfigFormat::Ini, text, &remote, &k, &[]).unwrap();
        assert!(out.contains("ResolutionScale = 2") && out.contains("Renderer = Vulkan") && out.contains("C:\\bios"), "{out}");
    }

    #[test]
    fn romora_owned_values_and_paths_never_sync() {
        let text = "[Folders]\nBios = /b\nTheme = dark\n[UI]\nStartFullscreen = true\n";
        let k = keys(&[("Folders", &["*"]), ("UI", &["*"])]);
        let got = read(ConfigFormat::Ini, text, &k, &["UI.StartFullscreen".into()]).unwrap();
        assert_eq!(got.keys().collect::<Vec<_>>(), ["Folders|Theme"]);
        for p in ["\"/storage/emulated/0\"", "D:/x", "~/x", "\\\\nas\\x", "file://x"] {
            assert!(device_path(&json!(p)), "{p}");
        }
        assert!(!device_path(&json!("SDL-0/FaceSouth")) && !device_path(&json!(3)));
    }

    #[test]
    fn retroarch_style_files_keep_their_quotes() {
        let text = "video_smooth = \"true\"\nsavefile_directory = \"/x\"\n";
        let k = keys(&[("", &["video_smooth", "savefile_directory"])]);
        let got = read(ConfigFormat::Ini, text, &k, &[]).unwrap();
        assert_eq!(got.len(), 1);
        let out = write(ConfigFormat::Ini, text, &[("|video_smooth".to_string(), json!("\"false\""))].into(), &k, &[]).unwrap();
        assert_eq!(out, "video_smooth = \"false\"\nsavefile_directory = \"/x\"\n");
    }

    #[test]
    fn json_tables_flatten_and_write_back() {
        let text = "{\n    \"CVars\": {\n        \"gEnhancements\": {\"FastText\": 1, \"Bow\": {\"Fast\": 0}},\n        \"gSettings\": {\"InternalResolution\": 2.0, \"SdlWindowedFullscreen\": 1}\n    },\n    \"Window\": {\"Width\": 640}\n}\n";
        let k = keys(&[("CVars.gEnhancements", &["*"]), ("CVars.gSettings", &["InternalResolution", "SdlWindowedFullscreen"])]);
        let owned = vec!["CVars.gSettings.SdlWindowedFullscreen".to_string()];
        let got = read(ConfigFormat::Json, text, &k, &owned).unwrap();
        assert_eq!(got.keys().collect::<Vec<_>>(), ["CVars.gEnhancements|Bow.Fast", "CVars.gEnhancements|FastText", "CVars.gSettings|InternalResolution"]);

        let mut remote = got.clone();
        remote.insert("CVars.gEnhancements|Bow.Fast".into(), json!(1));
        remote.insert("CVars.gSettings|SdlWindowedFullscreen".into(), json!(0));
        let out = write(ConfigFormat::Json, text, &remote, &k, &owned).unwrap();
        let doc: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(doc["CVars"]["gEnhancements"]["Bow"]["Fast"], 1);
        assert_eq!(doc["CVars"]["gSettings"]["SdlWindowedFullscreen"], 1);
        assert_eq!(doc["Window"]["Width"], 640);
        // Nothing new: the file stays byte for byte.
        assert_eq!(write(ConfigFormat::Json, text, &read(ConfigFormat::Json, text, &k, &owned).unwrap(), &k, &owned).unwrap(), text);
    }

    #[test]
    fn toml_reads_nested_tables() {
        let text = "[display.quality]\nsurface_scale = 2\n[display.ui]\nfit = \"scale\"\n[sys.files]\nbootrom_path = \"/b/mcpx.bin\"\n";
        let k = keys(&[("display.quality", &["surface_scale"]), ("display.ui", &["fit"]), ("sys.files", &["*"])]);
        let got = read(ConfigFormat::Toml, text, &k, &[]).unwrap();
        assert_eq!(got.len(), 2);
        let out = write(ConfigFormat::Toml, text, &[("display.quality|surface_scale".to_string(), json!(3))].into(), &k, &[]).unwrap();
        assert!(out.contains("surface_scale = 3") && out.contains("bootrom_path"), "{out}");
    }
}
