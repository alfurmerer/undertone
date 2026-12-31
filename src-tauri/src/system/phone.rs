//! What a phone needs and a computer does not: permission to see the music,
//! the shared music folder, and an audio session that outlives the screen.

use crate::error::{Error, Result};
use crate::system::{is_own_page, open_outside};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub fn create_main(handle: &AppHandle) -> Result<()> {
    let outside = handle.clone();
    WebviewWindowBuilder::new(handle, "main", WebviewUrl::App("index.html".into()))
        .on_navigation(move |url| {
            let own = is_own_page(url);
            // A phone has no second window, so links in YouTube's player end up here.
            if !own && url.host_str().is_some_and(|h| h == "youtube.com" || h.ends_with(".youtube.com")) {
                open_outside(&outside, url);
            }
            own
        })
        .build()?;
    Ok(())
}

#[cfg(target_os = "android")]
mod platform {
    use super::*;
    use serde::Deserialize;
    use serde_json::json;
    use tauri::Wry;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};

    /// The Kotlin half, in `gen/android/…/PhonePlugin.kt`.
    pub struct Phone(pub PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::new("phone")
            .setup(|app, api| {
                app.manage(Phone(api.register_android_plugin("app.undertone.player", "PhonePlugin")?));
                Ok(())
            })
            .build()
    }

    fn storage() -> PathBuf {
        std::fs::canonicalize("/sdcard").unwrap_or_else(|_| "/storage/emulated/0".into())
    }

    /// Asks for permission if needed, then names the folders music is kept in.
    pub async fn music_folders(handle: &AppHandle) -> Result<Vec<PathBuf>> {
        #[derive(Deserialize)]
        struct Answer {
            granted: bool,
        }
        let phone = &handle.state::<Phone>().0;
        let answer: Answer =
            phone.run_mobile_plugin_async("music", json!({})).await.map_err(|e| Error::Internal(e.to_string()))?;
        if !answer.granted {
            return Err(Error::NotAllowed(
                "Undertone may not see your music yet. Allow it in Android's settings, under Apps, Undertone, Permissions.".into(),
            ));
        }
        let root = storage();
        Ok(["Music", "Download"].iter().map(|d| root.join(d)).filter(|d| d.is_dir()).collect())
    }

    /// Downloads belong with the other music, where every player finds them.
    pub fn download_folder(handle: &AppHandle) -> Result<PathBuf> {
        let shared = storage().join("Music").join("Undertone");
        if shared.is_dir() {
            return Ok(shared);
        }
        // Tried once and taken back: the folder should only appear with the
        // first download.
        if std::fs::create_dir_all(&shared).is_ok() {
            let _ = std::fs::remove_dir(&shared);
            return Ok(shared);
        }
        Ok(handle.path().app_data_dir()?.join("Music"))
    }

    pub fn set_theme(handle: &AppHandle, light: bool) {
        let phone = &handle.state::<Phone>().0;
        if let Err(e) = phone.run_mobile_plugin::<()>("theme", json!({ "light": light })) {
            tracing::debug!("phone theme: {e}");
        }
    }

    pub fn prepare_audio() {}
}

#[cfg(target_os = "ios")]
mod platform {
    use super::*;
    use objc2_avf_audio::{AVAudioSession, AVAudioSessionCategoryPlayback};

    /// The app's own folder, which the Files app shows.
    pub async fn music_folders(handle: &AppHandle) -> Result<Vec<PathBuf>> {
        Ok(vec![handle.path().document_dir()?])
    }

    pub fn download_folder(handle: &AppHandle) -> Result<PathBuf> {
        Ok(handle.path().document_dir()?)
    }

    /// The status bar follows the page by itself.
    pub fn set_theme(_: &AppHandle, _: bool) {}

    /// Says that this is a music player: it keeps playing with the screen off
    /// and does not obey the silent switch.
    pub fn prepare_audio() {
        // SAFETY: the shared session always exists and these calls only
        // change its settings.
        let result = unsafe {
            let session = AVAudioSession::sharedInstance();
            match AVAudioSessionCategoryPlayback {
                Some(category) => session.setCategory_error(category).and_then(|_| session.setActive_error(true)),
                None => Ok(()),
            }
        };
        if let Err(e) = result {
            tracing::warn!("audio session: {e}");
        }
    }
}

pub use platform::*;
