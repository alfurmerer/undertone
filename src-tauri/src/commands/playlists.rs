use super::{AppState, Tracks};
use crate::error::Result;
use crate::library::playlist_files::{self, ImportReport};
use crate::library::playlists::{self, Entry, Playlist};
use crate::library::smart::SmartRules;
use crate::model::Page;
use std::path::PathBuf;
use tauri::command;

#[command(async)]
pub fn playlist_list(app: AppState) -> Result<Vec<Playlist>> {
    playlists::list(&app.db)
}

#[command(async)]
pub fn playlist_get(app: AppState, id: i64) -> Result<Playlist> {
    playlists::get(&app.db, id)
}

#[command(async)]
pub fn playlist_entries(app: AppState, id: i64, offset: i64, limit: i64) -> Result<Page<Entry>> {
    playlists::entries(&app.db, id, offset, limit)
}

#[command(async)]
pub fn playlist_create(
    app: AppState,
    name: String,
    description: String,
    rules: Option<SmartRules>,
    tracks: Option<Tracks>,
) -> Result<i64> {
    let ids = tracks.map(|t| t.ids(&app.db)).transpose()?.unwrap_or_default();
    let id = playlists::create(&app.db, &name, &description, rules.as_ref())?;
    if !ids.is_empty() {
        playlists::add_tracks(&app.db, id, &ids)?;
    }
    app.library_changed();
    Ok(id)
}

#[command(async)]
pub fn playlist_update(
    app: AppState,
    id: i64,
    name: String,
    description: String,
    rules: Option<SmartRules>,
) -> Result<()> {
    playlists::update(&app.db, id, &name, &description, rules.as_ref())?;
    app.library_changed();
    Ok(())
}

#[command(async)]
pub fn playlist_delete(app: AppState, id: i64) -> Result<()> {
    playlists::delete(&app.db, id)?;
    app.library_changed();
    Ok(())
}

#[command(async)]
pub fn playlist_duplicate(app: AppState, id: i64) -> Result<i64> {
    let id = playlists::duplicate(&app.db, id)?;
    app.library_changed();
    Ok(id)
}

#[command(async)]
pub fn playlist_add(app: AppState, id: i64, tracks: Tracks) -> Result<usize> {
    let ids = tracks.ids(&app.db)?;
    playlists::add_tracks(&app.db, id, &ids)?;
    app.library_changed();
    Ok(ids.len())
}

#[command(async)]
pub fn playlist_remove(app: AppState, id: i64, entry_ids: Vec<i64>) -> Result<()> {
    playlists::remove_entries(&app.db, id, &entry_ids)?;
    app.library_changed();
    Ok(())
}

#[command(async)]
pub fn playlist_move(app: AppState, id: i64, from: usize, to: usize) -> Result<()> {
    playlists::move_entry(&app.db, id, from, to)?;
    app.library_changed();
    Ok(())
}

#[command(async)]
pub fn playlist_export(app: AppState, id: i64, path: PathBuf) -> Result<usize> {
    playlist_files::export(&app.db, id, &path)
}

#[command(async)]
pub fn playlist_import(app: AppState, path: PathBuf) -> Result<ImportReport> {
    let report = playlist_files::import(&app.db, &path)?;
    app.library_changed();
    Ok(report)
}
