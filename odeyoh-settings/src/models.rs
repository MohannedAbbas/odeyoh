use std::path::PathBuf;

use odeyoh_models::{ModelStore, catalog};

/// One curated model row shown in the settings app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSummary {
    pub id: String,
    pub alias: String,
    pub name: String,
    pub installed: bool,
    pub license: String,
    pub download_mb: u64,
    pub installed_mb: u64,
    pub cache_dir: PathBuf,
}

impl ModelSummary {
    /// Status suffix label ("Installed" / "Not installed").
    pub fn status_label(&self) -> &'static str {
        if self.installed {
            "Installed"
        } else {
            "Not installed"
        }
    }

    /// Combined title shown in the model row.
    pub fn title(&self) -> String {
        format!("{} ({})", self.name, self.alias)
    }

    /// Secondary line with sizes and license.
    pub fn detail(&self) -> String {
        format!(
            "{} · {} MB download · {} MB on disk · {}",
            self.status_label(),
            self.download_mb,
            self.installed_mb,
            self.license
        )
    }
}

/// Summarize every curated model against `store`.
pub fn summaries(store: &ModelStore) -> Vec<ModelSummary> {
    catalog()
        .into_iter()
        .map(|spec| {
            let cache_dir = store.model_dir(&spec);
            let installed = store.installed_model_dir(&spec).is_some();
            let installed_mb = spec.installed_size() / 1_000_000;
            ModelSummary {
                alias: spec.alias().unwrap_or(&spec.id).to_owned(),
                id: spec.id,
                name: spec.name,
                installed,
                license: spec.license,
                download_mb: spec.archive_size / 1_000_000,
                installed_mb,
                cache_dir,
            }
        })
        .collect()
}

/// Cache root displayed in the settings app.
pub fn cache_path(store: &ModelStore) -> PathBuf {
    store.root().to_path_buf()
}

/// Convenience wrapper around [`catalog`] for callers that only need ids.
pub fn catalog_ids() -> Vec<String> {
    catalog().into_iter().map(|spec| spec.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use odeyoh_models::{ModelStore, catalog};
    use tempfile::TempDir;

    #[test]
    fn summaries_report_missing_and_installed_models() {
        let dir = TempDir::new().unwrap();
        let store = ModelStore::new(dir.path());
        let specs = catalog();

        let before = summaries(&store);
        assert_eq!(before.len(), 2);
        assert_eq!(before[0].id, specs[0].id);
        assert_eq!(before[0].alias, "parakeet");
        assert!(!before[0].installed);
        assert_eq!(before[0].status_label(), "Not installed");
        assert!(
            before[0].title().contains("Parakeet"),
            "{}",
            before[0].title()
        );
        assert!(before[0].detail().contains("Not installed"));
        assert!(before[0].detail().contains("CC-BY-4.0"));
        assert_eq!(before[1].alias, "whisper");
        assert!(!before[1].installed);

        let parakeet_dir = store.model_dir(&specs[0]);
        for file in &specs[0].files {
            let path = parakeet_dir.join(&file.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"dummy").unwrap();
        }

        let after = summaries(&store);
        assert!(after[0].installed);
        assert_eq!(after[0].status_label(), "Installed");
        assert!(after[0].detail().contains("Installed"));
        assert!(!after[1].installed);
        assert_eq!(after[0].cache_dir, parakeet_dir);
        assert_eq!(cache_path(&store), dir.path());
    }

    #[test]
    fn catalog_ids_follow_the_model_catalog() {
        let ids = catalog_ids();
        assert_eq!(
            ids,
            vec!["parakeet-tdt-0.6b-v3-int8", "whisper-large-v3-turbo-q5_0"]
        );
    }
}
