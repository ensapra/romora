use std::path::PathBuf;

/// A filesystem folder selected on platforms with native filesystem access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFolder(PathBuf);

/// An opaque Storage Access Framework document/tree identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafUri(String);

impl SafUri {
    pub fn parse(value: impl Into<String>) -> Result<Self, String> {
        let value = value.into();
        let parsed = reqwest::Url::parse(&value).map_err(|_| "Unsupported storage URI")?;
        if parsed.scheme() != "content" || parsed.host_str().is_none() { return Err("Unsupported storage URI".into()); }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str { &self.0 }
}

impl LocalFolder {
    pub fn parse(value: impl Into<PathBuf>) -> Result<Self, String> {
        let path = value.into();
        if !path.is_absolute() || path.as_os_str().is_empty() {
            return Err("Choose an absolute folder path".into());
        }
        if path.to_str().is_some_and(|s| s.contains("://")) {
            return Err("Storage URIs must use a SAF selection".into());
        }
        Ok(Self(path))
    }
    pub fn path(&self) -> &std::path::Path { &self.0 }
    pub fn into_path(self) -> PathBuf { self.0 }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Local(LocalFolder),
    SafTree { uri: SafUri, label: String },
}

impl Selection {
    pub fn parse(value: &serde_json::Value) -> Result<Self, String> {
        if let Some(path) = value.as_str() {
            return Ok(Self::Local(LocalFolder::parse(PathBuf::from(path))?));
        }
        if value.get("kind").and_then(serde_json::Value::as_str) == Some("saf-tree") {
            let uri = value.get("uri").and_then(serde_json::Value::as_str)
                .ok_or("Folder access is missing")?;
            let label = value.get("label").and_then(serde_json::Value::as_str)
                .unwrap_or("Games folder").to_string();
            return Ok(Self::SafTree { uri: SafUri::parse(uri)?, label });
        }
        Err("Choose a valid folder".into())
    }
}
