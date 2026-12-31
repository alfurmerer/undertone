//! Playback history, listening statistics and search history.

use super::database::Database;
use super::tracks;
use crate::error::Result;
use crate::model::{Page, Track, now_ms};
use rusqlite::params;
use serde::Serialize;

pub fn record_play(db: &Database, track_id: i64, ms_played: i64) -> Result<()> {
    db.write(|tx| {
        let now = now_ms();
        tx.execute(
            "INSERT INTO play_history (track_id, played_at, ms_played)
             SELECT id, ?2, ?3 FROM tracks WHERE id = ?1",
            params![track_id, now, ms_played],
        )?;
        tx.execute(
            "UPDATE tracks SET play_count = play_count + 1, last_played_at = ?2 WHERE id = ?1",
            params![track_id, now],
        )?;
        Ok(())
    })
}

/// Tracks by most recent play, each listed once.
pub fn recent(db: &Database, offset: i64, limit: i64) -> Result<Page<Track>> {
    db.read(|c| {
        let total = c.query_row(
            "SELECT count(*) FROM tracks WHERE last_played_at IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        let items = c
            .prepare_cached(&format!(
                "SELECT {} FROM tracks t WHERE t.last_played_at IS NOT NULL
                 ORDER BY t.last_played_at DESC LIMIT ? OFFSET ?",
                tracks::COLUMNS
            ))?
            .query_map(params![limit.clamp(1, 500), offset.max(0)], tracks::from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { items, total })
    })
}

pub fn clear(db: &Database) -> Result<()> {
    db.write(|tx| {
        tx.execute_batch(
            "DELETE FROM play_history;
             UPDATE tracks SET play_count = 0, last_played_at = NULL WHERE play_count > 0 OR last_played_at IS NOT NULL;",
        )?;
        Ok(())
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub plays: i64,
    pub ms_played: i64,
    pub top_artists: Vec<(String, i64)>,
    pub top_tracks: Vec<Track>,
    /// Milliseconds listened per day, oldest first, one entry per day.
    pub daily: Vec<i64>,
}

pub fn stats(db: &Database, days: i64) -> Result<Stats> {
    const DAY: i64 = 86_400_000;
    let days = days.clamp(1, 366);
    let since = now_ms() - days * DAY;
    db.read(|c| {
        let (plays, ms_played) = c.query_row(
            "SELECT count(*), coalesce(sum(ms_played), 0) FROM play_history WHERE played_at >= ?",
            [since],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let top_artists = c
            .prepare_cached(
                "SELECT t.artist, count(*) AS n FROM play_history h JOIN tracks t ON t.id = h.track_id
                 WHERE h.played_at >= ? AND t.artist <> ''
                 GROUP BY t.artist COLLATE NOCASE ORDER BY n DESC, max(h.played_at) DESC LIMIT 5",
            )?
            .query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let top_tracks = c
            .prepare_cached(&format!(
                "SELECT {} FROM tracks t JOIN (
                    SELECT track_id, count(*) AS n, max(played_at) AS last FROM play_history
                    WHERE played_at >= ? GROUP BY track_id
                 ) h ON h.track_id = t.id ORDER BY h.n DESC, h.last DESC LIMIT 5",
                tracks::COLUMNS
            ))?
            .query_map([since], tracks::from_row)?
            .collect::<rusqlite::Result<_>>()?;
        let mut daily = vec![0; days as usize];
        let mut stmt = c.prepare_cached(
            "SELECT (played_at - ?1) / ?2 AS day, sum(ms_played) FROM play_history
             WHERE played_at >= ?1 GROUP BY day",
        )?;
        for row in stmt.query_map(params![since, DAY], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (day, ms) = row?;
            if let Some(slot) = daily.get_mut(day.min(days - 1) as usize) {
                *slot += ms;
            }
        }
        Ok(Stats { plays, ms_played, top_artists, top_tracks, daily })
    })
}

pub fn record_search(db: &Database, query: &str) -> Result<()> {
    db.write(|tx| {
        tx.execute(
            "INSERT INTO search_history (query, used_at) VALUES (?, ?)
             ON CONFLICT (query) DO UPDATE SET used_at = excluded.used_at",
            params![query.trim(), now_ms()],
        )?;
        tx.execute(
            "DELETE FROM search_history WHERE query NOT IN
                (SELECT query FROM search_history ORDER BY used_at DESC LIMIT 50)",
            [],
        )?;
        Ok(())
    })
}

pub fn searches(db: &Database, limit: i64) -> Result<Vec<String>> {
    db.read(|c| {
        Ok(c.prepare_cached("SELECT query FROM search_history ORDER BY used_at DESC LIMIT ?")?
            .query_map([limit.clamp(0, 100)], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    })
}

pub fn clear_searches(db: &Database) -> Result<()> {
    db.write(|tx| Ok(tx.execute("DELETE FROM search_history", []).map(drop)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;
    use crate::library::tracks::test_support::{add, file};

    #[test]
    fn plays_feed_recent_and_stats() {
        let (_d, db) = database();
        let ids = add(&db, &[file("a", "One", "X", "Y", 1), file("b", "Two", "Z", "W", 1)]);
        record_play(&db, ids[0], 1000).unwrap();
        record_play(&db, ids[0], 2000).unwrap();
        record_play(&db, ids[1], 500).unwrap();
        let s = stats(&db, 7).unwrap();
        assert_eq!((s.plays, s.ms_played), (3, 3500));
        assert_eq!(s.top_artists[0], ("X".to_string(), 2));
        assert_eq!(s.daily.iter().sum::<i64>(), 3500);
        assert_eq!(recent(&db, 0, 10).unwrap().total, 2);
        clear(&db).unwrap();
        assert_eq!(recent(&db, 0, 10).unwrap().total, 0);
    }

    #[test]
    fn playing_a_deleted_track_is_ignored() {
        let (_d, db) = database();
        record_play(&db, 12345, 1000).unwrap();
        assert_eq!(stats(&db, 7).unwrap().plays, 0);
    }
}
