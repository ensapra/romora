//! Typed boundary between library code and platform storage providers.
mod adapter;
mod types;

pub use adapter::{display_tree, local_status, managed_import_root, tree_status, copy_saf_document, Status};
pub use types::{LocalFolder, Location, SafUri, Selection};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_distinct_local_and_saf_selections() {
        assert!(matches!(Selection::parse(&json!("/roms")).unwrap(), Selection::Local(_)));
        let selection = Selection::parse(&json!({"kind":"saf-tree","uri":"content://provider/tree/a","label":"ROMs"})).unwrap();
        assert!(matches!(selection, Selection::SafTree { uri, .. } if uri.as_str() == "content://provider/tree/a"));
    }

    #[test]
    fn rejects_paths_and_unknown_selection_kinds_as_saf_uris() {
        assert!(SafUri::parse("/storage/emulated/0/Roms").is_err());
        assert!(SafUri::parse("file:///storage/Roms").is_err());
        assert!(SafUri::parse("content:///tree/x").is_err());
        assert!(Selection::parse(&json!("content://provider/tree/x")).is_err());
        assert!(LocalFolder::parse("relative/roms").is_err());
        assert!(Selection::parse(&json!({"kind":"cloud","uri":"content://provider/a"})).is_err());
        assert!(Selection::parse(&json!({"kind":"saf-tree","uri":"/tmp/roms"})).is_err());
    }

    #[test]
    fn tree_display_decodes_provider_metadata_without_path_conversion() {
        let uri = SafUri::parse("content://provider/tree/primary%3ARoms%2FSNES").unwrap();
        assert_eq!(display_tree(&uri), "Internal storage / Roms / SNES");
    }
}
