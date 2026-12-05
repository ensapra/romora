//! Config values in this format are serialized strings, not inferred Rust values.
use std::collections::BTreeMap;
use serde_json::Value;
use super::{paths::Paths, profile::Profile};

pub fn write(profile: &Profile, paths: &Paths) -> Result<(), String> {
    for config in &profile.config {
        let path = paths.writable_place(&config.file)?;
        let existed = path.exists();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("Could not read {}: {e}", path.display())),
        };
        let mut defaults = BTreeMap::new();
        // These are the game's defaults, not a selected first choice.
        for setting in &profile.settings {
            let target = setting.get("in").and_then(Value::as_str).unwrap_or("main");
            if target == config.id.as_deref().unwrap_or("main") {
                if let Some(values) = setting.get("defaults").and_then(Value::as_object) {
                    for (key, value) in values {
                        defaults.insert(key.clone(), value.as_str().ok_or("A settings default must be a string")?.to_string());
                    }
                }
            }
        }
        if !existed { defaults.extend(config.initial.clone()); }
        defaults.extend(config.ensure.clone());
        let mut always = config.always.clone();
        if let Some(key) = &config.game_path {
            if let Some(value) = paths.values.get("input:game").or_else(|| paths.values.get("game")) {
            always.insert(key.clone(), match config.format.as_str() {
                "toml" => toml::Value::String(value.clone()).to_string(),
                "json" => serde_json::to_string(value).map_err(|e| e.to_string())?,
                _ => value.clone(),
            });
            }
        }
        let out = apply(&config.format, &text, &defaults, &always, paths)?;
        if text != out || !existed {
            if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            super::paths::confined(path.parent().ok_or("Invalid config path")?, &path)?;
            // Keep a recovery copy before the first manifest edit of an existing config.
            let backup = path.with_extension(format!("{}.romora-backup", path.extension().unwrap_or_default().to_string_lossy()));
            super::paths::confined(backup.parent().ok_or("Invalid config backup path")?, &backup)?;
            if existed {
                // exists() follows symlinks and reports false for a dangling link.
                // Reserve the backup name without following or replacing anything
                // already present there, then copy through the reserved handle.
                match std::fs::OpenOptions::new().write(true).create_new(true).open(&backup) {
                    Ok(mut file) => {
                        let mut original = std::fs::File::open(&path).map_err(|e| e.to_string())?;
                        std::io::copy(&mut original, &mut file).map_err(|e| e.to_string())?;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {},
                    Err(e) => return Err(e.to_string()),
                }
            }
            std::fs::write(&path, out).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

pub fn apply(format: &str, text: &str, defaults: &BTreeMap<String, String>, always: &BTreeMap<String, String>, paths: &Paths) -> Result<String, String> {
    fn fill_toml(paths: &Paths, value: &mut toml_edit::Value) -> Result<(), String> {
        match value {
            toml_edit::Value::String(text) => { *value = toml_edit::Value::from(paths.fill(text.value())?); }
            toml_edit::Value::Array(values) => { for value in values.iter_mut() { fill_toml(paths, value)?; } }
            toml_edit::Value::InlineTable(values) => { for (_, value) in values.iter_mut() { fill_toml(paths, value)?; } }
            _ => {},
        }
        Ok(())
    }
    fn fill_json(paths: &Paths, value: &mut Value) -> Result<(), String> {
        match value {
            Value::String(text) => *text = paths.fill(text)?,
            Value::Array(values) => { for value in values { fill_json(paths, value)?; } }
            Value::Object(values) => { for value in values.values_mut() { fill_json(paths, value)?; } }
            _ => {},
        }
        Ok(())
    }
    match format {
        "ini" => {
            let mut out = text.to_string();
            for (values, overwrite) in [(defaults, false), (always, true)] {
                for (key, value) in values {
                    let (section, key) = key.rsplit_once('/').map_or((None, key.as_str()), |(s, k)| (Some(s), k));
                    let old = crate::autosetup::ini::get(&out, section, key);
                    if overwrite || old.is_none_or(|v| v.is_empty()) {
                        out = crate::autosetup::ini::set(&out, section, key, &paths.fill(value)?);
                    }
                }
            }
            Ok(out)
        }
        "toml" => {
            let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("Invalid TOML config: {e}"))?;
            for (values, overwrite) in [(defaults, false), (always, true)] {
                for (key, value) in values {
                    let parts: Vec<_> = key.split('/').collect();
                    let (last, parents) = parts.split_last().ok_or("Empty config key")?;
                    let mut table = doc.as_table_mut();
                    for part in parents {
                        let entry = table.entry(part).or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
                        table = entry.as_table_mut().ok_or_else(|| format!("Config {key} is not a table"))?;
                    }
                    let empty = table.get(last).is_none_or(|v| v.as_str() == Some(""));
                    if overwrite || empty {
                        let mut value = value.parse::<toml_edit::Value>().map_err(|e| format!("Invalid TOML value for {key}: {e}"))?;
                        fill_toml(paths, &mut value)?;
                        table.insert(last, toml_edit::Item::Value(value));
                    }
                }
            }
            Ok(doc.to_string())
        }
        "json" => {
            let mut doc: Value = if text.trim().is_empty() { serde_json::json!({}) } else { serde_json::from_str(text).map_err(|e| format!("Invalid JSON config: {e}"))? };
            for (values, overwrite) in [(defaults, false), (always, true)] {
                for (key, value) in values {
                    let parts: Vec<_> = key.split('/').collect();
                    let (last, parents) = parts.split_last().ok_or("Empty config key")?;
                    let mut target = &mut doc;
                    for part in parents {
                        target = target.as_object_mut().ok_or_else(|| format!("Config {key} is not an object"))?
                            .entry(part.to_string()).or_insert_with(|| serde_json::json!({}));
                    }
                    let target = target.as_object_mut().ok_or_else(|| format!("Config {key} is not an object"))?;
                    if overwrite || target.get(*last).is_none_or(|v| v.is_null() || v.as_str() == Some("")) {
                        let mut value = serde_json::from_str(value).unwrap_or(Value::String(value.clone()));
                        fill_json(paths, &mut value)?;
                        target.insert(last.to_string(), value);
                    }
                }
            }
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
        }
        _ => Err(format!("Unsupported config format {format}")),
    }
}
