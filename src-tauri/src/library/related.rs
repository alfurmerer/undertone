//! Songs in the library that go with another one, judged by who made them,
//! their genre and their year.

use super::Database;
use super::tracks::{COLUMNS, from_row};
use crate::error::Result;
use crate::model::Track;
use crate::similar::names::{Named, artist_key, genre_likeness, title_key};
use rusqlite::Connection;
use std::collections::HashMap;

/// Songs offered by one artist who was only named, not a particular song.
const PER_ARTIST: i64 = 4;
/// Genres looked into, closest first.
const GENRES: usize = 8;

/// Library songs and how close each is, from 0 to 1.
pub fn find(db: &Database, seed: &Track, wishes: &[Named], limit: usize) -> Result<Vec<(Track, f32)>> {
    db.read(|c| {
        let mut found = by_artists(c, seed, wishes)?;
        found.extend(by_genre(c, seed, limit)?);
        // The best reason for a song counts.
        let mut best: HashMap<i64, (Track, f32)> = HashMap::new();
        for (track, closeness) in found {
            let Some(id) = track.id.filter(|id| Some(*id) != seed.id) else { continue };
            let closeness = closeness + liking(&track);
            if best.get(&id).is_none_or(|(_, other)| *other < closeness) {
                best.insert(id, (track, closeness));
            }
        }
        let mut found: Vec<_> = best.into_values().collect();
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        found.truncate(limit);
        Ok(found)
    })
}

/// A small push for songs the user likes, and some chance.
fn liking(t: &Track) -> f32 {
    let liked = if t.favorite { 0.04 } else { 0.0 } + if t.play_count > 0 { 0.02 } else { 0.0 };
    liked + fastrand::f32() * 0.04
}

fn by_artists(c: &Connection, seed: &Track, wishes: &[Named]) -> Result<Vec<(Track, f32)>> {
    // For each artist: how high the best wish stands, and the songs named.
    let mut wanted: HashMap<String, (usize, HashMap<String, usize>)> = HashMap::new();
    for (rank, wish) in wishes.iter().enumerate() {
        let entry = wanted.entry(artist_key(&wish.artist)).or_insert_with(|| (rank, HashMap::new()));
        if !wish.title.is_empty() {
            entry.1.entry(title_key(&wish.title)).or_insert(rank);
        }
    }
    let own = artist_key(&seed.artist);
    if !own.is_empty() {
        wanted.entry(own.clone()).or_insert_with(|| (0, HashMap::new()));
    }
    if wanted.is_empty() {
        return Ok(Vec::new());
    }

    let place = |rank: usize| rank as f32 / wishes.len().max(1) as f32;
    let mut artists = c.prepare_cached("SELECT id, name FROM artists")?;
    let known: Vec<(i64, String)> = artists
        .query_map([], |r| Ok((r.get(0)?, artist_key(&r.get::<_, String>(1)?))))?
        .collect::<rusqlite::Result<_>>()?;
    let mut songs = c.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM tracks t WHERE t.artist_id = ? AND t.in_library = 1 ORDER BY random() LIMIT 500"
    ))?;
    let mut found = Vec::new();
    for (id, key) in known {
        let Some((rank, titles)) = wanted.get(&key) else { continue };
        let mut others = 0;
        for track in songs.query_map([id], from_row)? {
            let track = track?;
            if let Some(rank) = titles.get(&title_key(&track.title)) {
                found.push((track, 1.0 - 0.25 * place(*rank)));
            } else if others < PER_ARTIST {
                others += 1;
                let closeness = if key == own { 0.55 } else { 0.65 - 0.15 * place(*rank) };
                found.push((track, closeness));
            }
        }
    }
    Ok(found)
}

fn by_genre(c: &Connection, seed: &Track, limit: usize) -> Result<Vec<(Track, f32)>> {
    if seed.genre.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut genres: Vec<(String, f32)> = c
        .prepare_cached("SELECT DISTINCT genre COLLATE NOCASE FROM tracks WHERE in_library = 1 AND genre <> ''")?
        .query_map([], |r| r.get::<_, String>(0))?
        .filter_map(|g| g.map(|g| (genre_likeness(&seed.genre, &g), g)).map(|(l, g)| (l > 0.0).then_some((g, l))).transpose())
        .collect::<rusqlite::Result<_>>()?;
    genres.sort_by(|a, b| b.1.total_cmp(&a.1));
    // Closest years first, and among those any song.
    let mut songs = c.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM tracks t WHERE t.in_library = 1 AND t.genre = ?1 COLLATE NOCASE
         ORDER BY min(abs(coalesce(t.year, ?2 + 15) - ?2) / 3, 7), random() LIMIT ?3"
    ))?;
    let mut found = Vec::new();
    for (genre, likeness) in genres.into_iter().take(GENRES) {
        for track in songs.query_map((&genre, seed.year.unwrap_or(2000), limit as i64), from_row)? {
            let track = track?;
            let apart = match (track.year, seed.year) {
                (Some(a), Some(b)) => a.abs_diff(b).min(20) as f32 / 20.0,
                _ => 0.7,
            };
            found.push((track, 0.3 + 0.15 * likeness + 0.08 * (1.0 - apart)));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;
    use crate::library::tracks::{ScannedFile, get, upsert_local};

    fn add(db: &Database, title: &str, artist: &str, genre: &str, year: i32) -> i64 {
        let track = Track {
            provider_ref: format!("C:\\{artist} - {title}.flac"),
            title: title.into(),
            artist: artist.into(),
            genre: genre.into(),
            year: Some(year),
            ..Default::default()
        };
        db.write(|tx| upsert_local(tx, &ScannedFile { track, ..Default::default() })).unwrap()
    }

    fn titles(found: &[(Track, f32)]) -> Vec<&str> {
        found.iter().map(|(t, _)| t.title.as_str()).collect()
    }

    #[test]
    fn named_songs_beat_named_artists_beat_genre() {
        let (_dir, db) = database();
        let seed = add(&db, "Around the World", "Daft Punk", "House", 1997);
        add(&db, "Hey Boy Hey Girl (Remastered)", "The Chemical Brothers", "Big Beat", 1999);
        add(&db, "Phantom", "Justice", "Electro", 2007);
        add(&db, "Music Sounds Better", "Stardust", "house", 1998);
        add(&db, "Old House", "Somebody", "House", 1960);
        add(&db, "Fugue", "Bach", "Classical", 1720);
        let wishes = [
            Named { title: "Hey Boy Hey Girl".into(), artist: "Chemical Brothers".into() },
            Named { title: "Genesis".into(), artist: "Justice".into() },
        ];
        let seed = get(&db, seed).unwrap().unwrap();
        let found = find(&db, &seed, &wishes, 10).unwrap();
        assert_eq!(titles(&found), ["Hey Boy Hey Girl (Remastered)", "Phantom", "Music Sounds Better", "Old House"]);
    }

    #[test]
    fn works_from_the_library_alone() {
        let (_dir, db) = database();
        let seed = add(&db, "One", "Band", "Hard Rock", 1980);
        add(&db, "Two", "Band", "", 1981);
        add(&db, "Three", "Others", "Rock", 1980);
        add(&db, "Four", "Singer", "Pop", 1980);
        let seed = get(&db, seed).unwrap().unwrap();
        assert_eq!(titles(&find(&db, &seed, &[], 10).unwrap()), ["Two", "Three"]);
        // No artist, no genre: nothing to go by, so nothing is claimed.
        let blank = Track { title: "One".into(), ..Default::default() };
        assert!(find(&db, &blank, &[], 10).unwrap().is_empty());
    }
}
