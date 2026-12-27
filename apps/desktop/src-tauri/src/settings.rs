//! User settings, kept in one JSON file in the app's config folder.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::model::{AppError, Settings, Theme, default_chandra_endpoint};

#[derive(Debug)]
pub struct SettingsStore {
    file: PathBuf,
    value: Mutex<Settings>,
}

impl SettingsStore {
    /// Reads the saved settings; defaults when there are none or they are unreadable.
    pub fn load(config_dir: &Path, home: &Path) -> Self {
        let file = config_dir.join("settings.json");
        let value = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| Settings {
                theme: Theme::System,
                save_folder: home
                    .join("Documents")
                    .join("Pagemelt")
                    .display()
                    .to_string(),
                language: Default::default(),
                engine: Default::default(),
                chandra_endpoint: default_chandra_endpoint(),
            });
        Self {
            file,
            value: Mutex::new(value),
        }
    }

    pub fn get(&self) -> Settings {
        self.value
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// # Errors
    /// [`AppError::Io`] when the file cannot be written; the old settings stay.
    pub fn save(&self, settings: Settings) -> Result<(), AppError> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(&settings).map_err(|e| AppError::Io(e.to_string()))?;
        std::fs::write(&self.file, json)?;
        *self.value.lock().unwrap_or_else(PoisonError::into_inner) = settings;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_are_loaded_again() {
        let dir = std::env::temp_dir().join(format!("pagemelt-settings-{}", std::process::id()));
        let store = SettingsStore::load(&dir, Path::new("/home"));
        let mut settings = store.get();
        settings.theme = Theme::Dark;
        store.save(settings.clone()).unwrap();
        assert_eq!(
            SettingsStore::load(&dir, Path::new("/home")).get(),
            settings
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
