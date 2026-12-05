//! Metadata and construction rules for configured game providers.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct SourceFieldInfo {
    pub id: String,
    pub label: String,
    pub kind: &'static str,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceTypeInfo {
    pub id: String,
    pub label: String,
    pub fields: Vec<SourceFieldInfo>,
}

fn field(id: &str, label: &str, kind: &'static str, required: bool) -> SourceFieldInfo {
    SourceFieldInfo { id: id.into(), label: label.into(), kind, required }
}

/// Providers that can be added to a library. Keeping this registry separate from setup UI
/// means the UI can render provider forms from metadata and new providers can be registered
/// without changing its provider-specific flow.
pub fn source_types() -> Vec<SourceTypeInfo> {
    vec![
        SourceTypeInfo {
            id: "folder".into(),
            label: "Folder on this device".into(),
            fields: vec![field("path", "Folder", "directory", true), field("name", "Name", "text", false)],
        },
        SourceTypeInfo {
            id: "romm".into(),
            label: "RomM server".into(),
            fields: vec![
                field("url", "Server address", "text", true),
                field("username", "Username", "text", true),
                field("password", "Password", "password", true),
                field("name", "Name", "text", false),
            ],
        },
    ]
}

pub fn contains(id: &str) -> bool {
    source_types().iter().any(|source| source.id == id)
}
