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
    #[serde(default, deserialize_with = "lenient::places_map")] pub folders: BTreeMap<String, Vec<Place>>,
    #[serde(default, deserialize_with = "lenient::one_or_many")] pub saves: Vec<String>,
    #[serde(default)] pub settings: Vec<Value>,
    #[serde(default)] pub exit_codes: BTreeMap<String, String>,
    #[serde(default)] pub games: Vec<Subgame>,
    #[serde(skip)] pub input_ids: std::collections::BTreeSet<String>,
}

#[derive(Debug, Deserialize)]
pub struct Step {
    #[serde(deserialize_with = "lenient::one_or_many")] pub program: Vec<String>,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Preparation {
    #[serde(deserialize_with = "lenient::one_or_many")] pub program: Vec<String>,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub env: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "lenient::one_or_many")] pub done: Vec<String>,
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
    #[serde(default, deserialize_with = "lenient::maybe_one_or_many")] pub saves: Option<Vec<String>>,
    pub title_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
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
#[serde(from = "lenient::PlaceForm")]
pub struct Place {
    pub path: String,
    pub condition: Option<String>,
}

/// Profiles in the wild sometimes give one path where the format lists several (`"file":
/// "{install}/settings.ini"`), or a bare path for a place. Both mean the obvious thing, so
/// they are read as a list of one rather than refusing the whole profile.
mod lenient {
    use super::*;
    use serde::Deserializer;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany<T> {
        Many(Vec<T>),
        One(T),
    }

    impl<T> From<OneOrMany<T>> for Vec<T> {
        fn from(v: OneOrMany<T>) -> Self {
            match v {
                OneOrMany::Many(list) => list,
                OneOrMany::One(one) => vec![one],
            }
        }
    }

    pub fn one_or_many<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
        OneOrMany::deserialize(d).map(Into::into)
    }

    pub fn maybe_one_or_many<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Vec<T>>, D::Error> {
        Option::<OneOrMany<T>>::deserialize(d).map(|v| v.map(Into::into))
    }

    pub fn places_map<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Vec<Place>>, D::Error> {
        let map = BTreeMap::<String, OneOrMany<Place>>::deserialize(d)?;
        Ok(map.into_iter().map(|(k, v)| (k, v.into())).collect())
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    pub enum PlaceForm {
        Path(String),
        Full {
            path: String,
            #[serde(rename = "if")]
            condition: Option<String>,
        },
    }

    impl From<PlaceForm> for Place {
        fn from(form: PlaceForm) -> Self {
            match form {
                PlaceForm::Path(path) => Place { path, condition: None },
                PlaceForm::Full { path, condition } => Place { path, condition },
            }
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Config {
    pub id: Option<String>,
    pub format: String,
    #[serde(deserialize_with = "lenient::one_or_many")] pub file: Vec<Place>,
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
