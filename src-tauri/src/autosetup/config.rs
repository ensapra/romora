//! Writing an emulator's settings into its own config file. `always` values (folders Romora
//! owns) are set before every game; `defaults` only when the key is missing, so anything the
//! player changes in the emulator afterwards stays.

use crate::catalog::ConfigFormat;

use super::ini;
#[cfg(not(target_os = "android"))]
use super::values::Values;

/// One setting: its path (section and key for INI, table path for TOML) and value.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: Vec<String>,
    pub value: toml::Value,
}

/// Flattens nested catalog tables (`[setup.always.BIOS] SearchDirectory = "{bios}"`) into
/// entries, filling placeholders in string values.
#[cfg(not(target_os = "android"))]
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

/// A JSON path part naming one item of a list by its fields: `Paths[System=GB,Type=Save RAM]`
/// is the object in the `Paths` list whose `System` is `GB` and `Type` is `Save RAM`. Romora
/// adds the item when the list has none.
fn array_item(part: &str) -> Option<(&str, Vec<(&str, &str)>)> {
    let (name, rest) = part.split_once('[')?;
    let fields = rest.strip_suffix(']')?;
    let wanted: Option<Vec<_>> = fields.split(',').map(|f| f.split_once('=')).collect();
    let wanted = wanted.filter(|w| !w.is_empty() && !name.is_empty())?;
    Some((name, wanted))
}

/// Edits only the given keys of a JSON object, keeping every other key and its order. The
/// text comes back unchanged when nothing needed changing.
fn apply_json(text: &str, always: &[Entry], defaults: &[Entry]) -> Result<String, String> {
    use serde_json::{Map, Value};
    let mut doc: Value = if text.trim().is_empty() {
        Value::Object(Map::new())
    } else {
        serde_json::from_str(text).map_err(|e| format!("the config file is not valid JSON: {e}"))?
    };
    let mut changed = false;
    for (entries, overwrite) in [(defaults, false), (always, true)] {
        for e in entries {
            let (key, parents) = e.path.split_last().expect("entries always have a key");
            let mut table = doc.as_object_mut().ok_or("the config file is not a JSON object")?;
            for part in parents {
                let slot = match array_item(part) {
                    Some((name, wanted)) => {
                        let list = table
                            .entry(name.to_string())
                            .or_insert_with(|| Value::Array(Vec::new()))
                            .as_array_mut()
                            .ok_or_else(|| format!("`{name}` in {} is not a list", e.path.join(".")))?;
                        let matches = |v: &Value| wanted.iter().all(|(k, want)| v.get(k).and_then(Value::as_str) == Some(want));
                        let at = match list.iter().position(matches) {
                            Some(i) => i,
                            None => {
                                let item = wanted.iter().map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect();
                                list.push(Value::Object(item));
                                changed = true;
                                list.len() - 1
                            }
                        };
                        &mut list[at]
                    }
                    None => table.entry(part.clone()).or_insert_with(|| Value::Object(Map::new())),
                };
                table = slot.as_object_mut().ok_or_else(|| format!("`{part}` in {} is not an object", e.path.join(".")))?;
            }
            if matches!(e.value, toml::Value::Datetime(_)) {
                return Err(format!("{} is a date, which JSON has no type for", e.path.join(".")));
            }
            let wanted = serde_json::to_value(&e.value).map_err(|err| err.to_string())?;
            if table.get(key) == Some(&wanted) || (!overwrite && table.contains_key(key)) {
                continue;
            }
            table.insert(key.clone(), wanted);
            changed = true;
        }
    }
    if !changed {
        return Ok(text.to_string());
    }
    // Keep the file's own indent (programs using nlohmann::json write 4 spaces).
    let indent = text
        .lines()
        .skip(1)
        .find(|l| l.starts_with([' ', '\t']))
        .map(|l| &l[..l.len() - l.trim_start().len()])
        .unwrap_or("    ");
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes()));
    serde::Serialize::serialize(&doc, &mut ser).map_err(|e| e.to_string())?;
    Ok(String::from_utf8(out).map_err(|e| e.to_string())? + "\n")
}

