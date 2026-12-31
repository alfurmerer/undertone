use super::AppState;
use crate::error::{Error, Result};
use crate::library::state::{self, Preset, PresetKind};
use crate::library::{history, tracks};
use crate::player::Snapshot;
use crate::settings::Settings;
use crate::system::filesystem::dir_size;
#[cfg(desktop)]
use crate::system::{islands, window};
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use tauri::{Manager, WebviewWindow, command};

/// Everything a window needs to draw its first frame, in one round trip.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Startup {
    settings: Settings,
    player: Snapshot,
    presets: Vec<Preset>,
    version: &'static str,
    /// Offered as the first library folder.
    music_dir: Option<PathBuf>,
    /// "windows", "android", "ios" and so on.
    platform: &'static str,
    /// What the addresses of covers have to carry.
    art_key: String,
}

#[command(async)]
pub fn startup(app: AppState) -> Result<Startup> {
    Ok(Startup {
        settings: (*app.settings.get()).clone(),
        player: app.player.snapshot(),
        presets: state::presets(&app.db)?,
        version: env!("CARGO_PKG_VERSION"),
        music_dir: app.handle.path().audio_dir().ok().filter(|_| cfg!(desktop)),
        platform: std::env::consts::OS,
        art_key: app.art_key.clone(),
    })
}

/// The page has drawn itself, so the window can appear.
#[command(async)]
pub fn window_ready(window: WebviewWindow) -> Result<()> {
    #[cfg(desktop)]
    {
        window.show()?;
        window.set_focus()?;
    }
    #[cfg(mobile)]
    let _ = window;
    Ok(())
}

#[command(async)]
pub fn patch_settings(app: AppState, patch: Value) -> Result<Settings> {
    Ok((*app.patch_settings(patch)?).clone())
}

#[command(async)]
pub fn save_preset(app: AppState, kind: PresetKind, name: String, data: Value) -> Result<Vec<Preset>> {
    state::save_preset(&app.db, kind, &name, &data)?;
    state::presets(&app.db)
}

#[command(async)]
pub fn delete_preset(app: AppState, id: i64) -> Result<Vec<Preset>> {
    state::delete_preset(&app.db, id)?;
    state::presets(&app.db)
}

#[command(async)]
pub fn open_main_window(app: AppState) {
    #[cfg(desktop)]
    window::open_main(&app.handle);
    #[cfg(mobile)]
    let _ = app;
}

#[command(async)]
pub fn toggle_mini_player(app: AppState) {
    #[cfg(desktop)]
    window::toggle_mini(&app.handle);
    #[cfg(mobile)]
    let _ = app;
}

#[cfg(mobile)]
#[command(async)]
pub fn shape_islands() -> Result<()> {
    Err(Error::Invalid("phones have no desktop".into()))
}

#[cfg(mobile)]
#[command(async)]
pub fn hold_toggle_key() -> Result<()> {
    Err(Error::Invalid("phones have no desktop".into()))
}

/// Cuts the main window to the panels on it.
#[cfg(desktop)]
#[command(async)]
pub fn shape_islands(window: WebviewWindow, shapes: Vec<islands::Shape>) -> Result<()> {
    if window.label() != window::MAIN {
        return Err(Error::Invalid("only the main window can do this".into()));
    }
    islands::shape(&window, shapes)
}

/// Tries a key that shows and hides the panels; an empty one frees it.
#[cfg(desktop)]
#[command(async)]
pub fn hold_toggle_key(app: AppState, key: String) -> Result<()> {
    islands::hold_key(&app.handle, &key)
}

#[cfg(mobile)]
#[command(async)]
pub fn layout_mini_player() -> Result<()> {
    Err(Error::Invalid("phones have no mini player".into()))
}

#[cfg(desktop)]
#[command(async)]
pub fn layout_mini_player(window: WebviewWindow, width: f64, height: f64, glass: bool, on_top: bool) -> Result<()> {
    if window.label() != window::MINI {
        return Err(Error::Invalid("only the mini player can do this".into()));
    }
    window::layout_mini(&window, width, height, glass, on_top)
}

/// Finds the music on a phone, which asks its owner first.
#[command]
pub async fn phone_music(app: AppState<'_>) -> Result<()> {
    #[cfg(mobile)]
    {
        let folders = crate::system::phone::music_folders(&app.handle).await?;
        if app.library_dirs() == folders {
            app.start_scan();
        } else {
            app.patch_settings(serde_json::json!({ "general": { "libraryDirs": folders } }))?;
        }
        Ok(())
    }
    #[cfg(desktop)]
    {
        let _ = app;
        Err(Error::Invalid("this is not a phone".into()))
    }
}

/// Makes the phone's own bars fit a light or dark page.
#[command(async)]
pub fn phone_theme(app: AppState, light: bool) {
    #[cfg(mobile)]
    crate::system::phone::set_theme(&app.handle, light);
    #[cfg(desktop)]
    let _ = (app, light);
}

#[command(async)]
pub fn quit(app: AppState) {
    app.quit();
}

/// Space used, in bytes.
#[derive(Serialize)]
pub struct Storage {
    database: u64,
    artwork: u64,
    songs: i64,
    folder: PathBuf,
}

#[command(async)]
pub fn storage(app: AppState) -> Result<Storage> {
    let songs = app
        .db
        .read(|c| Ok(c.query_row("SELECT count(*) FROM tracks WHERE in_library = 1", [], |r| r.get(0))?))?;
    Ok(Storage {
        database: std::fs::metadata(app.paths.database()).map_or(0, |m| m.len()),
        artwork: dir_size(&app.paths.artwork),
        songs,
        folder: app.paths.data.clone(),
    })
}

/// Forgets cached web artwork and search results. Covers from the user's own
/// files stay, because only a full rescan could bring them back.
#[command(async)]
pub fn clear_cache(app: AppState) -> Result<()> {
    app.search.clear();
    app.recommender.clear()?;
    app.artwork.clear_remote()
}

#[command(async)]
pub fn clear_play_history(app: AppState) -> Result<()> {
    history::clear(&app.db)?;
    app.library_changed();
    Ok(())
}

#[command(async)]
pub fn clear_search_history(app: AppState) -> Result<()> {
    history::clear_searches(&app.db)
}

/// Drops online tracks nothing refers to any more.
#[command(async)]
pub fn tidy_database(app: AppState) -> Result<()> {
    app.db.write(tracks::prune)
}
