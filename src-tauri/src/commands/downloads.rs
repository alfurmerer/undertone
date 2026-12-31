use super::AppState;
use crate::downloads::queue::{self, Download};
use crate::error::Result;
use crate::model::{Page, Track};
use std::path::PathBuf;
use tauri::command;

/// Queues tracks, in the preferred format unless one was picked. Returns how
/// many were added.
#[command(async)]
pub fn download_add(app: AppState, tracks: Vec<Track>, option_id: Option<String>) -> Result<usize> {
    app.downloads.add(&tracks, option_id.as_deref())
}

#[command(async)]
pub fn download_list(app: AppState, finished: bool, offset: i64, limit: i64) -> Result<Page<Download>> {
    queue::list(&app.db, finished, offset, limit)
}

#[command(async)]
pub fn download_pause(app: AppState, id: i64) -> Result<()> {
    app.downloads.pause(id)
}

#[command(async)]
pub fn download_resume(app: AppState, id: i64) -> Result<()> {
    app.downloads.resume(id)
}

#[command(async)]
pub fn download_remove(app: AppState, id: i64) -> Result<()> {
    app.downloads.remove(id)
}

#[command(async)]
pub fn download_pause_all(app: AppState) -> Result<()> {
    app.downloads.pause_all()
}

#[command(async)]
pub fn download_resume_all(app: AppState) -> Result<()> {
    app.downloads.resume_all()
}

#[command(async)]
pub fn download_clear_history(app: AppState) -> Result<()> {
    app.downloads.clear_history()
}

#[command(async)]
pub fn download_directory(app: AppState) -> PathBuf {
    app.downloads.directory()
}