/// `text` (the current config file, or empty) with the settings applied.
pub fn apply(format: ConfigFormat, text: &str, always: &[Entry], defaults: &[Entry]) -> Result<String, String> {
    match format {
        ConfigFormat::Ini => Ok(apply_ini(text, always, defaults)),
        ConfigFormat::Toml => apply_toml(text, always, defaults),
        ConfigFormat::Json => apply_json(text, always, defaults),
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

    #[test]
    fn json_edits_only_its_keys() {
        let always = entries(&table("[Window.Fullscreen]\nEnabled = false\n[CVars.gSettings]\nSdlWindowedFullscreen = 1"), &values()).unwrap();
        let text = "{\n    \"Zoom\": 2,\n    \"Window\": {\"Fullscreen\": {\"Enabled\": true, \"Width\": 1920}}\n}";
        let out = apply(ConfigFormat::Json, text, &always, &[]).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(doc["Window"]["Fullscreen"], serde_json::json!({"Enabled": false, "Width": 1920}));
        assert_eq!(doc["CVars"]["gSettings"]["SdlWindowedFullscreen"], 1);
        assert_eq!(doc["Zoom"], 2);
        // The player's keys keep their order, and a file already right is left byte for byte.
        assert!(out.find("Zoom").unwrap() < out.find("Window").unwrap());
        assert_eq!(apply(ConfigFormat::Json, &out, &always, &[]).unwrap(), out);
        let wm = entries(&table("wm_option = \"Windowed\""), &values()).unwrap();
        assert_eq!(apply(ConfigFormat::Json, "", &wm, &[]).unwrap(), "{\n    \"wm_option\": \"Windowed\"\n}\n");
        // The file's own indent and float values come back as they were.
        let two = "{\n  \"scale\": 1.5,\n  \"wm_option\": \"Fullscreen\"\n}\n";
        assert_eq!(apply(ConfigFormat::Json, two, &wm, &[]).unwrap(), "{\n  \"scale\": 1.5,\n  \"wm_option\": \"Windowed\"\n}\n");
        let date = entries(&table("when = 1979-05-27"), &values()).unwrap();
        assert!(apply(ConfigFormat::Json, "{}", &date, &[]).is_err());
        assert!(apply(ConfigFormat::Json, "[1]", &wm, &[]).is_err());
        assert!(apply(ConfigFormat::Json, "{oops", &wm, &[]).is_err());
    }

    #[test]
    fn json_list_items_are_picked_by_their_fields() {
        let always = entries(&table("[PathEntries.\"Paths[System=GB_GBC_SGB,Type=Save RAM]\"]\nPath = \"{saves}\""), &values()).unwrap();
        // A new file: the item is made with its fields.
        let out = apply(ConfigFormat::Json, "", &always, &[]).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(doc["PathEntries"]["Paths"], serde_json::json!([{"System": "GB_GBC_SGB", "Type": "Save RAM", "Path": "/s/gba/Pokemon"}]));
        // An existing list: only the matching item changes, the rest stays as it was.
        let text = r#"{"PathEntries": {"Paths": [
            {"Type": "Save RAM", "Path": "./SaveRAM", "System": "NES"},
            {"Type": "Base", "Path": "./Gameboy", "System": "GB_GBC_SGB"},
            {"Type": "Save RAM", "Path": "./SaveRAM", "System": "GB_GBC_SGB"}
        ], "LastRomPath": "."}}"#;
        let out = apply(ConfigFormat::Json, text, &always, &[]).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
        let paths = doc["PathEntries"]["Paths"].as_array().unwrap();
        assert_eq!(paths.len(), 3);
        assert_eq!(paths[0]["Path"], "./SaveRAM");
        assert_eq!(paths[1]["Path"], "./Gameboy");
        assert_eq!(paths[2]["Path"], "/s/gba/Pokemon");
        assert_eq!(doc["PathEntries"]["LastRomPath"], ".");
        assert_eq!(apply(ConfigFormat::Json, &out, &always, &[]).unwrap(), out);
        // Something other than a list in the way is an error, not a silent overwrite.
        assert!(apply(ConfigFormat::Json, r#"{"PathEntries": {"Paths": 3}}"#, &always, &[]).is_err());
        assert_eq!(array_item("Paths"), None);
        assert_eq!(array_item("Paths[]"), None);
    }
}
