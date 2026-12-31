//! Provider credentials never go into the settings file or the database. On a
//! computer they live in the system's own store, such as the Windows Credential
//! Manager. A phone keeps every app's files apart from the others and encrypts
//! them, so there a file in the app's own folder is enough.

pub use platform::*;

#[cfg(desktop)]
mod platform {
    use crate::error::{Error, Result};

    const SERVICE: &str = "Undertone";

    fn entry(provider: &str, field: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, &format!("{provider}.{field}"))
            .map_err(|e| Error::Internal(format!("credential store: {e}")))
    }

    pub fn get(provider: &str, field: &str) -> Option<String> {
        entry(provider, field).ok()?.get_password().ok().filter(|s| !s.is_empty())
    }

    /// An empty value removes the credential.
    pub fn set(provider: &str, field: &str, value: &str) -> Result<()> {
        let entry = entry(provider, field)?;
        let outcome = if value.trim().is_empty() {
            match entry.delete_credential() {
                Err(keyring::Error::NoEntry) => Ok(()),
                other => other,
            }
        } else {
            entry.set_password(value.trim())
        };
        outcome.map_err(|e| Error::Internal(format!("credential store: {e}")))
    }
}

#[cfg(any(mobile, test))]
mod file {
    use crate::error::{Error, Result};
    use crate::system::filesystem::write_atomic;
    use std::collections::BTreeMap;
    use std::path::Path;

    type Keys = BTreeMap<String, String>;

    fn load(path: &Path) -> Keys {
        std::fs::read(path).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
    }

    pub fn get(path: &Path, provider: &str, field: &str) -> Option<String> {
        load(path).remove(&format!("{provider}.{field}"))
    }

    pub fn set(path: &Path, provider: &str, field: &str, value: &str) -> Result<()> {
        let mut keys = load(path);
        let name = format!("{provider}.{field}");
        match value.trim() {
            "" => keys.remove(&name),
            value => keys.insert(name, value.to_owned()),
        };
        let raw = serde_json::to_vec(&keys).map_err(|e| Error::Internal(format!("credential store: {e}")))?;
        write_atomic(path, &raw)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn keys_are_kept_changed_and_removed() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("keys.json");
            assert_eq!(get(&path, "jamendo", "client_id"), None);
            set(&path, "jamendo", "client_id", " abc ").unwrap();
            set(&path, "soundcloud", "client_id", "def").unwrap();
            assert_eq!(get(&path, "jamendo", "client_id").as_deref(), Some("abc"));
            set(&path, "jamendo", "client_id", "").unwrap();
            assert_eq!(get(&path, "jamendo", "client_id"), None);
            assert_eq!(get(&path, "soundcloud", "client_id").as_deref(), Some("def"));
        }
    }
}

#[cfg(mobile)]
mod platform {
    use crate::error::{Error, Result};
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    static STORE: OnceLock<Mutex<PathBuf>> = OnceLock::new();

    /// Says where the app's own folder is.
    pub fn keep_in(folder: &std::path::Path) {
        let _ = STORE.set(Mutex::new(folder.join("keys.json")));
    }

    pub fn get(provider: &str, field: &str) -> Option<String> {
        let path = STORE.get()?.lock().ok()?;
        super::file::get(&path, provider, field)
    }

    pub fn set(provider: &str, field: &str, value: &str) -> Result<()> {
        let missing = || Error::Internal("credential store: not ready".into());
        let path = STORE.get().ok_or_else(missing)?.lock().map_err(|_| missing())?;
        super::file::set(&path, provider, field, value)
    }
}
