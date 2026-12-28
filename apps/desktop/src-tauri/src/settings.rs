//! User settings, kept in one JSON file in the app's config folder.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use pagemelt_core::options::EngineChoice;
use serde::Deserialize;

use crate::model::{AppError, Settings, Theme};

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
            .and_then(|b| parse(&b))
            .unwrap_or_else(|| Settings {
                theme: Theme::System,
                save_folder: home
                    .join("Documents")
                    .join("Pagemelt")
                    .display()
                    .to_string(),
                language: Default::default(),
                engine: Default::default(),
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

/// An engine this version does not have (Chandra was removed) becomes the default,
/// without losing the other settings.
fn parse(json: &[u8]) -> Option<Settings> {
    let mut saved: serde_json::Value = serde_json::from_slice(json).ok()?;
    let fields = saved.as_object_mut()?;
    if let Some(engine) = fields.get("engine")
        && EngineChoice::deserialize(engine).is_err()
    {
        fields.remove("engine");
    }
    serde_json::from_value(saved).ok()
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

    #[test]
    fn settings_that_still_say_chandra_load_as_auto() {
        let dir = std::env::temp_dir().join(format!("pagemelt-chandra-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let saved = r#"{"theme":"Dark","save_folder":"/out","language":"English",
            "engine":"Chandra","chandra_endpoint":"http://127.0.0.1:8000/v1"}"#;
        std::fs::write(dir.join("settings.json"), saved).unwrap();
        let loaded = SettingsStore::load(&dir, Path::new("/home")).get();
        assert_eq!(loaded.engine, EngineChoice::Auto);
        assert_eq!(
            (loaded.theme, loaded.save_folder.as_str()),
            (Theme::Dark, "/out")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
