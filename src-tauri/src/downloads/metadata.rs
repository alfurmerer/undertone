//! Finding missing tags in MusicBrainz, the open music encyclopedia, and
//! covers in the Cover Art Archive. <https://musicbrainz.org/doc/MusicBrainz_API>

use crate::error::{Error, Result};
use crate::library::database::name_key;
use crate::net::{Net, read_limited};
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

/// MusicBrainz allows one request a second per app.
const PAUSE: Duration = Duration::from_millis(1100);

const MAX_ANSWER: usize = 20 * 1024 * 1024;

pub struct MetadataLookup {
    net: Arc<Net>,
    next: Mutex<Instant>,
}

/// One possible match for a recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub release_date: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub genre: String,
    pub duration_ms: Option<i64>,
    /// 0 to 100, from MusicBrainz.
    pub score: u32,
    pub cover_url: String,
    #[serde(skip)]
    rank: Rank,
}

/// How far a release is from being the original album: smaller is closer.
/// Not official, not a plain studio release, not an album, then the date.
type Rank = (bool, bool, bool, String);

fn rank(release: &Value) -> Rank {
    let group = &release["release-group"];
    let plain = group["secondary-types"].as_array().is_none_or(|t| t.is_empty());
    let date = release["date"].as_str().filter(|d| !d.is_empty()).unwrap_or("9999").to_owned();
    (release["status"] != "Official", !plain, group["primary-type"] != "Album", date)
}

fn string(v: &Value) -> String {
    v.as_str().unwrap_or("").to_owned()
}

fn credit(v: &Value) -> String {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|a| format!("{}{}", string(&a["name"]), string(&a["joinphrase"])))
        .collect()
}

/// The release a listener most likely means: an official studio album over
/// singles, compilations and live sets, and the earliest edition of it.
fn best_release(recording: &Value) -> Option<&Value> {
    recording["releases"].as_array()?.iter().min_by_key(|r| rank(r))
}

fn parse(answer: &Value) -> Vec<Match> {
    answer["recordings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let release = best_release(r)?;
            let medium = &release["media"][0];
            let artist = credit(&r["artist-credit"]);
            let album_artist = credit(&release["artist-credit"]);
            let genre = r["tags"]
                .as_array()
                .and_then(|t| t.iter().max_by_key(|t| t["count"].as_i64()))
                .map(|t| string(&t["name"]))
                .unwrap_or_default();
            Some(Match {
                title: string(&r["title"]),
                album: string(&release["title"]),
                album_artist: if album_artist.is_empty() { artist.clone() } else { album_artist },
                artist,
                release_date: string(&release["date"]),
                track_no: medium["track"][0]["number"].as_str().and_then(|n| n.parse().ok()),
                disc_no: medium["position"].as_u64().map(|n| n as u32),
                genre,
                duration_ms: r["length"].as_i64(),
                score: r["score"].as_u64().unwrap_or(0) as u32,
                cover_url: format!(
                    "https://coverartarchive.org/release/{}/front-500",
                    release["id"].as_str()?
                ),
                rank: rank(release),
            })
        })
        .collect()
}

fn escape(s: &str) -> String {
    s.replace(['\\', '"'], " ")
}

impl MetadataLookup {
    pub fn new(net: Arc<Net>) -> Self {
        Self { net, next: Mutex::new(Instant::now()) }
    }

    pub async fn search(&self, title: &str, artist: &str) -> Result<Vec<Match>> {
        self.ask(title, artist, "25").await
    }

    async fn ask(&self, title: &str, artist: &str, limit: &str) -> Result<Vec<Match>> {
        if title.trim().is_empty() {
            return Err(Error::Invalid("Enter a title to look up.".into()));
        }
        let mut query = format!("recording:\"{}\"", escape(title));
        if !artist.trim().is_empty() {
            query += &format!(" AND artist:\"{}\"", escape(artist));
        }
        for _ in 0..4 {
            {
                // Held while waiting, so that parallel callers form a queue.
                let mut next = self.next.lock().await;
                tokio::time::sleep_until(*next).await;
                *next = Instant::now() + PAUSE;
            }
            let response = self
                .net
                .get("https://musicbrainz.org/ws/2/recording")?
                .query(&[("query", query.as_str()), ("fmt", "json"), ("limit", limit)])
                .send()
                .await?;
            // 503 means "slow down", or that their search is overloaded.
            if response.status().as_u16() == 503 {
                *self.next.lock().await = Instant::now() + PAUSE * 2;
                continue;
            }
            let bytes = read_limited(response.error_for_status()?, MAX_ANSWER).await?;
            let answer = serde_json::from_slice(&bytes).map_err(|_| Error::Network("MusicBrainz sent an answer that could not be read".into()))?;
            return Ok(parse(&answer));
        }
        Err(Error::Network("MusicBrainz is busy. Try again in a minute".into()))
    }

