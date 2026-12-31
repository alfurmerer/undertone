//! The local library: SQLite storage, scanning, tags and artwork.

pub mod albums;
pub mod artists;
pub mod artwork;
pub mod database;
pub mod favorites;
pub mod history;
pub mod playlist_files;
pub mod playlists;
pub mod related;
pub mod relocate;
pub mod scanner;
pub mod smart;
pub mod state;
pub mod tags;
pub mod tracks;
#[cfg(desktop)]
pub mod watcher;

pub use database::Database;
