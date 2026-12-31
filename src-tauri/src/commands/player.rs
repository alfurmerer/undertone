use super::{AppState, Tracks};
use crate::audio::output::{DeviceInfo, devices};
use crate::audio::queue::Repeat;
use crate::error::Result;
use crate::model::Track;
use crate::player::{Report, Snapshot};
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{WebviewWindow, command};

#[command(async)]
pub fn player_snapshot(app: AppState) -> Snapshot {
    app.player.snapshot()
}

/// Replaces the queue. `start` counts in the list as the UI shows it.
#[command(async)]
pub fn play(app: AppState, tracks: Tracks, start: usize, shuffle: Option<bool>) -> Result<()> {
    let (tracks, start) = match tracks {
        // Results that only open in a browser cannot be queued.
        Tracks::List { tracks } => {
            let before = tracks.iter().take(start).filter(|t| t.availability.is_playable()).count();
            let tracks = tracks.into_iter().filter(|t| t.availability.is_playable()).collect();
            (Tracks::List { tracks }, before)
        }
        other => (other, start),
    };
    let ids = tracks.ids(&app.db)?;
    app.player.play_tracks(&ids, start, shuffle);
    Ok(())
}

/// Plays one song, followed by similar ones.
#[command(async)]
pub fn play_similar(app: AppState, track: Track) -> Result<()> {
    let title = track.title.clone();
    if let Some(&id) = (Tracks::List { tracks: vec![track] }).ids(&app.db)?.first() {
        app.player.play_similar(id, title);
    }
    Ok(())
}

#[command(async)]
pub fn enqueue(app: AppState, tracks: Tracks, next: bool) -> Result<usize> {
    let ids = tracks.ids(&app.db)?;
    app.player.enqueue(&ids, next);
    Ok(ids.len())
}

#[derive(Serialize)]
pub struct QueueRow {
    uid: u64,
    track: Track,
}

#[command(async)]
pub fn queue_page(app: AppState, offset: usize, limit: usize) -> Result<Vec<QueueRow>> {
    let rows = app.player.queue_page(offset, limit.min(500))?;
    Ok(rows.into_iter().map(|(uid, track)| QueueRow { uid, track }).collect())
}

#[command(async)]
pub fn queue_play(app: AppState, uid: u64) {
    app.player.play_entry(uid);
}

#[command(async)]
pub fn queue_remove(app: AppState, uid: u64) {
    app.player.remove_entry(uid);
}

#[command(async)]
pub fn queue_move(app: AppState, from: usize, to: usize) {
    app.player.move_entry(from, to);
}

#[command(async)]
pub fn queue_clear(app: AppState) {
    app.player.clear_upcoming();
}

/// The page showing a source's own player says what it does.
#[command(async)]
pub fn embed_report(app: AppState, window: WebviewWindow, id: u64, report: Report) {
    if window.label() == "main" {
        app.player.on_report(id, report);
    }
}

/// Whether the main window can be seen, and with it a source's own player.
#[command(async)]
pub fn embed_stage(app: AppState, window: WebviewWindow, on: bool) {
    if window.label() == "main" {
        app.player.set_stage(on);
    }
}

#[command(async)]
pub fn toggle(app: AppState) {
    app.player.toggle();
}

#[command(async)]
pub fn next(app: AppState) {
    app.player.next();
}

#[command(async)]
pub fn previous(app: AppState) {
    app.player.previous();
}

#[command(async)]
pub fn seek(app: AppState, secs: f64) {
    app.player.seek(secs);
}

#[command(async)]
pub fn seek_by(app: AppState, secs: f64) {
    app.player.seek_by(secs);
}

#[command(async)]
pub fn set_volume(app: AppState, volume: f32) {
    app.player.set_volume(volume);
}

#[command(async)]
pub fn change_volume(app: AppState, delta: f32) {
    app.player.change_volume(delta);
}

#[command(async)]
pub fn set_muted(app: AppState, muted: bool) {
    app.player.set_muted(muted);
}

#[command(async)]
pub fn set_speed(app: AppState, speed: f32) {
    app.player.set_speed(speed);
}

#[command(async)]
pub fn set_shuffle(app: AppState, on: bool) {
    app.player.set_shuffle(on);
}

#[command(async)]
pub fn set_repeat(app: AppState, repeat: Repeat) {
    app.player.set_repeat(repeat);
}

#[command(async)]
pub fn output_devices() -> Vec<DeviceInfo> {
    devices()
}

/// Streams spectrum and waveform frames to a window until it asks to stop or
/// closes.
#[command(async)]
pub fn visualizer_start(app: AppState, window: WebviewWindow, frames: Channel<InvokeResponseBody>) -> u32 {
    let id = app
        .analyzer
        .subscribe(Box::new(move |frame| frames.send(InvokeResponseBody::Raw(frame.to_vec())).is_ok()));
    app.add_viewer(id, window.label());
    id
}

#[command(async)]
pub fn visualizer_stop(app: AppState, id: u32) {
    app.remove_viewer(id);
}
