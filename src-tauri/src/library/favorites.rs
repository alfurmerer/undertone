//! Favourite songs, albums, artists, playlists and online collections.

use super::database::Database;
use crate::error::{Error, Result};
use crate::model::{Collection, now_ms};
use rusqlite::params;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FavoriteKind {
    Track,
    Album,
    Artist,
    Playlist,
}

impl FavoriteKind {
    fn as_str(self) -> &'static str {
        match self {
            FavoriteKind::Track => "track",
            FavoriteKind::Album => "album",
            FavoriteKind::Artist => "artist",
            FavoriteKind::Playlist => "playlist",
        }
    }
}

pub fn set(db: &Database, kind: FavoriteKind, id: i64, on: bool) -> Result<()> {
    write(db, kind.as_str(), &id.to_string(), None, on)
}

pub fn collection_key(c: &Collection) -> String {
    let kind = serde_json::to_value(c.kind).ok().and_then(|v| v.as_str().map(str::to_owned));
    format!("{}:{}:{}", c.provider, kind.unwrap_or_default(), c.provider_ref)
}

pub fn set_collection(db: &Database, collection: &Collection, on: bool) -> Result<()> {
    let payload = serde_json::to_string(collection)?;
    write(db, "collection", &collection_key(collection), Some(&payload), on)
}

fn write(db: &Database, kind: &str, key: &str, payload: Option<&str>, on: bool) -> Result<()> {
    db.write(|tx| {
        if on {
            tx.execute(
                "INSERT OR IGNORE INTO favorites (kind, item_key, payload, added_at) VALUES (?, ?, ?, ?)",
                params![kind, key, payload, now_ms()],
            )?;
        } else {
            tx.execute("DELETE FROM favorites WHERE kind = ? AND item_key = ?", params![kind, key])?;
        }
        Ok(())
    })
}

pub fn collections(db: &Database) -> Result<Vec<Collection>> {
    db.read(|c| {
        c.prepare_cached(
            "SELECT payload FROM favorites WHERE kind = 'collection' ORDER BY added_at DESC",
        )?
        .query_map([], |r| r.get::<_, String>(0))?
        .map(|row| serde_json::from_str(&row?).map_err(Error::from))
        .collect()
    })
}
