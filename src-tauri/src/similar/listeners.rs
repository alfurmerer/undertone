//! What people play together, from ListenBrainz: an open, non-profit record
//! of listening habits. <https://labs.api.listenbrainz.org>
//!
//! Only the song's title and artist are sent.

use super::names;
use crate::model::Track;
use crate::net::Net;
use crate::providers::http::{Api, text};
use crate::providers::traits::Named;
use crate::search::cache::Cache;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

const BASE: &str = "https://labs.api.listenbrainz.org";
/// Which of their calculations to use: all years, whole listening sessions.
const SONGS: &str = "session_based_days_7500_session_300_contribution_5_threshold_15_limit_50_skip_30";
const ARTISTS: &str = "session_based_days_7500_session_300_contribution_5_threshold_10_limit_100_filter_True_skip_30";
/// Fewer similar songs than this are topped up with similar artists.
const ENOUGH: usize = 12;
/// The next song should not wait long for advice.
const PATIENCE: Duration = Duration::from_secs(8);

pub struct Listeners {
    api: Api,
    cache: Cache<(String, String), Vec<Named>>,
}

impl Listeners {
    pub fn new(net: Arc<Net>) -> Self {
        Self { api: Api { net, name: "ListenBrainz" }, cache: Cache::new(64, Duration::from_secs(6 * 3600)) }
    }

    /// Songs and artists that go with this song, best first. Empty when they
    /// do not know it or cannot be reached: this is advice, not a need.
    pub async fn ask(&self, seed: &Track) -> Vec<Named> {
        let (artist, title) = (names::main_artist(&seed.artist), names::title(&seed.title));
        if artist.is_empty() || title.is_empty() {
            return Vec::new();
        }
        let key = (names::artist_key(&artist), names::title_key(&title));
        if let Some(hit) = self.cache.get(&key) {
            return hit;
        }
        match tokio::time::timeout(PATIENCE, self.look_up(&artist, &title)).await {
            Ok(Ok(found)) => {
                self.cache.put(key, found.clone());
                found
            }
            Ok(Err(e)) => {
                tracing::debug!("ListenBrainz: {e}");
                Vec::new()
            }
            Err(_) => {
                tracing::debug!("ListenBrainz took too long");
                Vec::new()
            }
        }
    }

    async fn list(&self, path: &str, query: &[(&str, &str)]) -> crate::error::Result<Vec<Value>> {
        self.api.json(&format!("{BASE}/{path}/json"), query).await
    }

    async fn look_up(&self, artist: &str, title: &str) -> crate::error::Result<Vec<Named>> {
        let matches = self.list("acr-lookup", &[("artist_credit_name", artist), ("recording_name", title)]).await?;
        let Some((song, performer)) = matches.first().and_then(|m| matched(m, artist)) else {
            return Ok(Vec::new());
        };
        let mut found = songs(&self.list("similar-recordings", &[("recording_mbids", &song), ("algorithm", SONGS)]).await?);
        if found.len() < ENOUGH {
            // An extra: without it, the few songs found still help.
            let more = self.list("similar-artists", &[("artist_mbids", &performer), ("algorithm", ARTISTS)]).await;
            found.extend(artists(&more.unwrap_or_default()));
        }
        Ok(found)
    }
}

/// The ids of the song and its performer. Their search forgives typing
/// mistakes, so a match by somebody else has to be turned down.
fn matched(m: &Value, artist: &str) -> Option<(String, String)> {
    let (asked, answered) = (names::artist_key(artist), names::artist_key(&text(&m["artist_credit_name"])));
    let same = !answered.is_empty() && (asked.contains(&answered) || answered.contains(&asked));
    let ids = (text(&m["recording_mbid"]), text(&m["artist_mbids"]));
    (same && !ids.0.is_empty() && !ids.1.is_empty()).then_some(ids)
}

fn songs(found: &[Value]) -> Vec<Named> {
    found
        .iter()
        .map(|v| Named { title: text(&v["recording_name"]), artist: text(&v["artist_credit_name"]) })
        .filter(|n| !n.title.is_empty() && !n.artist.is_empty())
        .collect()
}

fn artists(found: &[Value]) -> Vec<Named> {
    found
        .iter()
        .take(40)
        .map(|v| Named { title: String::new(), artist: text(&v["name"]) })
        .filter(|n| !n.artist.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn answers_are_read_and_wrong_artists_refused() {
        let m = json!({ "artist_credit_name": "Daft Punk", "recording_mbid": "r", "artist_mbids": ["a", "b"] });
        assert_eq!(matched(&m, "daft punk"), Some(("r".into(), "a".into())));
        assert_eq!(matched(&m, "Walt Ribeiro"), None);
        assert_eq!(matched(&json!({}), "daft punk"), None);

        let found = songs(&[json!({ "recording_name": "DARE", "artist_credit_name": "Gorillaz" }), json!({ "recording_name": null })]);
        assert_eq!(found, [Named { title: "DARE".into(), artist: "Gorillaz".into() }]);
        assert_eq!(artists(&[json!({ "name": "Justice" })])[0].artist, "Justice");
    }
}
