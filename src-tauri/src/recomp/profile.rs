//! The public format, implemented independently from its JSON documentation.
use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub struct Profile {
    pub format: u32,
    pub repo: Option<String>,
    #[serde(default)] pub inputs: Vec<Input>,
    pub game: Option<LegacyGame>,
    #[serde(default)] pub start: Option<Step>,
    pub prepare: Option<Preparation>,
    #[serde(default)] pub config: Vec<Config>,
    #[serde(default)] pub folders: BTreeMap<String, Vec<Place>>,
    #[serde(default)] pub saves: Vec<String>,
    #[serde(default)] pub settings: Vec<Value>,
    #[serde(default)] pub exit_codes: BTreeMap<String, String>,
    #[serde(default)] pub games: Vec<Subgame>,
    #[serde(skip)] pub input_ids: std::collections::BTreeSet<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub program: Vec<String>,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preparation {
    pub program: Vec<String>,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub env: BTreeMap<String, String>,
    #[serde(default)] pub done: Vec<String>,
    pub label: Option<String>,
    #[serde(default)] pub keeps_copy: bool,
    #[serde(default)] pub options: Vec<PrepareOption>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PrepareOption {
    pub id: String,
    pub label: String,
    pub note: Option<String>,
    pub args: Vec<String>,
    pub os: Option<Vec<String>>,
    pub gpu: Option<String>,
    pub license: Option<License>,
    pub default: Option<bool>,
    #[serde(default)] pub required: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct License { pub name: String, pub url: String }

#[derive(Debug, Deserialize)]
pub struct Subgame {
    pub id: String,
    pub name: String,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub inputs: Vec<String>,
    pub saves: Option<Vec<String>>,
    pub title_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub id: String,
    pub label: String,
    pub help: Option<String>,
    pub role: Option<String>,
    #[serde(default)] pub optional: bool,
    pub shared: Option<String>,
    #[serde(default)] pub formats: Vec<InputFormat>,
    pub destination: Option<String>,
    pub into: Option<String>,
    pub name: Option<String>,
    pub extract: Option<String>,
    #[serde(default)] pub contains: Vec<String>,
    pub sha256: Option<String>,
    #[serde(default)] pub check: BTreeMap<String, Value>,
    #[serde(default)] pub dumps: Vec<Dump>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputFormat {
    #[serde(rename = "type")] pub kind: String,
    #[serde(default)] pub extensions: Vec<String>,
    #[serde(default)] pub requires: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dump { pub name: String, pub size: Option<u64>, pub crc32: String }

#[derive(Debug, Deserialize)]
pub struct LegacyGame {
    pub kind: Option<String>,
    pub label: Option<String>,
    #[serde(default)] pub check: BTreeMap<String, Value>,
    #[serde(default)] pub dumps: Vec<Dump>,
    pub update: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub path: String,
    #[serde(rename = "if")] pub condition: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub id: Option<String>,
    pub format: String,
    pub file: Vec<Place>,
    pub game_path: Option<String>,
    #[serde(default)] pub ensure: BTreeMap<String, String>,
    #[serde(default)] pub always: BTreeMap<String, String>,
    #[serde(default, rename = "new")] pub initial: BTreeMap<String, String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Choices {
    #[serde(default)] pub inputs: BTreeMap<String, String>,
    #[serde(default)] pub options: BTreeMap<String, bool>,
    #[serde(default)] pub invalid: std::collections::BTreeSet<String>,
    pub prepared_release: Option<String>,
    pub prepared_inputs: Option<String>,
    pub prepared_game: Option<String>,
    #[serde(default)] pub skipped: std::collections::BTreeSet<String>,
    #[serde(default)] pub checked: BTreeMap<String, String>,
    #[serde(default)] pub verified_dumps: BTreeMap<String, String>,
}
