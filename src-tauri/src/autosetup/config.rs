//! Writing an emulator's settings into its own config file. `always` values (folders Romora
//! owns) are set before every game; `defaults` only when the key is missing, so anything the
//! player changes in the emulator afterwards stays.

use crate::catalog::ConfigFormat;

use super::{ini, values::Values};

/// One setting: its path (section and key for INI, table path for TOML) and value.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: Vec<String>,
    pub value: toml::Value,
}

/// Flattens nested catalog tables (`[setup.always.BIOS] SearchDirectory = "{bios}"`) into
/// entries, filling placeholders in string values.
pub fn entries(table: &toml::Table, values: &Values) -> Result<Vec<Entry>, String> {
    fn walk(table: &toml::Table, prefix: &[String], values: &Values, out: &mut Vec<Entry>) -> Result<(), String> {
        for (k, v) in table {
            let mut path = prefix.to_vec();
            path.push(k.clone());
            match v {
                toml::Value::Table(t) => walk(t, &path, values, out)?,
                toml::Value::String(s) => out.push(Entry { path, value: toml::Value::String(values.fill(s)?) }),
                other => out.push(Entry { path, value: other.clone() }),
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(table, &[], values, &mut out)?;
    Ok(out)
}

/// INI text for a value. Booleans become `true`/`false`, which DuckStation and PCSX2 read;
/// emulators that want `1`/`0` get integers in their catalog entry.
fn ini_text(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn ini_key(path: &[String]) -> (Option<String>, &str) {
    let (key, section) = path.split_last().expect("entries always have a key");
    ((!section.is_empty()).then(|| section.join(".")), key)
}

fn apply_ini(text: &str, always: &[Entry], defaults: &[Entry]) -> String {
    let mut out = text.to_string();
    for e in defaults {
        let (section, key) = ini_key(&e.path);
        if ini::get(&out, section.as_deref(), key).is_none() {
            out = ini::set(&out, section.as_deref(), key, &ini_text(&e.value));
        }
    }
    for e in always {
        let (section, key) = ini_key(&e.path);
        let wanted = ini_text(&e.value);
        if ini::get(&out, section.as_deref(), key).as_deref() != Some(wanted.as_str()) {
            out = ini::set(&out, section.as_deref(), key, &wanted);
        }
    }
    out
}

fn edit_value(value: &toml::Value) -> Result<toml_edit::Value, String> {
    // Serialise through TOML text so every value type (arrays, dates) converts the same way.
    let text = toml::Value::to_string(value);
    text.parse::<toml_edit::Value>().map_err(|e| format!("could not convert {text}: {e}"))
}

/// Walks to (creating) the table holding `path`'s key. Fails when a value is in the way.
fn table_for<'a>(doc: &'a mut toml_edit::DocumentMut, path: &[String]) -> Result<&'a mut toml_edit::Table, String> {
    let mut table = doc.as_table_mut();
    for part in &path[..path.len() - 1] {
        let item = table.entry(part).or_insert_with(|| {
            let mut t = toml_edit::Table::new();
            t.set_implicit(true);
            toml_edit::Item::Table(t)
        });
        table = item.as_table_mut().ok_or_else(|| format!("`{part}` in {} is not a table", path.join(".")))?;
    }
    Ok(table)
}

fn apply_toml(text: &str, always: &[Entry], defaults: &[Entry]) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("the config file is not valid TOML: {e}"))?;
    for (entries, overwrite) in [(defaults, false), (always, true)] {
        for e in entries {
            let key = e.path.last().expect("entries always have a key");
            let table = table_for(&mut doc, &e.path)?;
            let wanted = edit_value(&e.value)?;
            let same = table.get(key).and_then(|i| i.as_value()).is_some_and(|v| v.to_string().trim() == wanted.to_string().trim());
            if same || (!overwrite && table.contains_key(key)) {
                continue;
            }
            table.insert(key, toml_edit::Item::Value(wanted));
        }
    }
    Ok(doc.to_string())
}

