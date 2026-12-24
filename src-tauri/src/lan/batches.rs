use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::staging;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeclaredUploadFile {
    pub relative_path: String,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadBatchManifest {
    pub batch_id: String,
    pub folder_id: Option<i64>,
    pub files: Vec<DeclaredUploadFile>,
}

impl UploadBatchManifest {
    pub fn write(&self, data_dir: &Path) -> Result<(), String> {
        let dir = staging::batch_dir(data_dir, &self.batch_id);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(dir.join("manifest.json"), raw).map_err(|e| e.to_string())
    }

    pub fn read(data_dir: &Path, batch_id: &str) -> Result<Self, String> {
        let path = staging::batch_dir(data_dir, batch_id).join("manifest.json");
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }

    pub fn declared_map(&self) -> HashMap<String, u64> {
        self.files
            .iter()
            .map(|f| (f.relative_path.clone(), f.total_bytes))
            .collect()
    }
}