    /// A match good enough to apply without asking, or nothing.
    pub async fn confident(&self, title: &str, artist: &str, duration_ms: Option<i64>) -> Result<Option<Match>> {
        // A famous song has over a hundred equally good answers in no fixed order,
        // and the original album may be any of them.
        let found = self.ask(title, artist, "100").await?;
        Ok(most_original(found, title, artist, duration_ms))
    }

    /// Downloads a picture; `None` when there is none.
    pub async fn picture(&self, url: &str) -> Result<Option<Vec<u8>>> {
        let response = self.net.get_public(url)?.send().await?;
        if response.status().as_u16() == 404 {
            return Ok(None);
        }
        let bytes = read_limited(response.error_for_status()?, MAX_ANSWER).await?;
        Ok(image::guess_format(&bytes).is_ok().then_some(bytes))
    }
}

/// Wrong tags are worse than missing ones, so names and length must agree.
fn is_confident(m: &Match, title: &str, artist: &str, duration_ms: Option<i64>) -> bool {
    let close = match (m.duration_ms, duration_ms) {
        (Some(a), Some(b)) => (a - b).abs() <= 4000,
        _ => false,
    };
    m.score >= 90 && close && name_key(&m.title) == name_key(title) && name_key(&m.artist) == name_key(artist)
}

/// A famous song has many recordings that all fit, most of them known only
/// from compilations, so the one from the original album is taken.
fn most_original(found: Vec<Match>, title: &str, artist: &str, duration_ms: Option<i64>) -> Option<Match> {
    found.into_iter().filter(|m| is_confident(m, title, artist, duration_ms)).min_by(|a, b| a.rank.cmp(&b.rank))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer() -> Value {
        json!({ "recordings": [{
            "title": "Song", "score": 98, "length": 200_000,
            "artist-credit": [{ "name": "A", "joinphrase": " & " }, { "name": "B" }],
            "releases": [
                { "id": "live", "title": "Live", "status": "Official", "date": "1990",
                  "release-group": { "primary-type": "Album", "secondary-types": ["Live"] } },
                { "id": "late", "title": "Album (reissue)", "status": "Official", "date": "2010",
                  "release-group": { "primary-type": "Album" } },
                { "id": "first", "title": "Album", "status": "Official", "date": "2001-02-03",
                  "release-group": { "primary-type": "Album" },
                  "media": [{ "position": 1, "track": [{ "number": "4" }] }] }
            ]
        }]})
    }

    #[test]
    fn the_original_studio_album_wins() {
        let m = parse(&answer()).remove(0);
        assert_eq!((m.album.as_str(), m.artist.as_str(), m.track_no), ("Album", "A & B", Some(4)));
        assert_eq!(m.release_date, "2001-02-03");
        assert!(m.cover_url.contains("/first/"));
    }

    #[test]
    fn the_original_album_wins_across_recordings() {
        let mut compilation = parse(&answer()).remove(0);
        compilation.album = "Ultimate Collection".into();
        compilation.rank = (false, true, false, "1999".into());
        let found = vec![compilation, parse(&answer()).remove(0)];
        assert_eq!(most_original(found, "Song", "A & B", Some(200_000)).unwrap().album, "Album");
    }

    #[test]
    fn only_close_matches_are_trusted() {
        let m = parse(&answer()).remove(0);
        assert!(is_confident(&m, "song", "a & b", Some(202_000)));
        assert!(!is_confident(&m, "song", "a & b", Some(260_000)));
        assert!(!is_confident(&m, "song", "someone", Some(200_000)));
        assert!(!is_confident(&m, "song", "a & b", None));
    }
}
