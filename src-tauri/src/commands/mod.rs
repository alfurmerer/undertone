//! What the UI can ask for. Commands stay thin: they translate between the
//! UI and the services in [`crate::app::App`].
//!
//! They are marked `async` because Tauri would otherwise run them on the main
//! thread, where a slow disk would freeze the window.

pub mod app;
pub mod downloads;
pub mod library;
pub mod player;
pub mod playlists;
pub mod sources;

use crate::app::App;
use crate::error::Result;
use crate::library::tracks::{self, TrackQuery};
use crate::library::{Database, history, playlists as lists};
use crate::model::Track;
use serde::Deserialize;
use std::sync::Arc;

pub type AppState<'a> = tauri::State<'a, Arc<App>>;

/// A set of tracks as the UI refers to it. Long lists are described rather
/// than sent, so "play all" works the same with ten songs or a hundred thousand.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Tracks {
    List { tracks: Vec<Track> },
    Ids { ids: Vec<i64> },
    Query { query: TrackQuery },
    Playlist { id: i64 },
    Recent,
}

impl Tracks {
    pub fn ids(&self, db: &Database) -> Result<Vec<i64>> {
        match self {
            Tracks::List { tracks } => tracks::ensure_ids(db, tracks),
            Tracks::Ids { ids } => Ok(ids.clone()),
            Tracks::Query { query } => tracks::ids(db, query),
            Tracks::Playlist { id } => lists::track_ids(db, *id),
            Tracks::Recent => Ok(history::recent(db, 0, 500)?.items.iter().filter_map(|t| t.id).collect()),
        }
    }
}