/// `text` (the current config file, or empty) with the settings applied.
pub fn apply(format: ConfigFormat, text: &str, always: &[Entry], defaults: &[Entry]) -> Result<String, String> {
    match format {
        ConfigFormat::Ini => Ok(apply_ini(text, always, defaults)),
        ConfigFormat::Toml => apply_toml(text, always, defaults),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap()
    }

    fn values() -> Values {
        let mut v = Values::default();
        v.set("saves", Path::new("/s/gba/Pokemon")).set("bios", Path::new("/b/gba"));
        v
    }

    #[test]
    fn flattens_nested_tables_and_fills_values() {
        let t = table("[\"ports.qt\"]\nsavegamePath = \"{saves}\"\n[Main]\nStartFullscreen = true\n");
        let e = entries(&t, &values()).unwrap();
        assert_eq!(e[0].path, ["Main", "StartFullscreen"]);
        assert_eq!(e[0].value, toml::Value::Boolean(true));
        assert_eq!(e[1].path, ["ports.qt", "savegamePath"]);
        assert_eq!(e[1].value.as_str(), Some("/s/gba/Pokemon"));
        assert!(entries(&table("a = \"{nope}\""), &values()).is_err());
    }

    #[test]
    fn ini_defaults_stay_once_the_player_changes_them() {
        let always = entries(&table("[BIOS]\nSearchDirectory = \"{bios}\""), &values()).unwrap();
        let defaults = entries(&table("[Main]\nStartFullscreen = true"), &values()).unwrap();
        let first = apply(ConfigFormat::Ini, "", &always, &defaults).unwrap();
        assert_eq!(ini::get(&first, Some("Main"), "StartFullscreen").as_deref(), Some("true"));
        assert_eq!(ini::get(&first, Some("BIOS"), "SearchDirectory").as_deref(), Some("/b/gba"));

        // The player turns fullscreen off and moves the BIOS folder by hand.
        let changed = ini::set(&ini::set(&first, Some("Main"), "StartFullscreen", "false"), Some("BIOS"), "SearchDirectory", "/elsewhere");
        let again = apply(ConfigFormat::Ini, &changed, &always, &defaults).unwrap();
        assert_eq!(ini::get(&again, Some("Main"), "StartFullscreen").as_deref(), Some("false"));
        assert_eq!(ini::get(&again, Some("BIOS"), "SearchDirectory").as_deref(), Some("/b/gba"));
        // Nothing to change: same text back.
        assert_eq!(apply(ConfigFormat::Ini, &again, &always, &defaults).unwrap(), again);
    }

    #[test]
    fn toml_keeps_comments_and_player_choices() {
        let always = entries(&table("[sys.files]\nbootrom_path = \"{bios}/mcpx_1.0.bin\""), &values()).unwrap();
        let defaults = entries(&table("[general]\nshow_welcome = false\n[display.window]\nfullscreen_on_startup = true"), &values()).unwrap();
        let text = "# xemu settings\n[display.window]\nfullscreen_on_startup = false # player's choice\n";
        let out = apply(ConfigFormat::Toml, text, &always, &defaults).unwrap();
        let doc: toml::Table = out.parse().unwrap();
        assert!(out.starts_with("# xemu settings"));
        assert!(out.contains("# player's choice"));
        assert_eq!(doc["display"]["window"]["fullscreen_on_startup"].as_bool(), Some(false));
        assert_eq!(doc["general"]["show_welcome"].as_bool(), Some(false));
        assert_eq!(doc["sys"]["files"]["bootrom_path"].as_str(), Some("/b/gba/mcpx_1.0.bin"));
        assert_eq!(apply(ConfigFormat::Toml, &out, &always, &defaults).unwrap(), out);
    }

    #[test]
    fn toml_refuses_to_replace_a_value_with_a_table() {
        let always = entries(&table("[general]\nx = 1"), &values()).unwrap();
        assert!(apply(ConfigFormat::Toml, "general = 3\n", &always, &[]).is_err());
        assert!(apply(ConfigFormat::Toml, "not toml = = =", &always, &[]).is_err());
    }
}
