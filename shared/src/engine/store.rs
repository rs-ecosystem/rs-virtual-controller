//! Settings on disk.

use std::io;
use std::path::{Path, PathBuf};

use crate::domain::settings::AppSettings;

pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("settings.json"),
        }
    }

    #[must_use]
    pub fn load(&self) -> AppSettings {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return AppSettings::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|_| {
            // Keep the unreadable file so recorded layouts can still be recovered by hand.
            let _ = std::fs::copy(&self.path, self.path.with_extension("json.broken"));
            AppSettings::default()
        })
    }

    /// # Errors
    /// If the file cannot be written.
    pub fn save(&self, settings: &AppSettings) -> io::Result<()> {
        write_atomic(&self.path, &serde_json::to_string_pretty(settings)?)
    }
}

/// Writes through a temporary file so a power cut cannot leave a half-written one.
pub(crate) fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_file_is_kept_and_defaults_are_used() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path());
        assert_eq!(store.load(), AppSettings::default());
        std::fs::write(dir.path().join("settings.json"), "{ nope").unwrap();
        assert_eq!(store.load(), AppSettings::default());
        assert!(dir.path().join("settings.json.broken").exists());
        let changed = AppSettings {
            active: false,
            ..Default::default()
        };
        store.save(&changed).unwrap();
        assert_eq!(store.load(), changed);
    }
}
