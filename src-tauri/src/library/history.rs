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
    /// Listening time in the same number of days before these.
    pub ms_before: i64,
    /// How many different songs and artists were played.
    pub songs: i64,
    pub artists: i64,
    pub top_artists: Vec<(String, i64)>,
    pub top_albums: Vec<TopAlbum>,
    pub top_genres: Vec<(String, i64)>,
    pub top_tracks: Vec<Track>,
    /// How often each of `top_tracks` was played in this time.
    pub top_plays: Vec<i64>,
    /// Milliseconds listened per day, oldest first, one entry per day.
    pub daily: Vec<i64>,
    /// Milliseconds listened in each hour of the day.
    pub hours: Vec<i64>,
    /// Days in a row with music, up to today or yesterday.
    pub streak: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopAlbum {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub plays: i64,
}

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
/// The longest time a chart can show, in days.
const LONGEST: i64 = 3660;

/// What was played in the last `days` days of the listener's own calendar,
/// today included; 0 means ever. `offset` is their distance from UTC in minutes.
pub fn stats(db: &Database, days: i64, offset: i64) -> Result<Stats> {
    stats_at(db, days, offset, now_ms())
}

fn stats_at(db: &Database, days: i64, offset: i64, now: i64) -> Result<Stats> {
    let shift = offset.clamp(-1440, 1440) * 60_000;
    let today = (now + shift).div_euclid(DAY);
    db.read(|c| {
        let days = if days > 0 {
            days.min(LONGEST)
        } else {
            let first: Option<i64> = c.query_row("SELECT min(played_at) FROM play_history", [], |r| r.get(0))?;
            first.map_or(1, |at| today - (at + shift).div_euclid(DAY) + 1).clamp(1, LONGEST)
        };
        let since = (today - days + 1) * DAY - shift;
        let (plays, ms_played, songs, artists) = c.query_row(
            "SELECT count(*), coalesce(sum(h.ms_played), 0), count(DISTINCT h.track_id),
                    count(DISTINCT nullif(lower(t.artist), ''))
             FROM play_history h JOIN tracks t ON t.id = h.track_id WHERE h.played_at >= ?",
            [since],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let ms_before = c.query_row(
            "SELECT coalesce(sum(ms_played), 0) FROM play_history WHERE played_at >= ? AND played_at < ?",
            [since - days * DAY, since],
            |r| r.get(0),
        )?;
        let named = |column: &str| -> rusqlite::Result<Vec<(String, i64)>> {
            c.prepare_cached(&format!(
                "SELECT t.{column}, count(*) AS n FROM play_history h JOIN tracks t ON t.id = h.track_id
                 WHERE h.played_at >= ? AND t.{column} <> ''
                 GROUP BY t.{column} COLLATE NOCASE ORDER BY n DESC, max(h.played_at) DESC LIMIT 8"
            ))?
            .query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
        };
        let top_albums = c
            .prepare_cached(
                "SELECT t.album_id, t.album, coalesce(nullif(max(t.album_artist), ''), max(t.artist)), max(t.art), count(*) AS n
                 FROM play_history h JOIN tracks t ON t.id = h.track_id
                 WHERE h.played_at >= ? AND t.album_id IS NOT NULL AND t.album <> ''
                 GROUP BY t.album_id ORDER BY n DESC, max(h.played_at) DESC LIMIT 6",
            )?
            .query_map([since], |r| {
                Ok(TopAlbum { id: r.get(0)?, title: r.get(1)?, artist: r.get(2)?, art: r.get(3)?, plays: r.get(4)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let top: Vec<(i64, i64)> = c
            .prepare_cached(
                "SELECT track_id, count(*) AS n FROM play_history WHERE played_at >= ?
                 GROUP BY track_id ORDER BY n DESC, max(played_at) DESC LIMIT 10",
            )?
            .query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut one = c.prepare_cached(&format!("SELECT {} FROM tracks t WHERE t.id = ?", tracks::COLUMNS))?;
        let top_tracks = top.iter().map(|(id, _)| one.query_row([id], tracks::from_row)).collect::<rusqlite::Result<_>>()?;

        let (mut daily, mut hours) = (vec![0; days as usize], vec![0; 24]);
        let mut parts = c.prepare_cached(
            "SELECT (played_at - ?1) / ?2 AS hour, sum(ms_played) FROM play_history
             WHERE played_at >= ?1 GROUP BY hour",
        )?;
        for row in parts.query_map([since, HOUR], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (hour, ms) = row?;
            hours[(hour % 24) as usize] += ms;
            if let Some(slot) = daily.get_mut((hour / 24).min(days - 1) as usize) {
                *slot += ms;
            }
        }

        // Today may still come, so a streak that reached yesterday counts.
        let (mut streak, mut next) = (0, None);
        let mut listened = c.prepare_cached("SELECT DISTINCT (played_at + ?) / ? AS day FROM play_history ORDER BY day DESC")?;
        for day in listened.query_map([shift, DAY], |r| r.get::<_, i64>(0))? {
            let day = day?;
            if next.map_or(day < today - 1, |n| day != n) {
                break;
            }
            streak += 1;
            next = Some(day - 1);
        }
        Ok(Stats {
            plays,
            ms_played,
            ms_before,
            songs,
            artists,
            top_artists: named("artist")?,
            top_albums,
            top_genres: named("genre")?,
            top_tracks,
            top_plays: top.into_iter().map(|(_, n)| n).collect(),
            daily,
            hours,
            streak,
        })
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
        let s = stats(&db, 7, 0).unwrap();
        assert_eq!((s.plays, s.ms_played, s.songs, s.artists, s.streak), (3, 3500, 2, 2, 1));
        assert_eq!((s.top_plays.as_slice(), s.top_tracks[0].title.as_str()), (&[2, 1][..], "One"));
        assert_eq!((s.top_albums[0].title.as_str(), s.top_albums[0].plays), ("Y", 2));
        assert_eq!(s.hours.iter().sum::<i64>(), 3500);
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
        assert_eq!(stats(&db, 7, 0).unwrap().plays, 0);
        assert_eq!(stats(&db, 0, 0).unwrap().daily, [0]);
    }

    #[test]
    fn days_follow_the_listeners_calendar() {
        let (_d, db) = database();
        let id = add(&db, &[file("a", "One", "X", "Y", 1)])[0];
        // Half past ten in the evening, on days 9, 8 and 6; it is day 10.
        let evening = |day: i64| day * DAY + 22 * HOUR + HOUR / 2;
        for day in [1000 + 9, 1000 + 8, 1000 + 6] {
            db.write(|tx| Ok(tx.execute("INSERT INTO play_history (track_id, played_at, ms_played) VALUES (?, ?, 60000)", params![id, evening(day)]).map(drop)?)).unwrap();
        }
        let now = 1010 * DAY + HOUR;
        let s = stats_at(&db, 3, 0, now).unwrap();
        assert_eq!((s.daily, s.streak, s.ms_before, s.hours[22]), (vec![60000, 60000, 0], 2, 60000, 120000));
        // Two hours further east it was already the next day.
        let s = stats_at(&db, 3, 120, now).unwrap();
        assert_eq!((s.daily, s.streak, s.hours[0]), (vec![0, 60000, 60000], 2, 120000));
        // Everything ever, from the first day on.
        assert_eq!(stats_at(&db, 0, 0, now).unwrap().daily, [60000, 0, 60000, 60000, 0]);
    }
}
