//! Loads, patches and saves the settings file.

use super::config::Settings;
use crate::error::{Error, Result};
use crate::system::filesystem::write_atomic;
use parking_lot::{Mutex, RwLock};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

pub struct SettingsStore {
    path: PathBuf,
    current: RwLock<Arc<Settings>>,
    /// Held while patching: both windows may save at the same moment, and
    /// neither change may be lost.
    patching: Mutex<()>,
}

impl SettingsStore {
    /// A file that cannot be parsed is kept as `settings.toml.bak`, so a typo
    /// never costs the user their configuration.
    pub fn load(path: PathBuf) -> Self {
        let settings = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<Settings>(&text).unwrap_or_else(|e| {
                tracing::warn!("settings file is not valid, starting from defaults: {e}");
                let _ = std::fs::copy(&path, path.with_extension("toml.bak"));
                Settings::default()
            }),
            Err(_) => Settings::default(),
        };
        Self { path, current: RwLock::new(Arc::new(settings.normalised())), patching: Mutex::new(()) }
    }

    pub fn get(&self) -> Arc<Settings> {
        self.current.read().clone()
    }

    pub fn save(&self, settings: Settings) -> Result<Arc<Settings>> {
        let settings = Arc::new(settings.normalised());
        let text = toml::to_string_pretty(&*settings)
            .map_err(|e| Error::Internal(format!("could not save settings: {e}")))?;
        write_atomic(&self.path, text.as_bytes())?;
        *self.current.write() = settings.clone();
        Ok(settings)
    }

    /// Applies a partial JSON object, e.g. `{ "audio": { "crossfadeSecs": 4 } }`.
    pub fn patch(&self, patch: Value) -> Result<Arc<Settings>> {
        let _one_at_a_time = self.patching.lock();
        let mut merged = serde_json::to_value(&*self.get())?;
        merge(&mut merged, patch);
        let settings: Settings = serde_json::from_value(merged)
            .map_err(|e| Error::Invalid(format!("that setting is not valid: {e}")))?;
        self.save(settings)
    }
}

/// Objects merge key by key, everything else replaces. `null` removes a key,
/// which also keeps nulls out of the TOML file (it has no such value).
fn merge(target: &mut Value, patch: Value) {
    match patch {
        Value::Object(patch) => {
            if !target.is_object() {
                *target = Value::Object(Default::default());
            }
            let Value::Object(target) = target else { unreachable!("just made an object") };
            for (key, value) in patch {
                if value.is_null() {
                    target.remove(&key);
                } else {
                    merge(target.entry(key).or_insert(Value::Null), value);
                }
            }
        }
        patch => *target = patch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn patch_persists_and_leaves_the_rest_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let store = SettingsStore::load(path.clone());
        store.patch(json!({ "audio": { "crossfadeSecs": 3 }, "appearance": { "x": { "y": 1 } } })).unwrap();
        store.patch(json!({ "appearance": { "x": { "z": 2, "gone": null }, "new": { "n": null } } })).unwrap();

        let again = SettingsStore::load(path).get();
        assert_eq!(again.audio.crossfade_secs, 3.0);
        assert_eq!(again.appearance["x"], json!({ "y": 1, "z": 2 }));
        assert_eq!(again.audio.replay_gain, Settings::default().audio.replay_gain);
    }

    #[test]
    fn patches_at_the_same_moment_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(dir.path().join("settings.toml"));
        std::thread::scope(|s| {
            for i in 0..8 {
                let store = &store;
                s.spawn(move || store.patch(json!({ "appearance": { format!("k{i}"): i } })).unwrap());
            }
        });
        assert!((0..8).all(|i| store.get().appearance.get(format!("k{i}").as_str()).is_some()));
    }

    #[test]
    fn wrong_types_are_rejected_without_saving() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(dir.path().join("settings.toml"));
        assert!(store.patch(json!({ "audio": { "crossfadeSecs": "long" } })).is_err());
        assert_eq!(store.get().audio.crossfade_secs, 0.0);
    }

    #[test]
    fn broken_file_is_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "this is = = not toml").unwrap();
        SettingsStore::load(path);
        assert!(dir.path().join("settings.toml.bak").exists());
    }
}
