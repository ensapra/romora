//! Typed boundary between library code and platform storage providers.
mod adapter;
mod types;

pub use adapter::{cancel_copy, copy_saf_document, copy_saf_document_limited, copy_saf_tree_document, display_tree, import_root, list_saf_tree, local_status, managed_import_root, read_selected_file, tree_status};
pub use types::{LocalFolder, SafUri, Selection};

pub use crate::android_storage::{SafEntry, SafFileSelection, SafTreeSelection};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_distinct_local_and_saf_selections() {
        let local = std::env::temp_dir().join("romora-storage-test");
        assert!(matches!(Selection::parse(&json!(local.to_string_lossy().to_string())).unwrap(), Selection::Local(_)));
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
