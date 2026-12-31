//! Audius: an open, artist-run streaming network with a public API.
//! <https://docs.audius.org/api>

use super::http::{Api, part, some, text, year};
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::Result;
use crate::model::{Availability, Collection, CollectionKind, Track};
use async_trait::async_trait;
use serde_json::Value;

const BASE: &str = "https://api.audius.co/v1";
/// Audius asks every app to name itself.
const APP: (&str, &str) = ("app_name", "Undertone");
/// Streams are encoded at this rate.
const STREAM_KBPS: u32 = 320;

pub static INFO: ProviderInfo = ProviderInfo {
    id: "audius",
    name: "Audius",
    description: "Independent artists, full songs. Some can be downloaded when the artist allows it.",
    homepage: "https://audius.co",
    capabilities: Capabilities {
        search: &[SearchKind::Tracks, SearchKind::Artists, SearchKind::Albums, SearchKind::Playlists, SearchKind::Genres],
        playback: "full",
        downloads: true,
        discover: true,
        albums: true,
    },
    credentials: &[],
    setup_url: None,
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

pub struct Audius {
    pub api: Api,
}

impl Audius {
    async fn list(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<Value>> {
        let mut query = query.to_vec();
        query.push(APP);
        let mut answer: Value = self.api.json(&format!("{BASE}{path}"), &query).await?;
        Ok(match answer["data"].take() {
            Value::Array(items) => items,
            Value::Null => Vec::new(),
            one => vec![one],
        })
    }
}

fn artwork(v: &Value) -> Option<String> {
    v["480x480"].as_str().or(v["1000x1000"].as_str()).or(v["150x150"].as_str()).map(str::to_owned)
}

fn track(v: &Value) -> Option<Track> {
    if v["is_delete"].as_bool() == Some(true) || v["is_available"].as_bool() == Some(false) {
        return None;
    }
    let gated = v["is_stream_gated"].as_bool().unwrap_or(false);
    let download_gated = v["is_download_gated"].as_bool().unwrap_or(false);
    Some(Track {
        provider: INFO.id.into(),
        provider_ref: v["id"].as_str()?.into(),
        title: text(&v["title"]),
        artist: text(&v["user"]["name"]),
        genre: text(&v["genre"]),
        year: year(&text(&v["release_date"])),
        duration_ms: v["duration"].as_i64().map(|s| s * 1000),
        codec: "MP3".into(),
        bitrate_kbps: Some(STREAM_KBPS),
        art: artwork(&v["artwork"]).or_else(|| artwork(&v["user"]["profile_picture"])),
        page_url: some(text(&v["permalink"])).map(|p| format!("https://audius.co{p}")),
        // Gated tracks need a purchase or follow on Audius itself.
        availability: if gated { Availability::External } else { Availability::Full },
        downloadable: !download_gated && v["is_downloadable"].as_bool().unwrap_or(false),
        license: some(text(&v["license"])),
        ..Default::default()
    })
}

fn playlist(v: &Value) -> Option<Collection> {
    let is_album = v["is_album"].as_bool().unwrap_or(false);
    Some(Collection {
        provider: INFO.id.into(),
        provider_ref: v["id"].as_str()?.into(),
        kind: if is_album { CollectionKind::Album } else { CollectionKind::Playlist },
        title: text(&v["playlist_name"]),
        subtitle: text(&v["user"]["name"]),
        art: artwork(&v["artwork"]),
        page_url: some(text(&v["permalink"])).map(|p| format!("https://audius.co{p}")),
        year: year(&text(&v["release_date"])),
        track_count: v["track_count"].as_u64().map(|n| n as u32),
        genre: String::new(),
    })
}

fn artist(v: &Value) -> Option<Collection> {
    Some(Collection {
        provider: INFO.id.into(),
        provider_ref: v["id"].as_str()?.into(),
        kind: CollectionKind::Artist,
        title: text(&v["name"]),
        subtitle: format!("@{}", text(&v["handle"])),
        art: artwork(&v["profile_picture"]),
        page_url: Some(format!("https://audius.co/{}", text(&v["handle"]))),
        year: None,
        track_count: v["track_count"].as_u64().map(|n| n as u32),
        genre: String::new(),
    })
}

/// Audius genres are fixed names; match what the user typed to one of them.
fn genre_name(typed: &str) -> String {
    const GENRES: &[&str] = &[
        "Electronic", "Rock", "Metal", "Alternative", "Hip-Hop/Rap", "Experimental", "Punk", "Folk",
        "Pop", "Ambient", "Soundtrack", "World", "Jazz", "Acoustic", "Funk", "R&B/Soul", "Devotional",
        "Classical", "Reggae", "Podcasts", "Country", "Spoken Word", "Comedy", "Blues", "Kids",
        "Audiobooks", "Latin", "Lo-Fi", "Hyperpop", "Dancehall", "Techno", "Trap", "House", "Tech House",
        "Deep House", "Disco", "Electro", "Jungle", "Progressive House", "Hardstyle", "Glitch Hop",
        "Trance", "Future Bass", "Future House", "Tropical House", "Downtempo", "Drum & Bass", "Dubstep",
        "Jersey Club", "Vaporwave", "Moombahton",
    ];
    let key = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let wanted = key(typed);
    GENRES
        .iter()
        .find(|g| key(g) == wanted)
        .or_else(|| GENRES.iter().find(|g| key(g).contains(&wanted)))
        .map_or_else(|| typed.to_owned(), |g| (*g).to_owned())
}

#[async_trait]
impl Provider for Audius {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        let limit = r.limit.to_string();
        let query = [("query", r.text.as_str()), ("limit", limit.as_str())];
        Ok(match r.kind {
            SearchKind::Tracks => {
                self.list("/tracks/search", &query).await?.iter().filter_map(track).collect::<Vec<_>>().into()
            }
            SearchKind::Artists => {
                self.list("/users/search", &query).await?.iter().filter_map(artist).collect::<Vec<_>>().into()
            }
            SearchKind::Playlists => {
                let found = self.list("/playlists/search", &query).await?;
                found.iter().filter_map(playlist).collect::<Vec<_>>().into()
            }
            SearchKind::Albums => {
                let mut query = query.to_vec();
                query.push(("kind", "albums"));
                let found = self.list("/search/full", &query).await?;
                let albums = found.first().and_then(|v| v["albums"].as_array());
                albums.into_iter().flatten().filter_map(playlist).collect::<Vec<_>>().into()
            }
            SearchKind::Genres => {
                let genre = genre_name(&r.text);
                let query = [("genre", genre.as_str()), ("time", "month"), ("limit", limit.as_str())];
                self.list("/tracks/trending", &query).await?.iter().filter_map(track).collect::<Vec<_>>().into()
            }
            _ => SearchResults::default(),
        })
    }

    async fn resolve(&self, track: &Track) -> Result<Locator> {
        let url = format!("{BASE}/tracks/{}/stream?{}={}", part(&track.provider_ref), APP.0, APP.1);
        Ok(Locator::Http { url, headers: Vec::new() })
    }

    async fn collection(&self, c: &Collection) -> Result<CollectionDetail> {
        let id = &c.provider_ref;
        if c.kind == CollectionKind::Artist {
            let (tracks, albums) = (format!("/users/{id}/tracks"), format!("/users/{id}/albums"));
            let (tracks, albums) = tokio::join!(
                self.list(&tracks, &[("limit", "50"), ("sort", "plays")]),
                self.list(&albums, &[("limit", "20")]),
            );
            return Ok(CollectionDetail {
                collection: c.clone(),
                description: String::new(),
                tracks: tracks?.iter().filter_map(track).collect(),
                // Albums are an extra; their absence should not hide the songs.
                related: albums.unwrap_or_default().iter().filter_map(playlist).collect(),
            });
        }
        let (head, tracks) = (format!("/playlists/{id}"), format!("/playlists/{id}/tracks"));
        let (head, tracks) = tokio::join!(self.list(&head, &[]), self.list(&tracks, &[]));
        let head = head?;
        let info = head.first();
        Ok(CollectionDetail {
            collection: info.and_then(playlist).unwrap_or_else(|| c.clone()),
            description: info.map(|v| text(&v["description"])).unwrap_or_default(),
            tracks: tracks?.iter().filter_map(track).collect(),
            related: Vec::new(),
        })
    }

    async fn downloads(&self, t: &Track) -> Result<Vec<DownloadOption>> {
        // Ask again: the artist may have changed their mind since the search.
        let fresh = self.list(&format!("/tracks/{}", part(&t.provider_ref)), &[]).await?;
        let allowed = fresh.first().and_then(track).is_some_and(|t| t.downloadable);
        if !allowed {
            return Err(crate::error::Error::NotAllowed(
                "The artist has not made this track available for download.".into(),
            ));
        }
        Ok(vec![DownloadOption {
            id: "mp3".into(),
            format: "MP3".into(),
            extension: "mp3".into(),
            lossless: false,
            bitrate_kbps: Some(STREAM_KBPS),
            size: None,
            url: format!("{BASE}/tracks/{}/download?{}={}", part(&t.provider_ref), APP.0, APP.1),
        }])
    }

    fn knows_similar(&self) -> bool {
        true
    }

    /// Audius relates songs by who saved both of them. Further down its list
    /// it fills up with whatever is popular, so only the top is used.
    async fn similar(&self, r: &SimilarRequest) -> Result<Vec<Suggestion>> {
        let limit = r.limit.min(20).to_string();
        let path = format!("/tracks/{}/related", part(&r.seed.provider_ref));
        let found = self.list(&path, &[("limit", limit.as_str())]).await?;
        Ok(ranked(found.iter().filter_map(track), 0.95, 0.65))
    }

    /// Audius ranks its albums, but not by genre.
    async fn albums(&self, genre: Option<&Genre>) -> Result<Vec<Collection>> {
        if genre.is_some() {
            return Ok(Vec::new());
        }
        let found = self.list("/playlists/trending", &[("type", "album"), ("time", "month"), ("limit", "100")]).await?;
        Ok(found.iter().filter_map(playlist).filter(|c| c.kind == CollectionKind::Album).collect())
    }

    async fn discover(&self) -> Result<Vec<Shelf>> {
        let (tracks, playlists) = tokio::join!(
            self.list("/tracks/trending", &[("limit", "20"), ("time", "week")]),
            self.list("/playlists/trending", &[("limit", "12"), ("time", "week")]),
        );
        let shelf = |title: &str, tracks, collections| Shelf {
            title: title.into(),
            provider: INFO.id.into(),
            tracks,
            collections,
        };
        Ok(vec![
            shelf("Trending this week", tracks?.iter().filter_map(track).collect(), vec![]),
            shelf("Popular playlists", vec![], playlists?.iter().filter_map(playlist).collect()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gated_and_deleted_tracks_are_handled() {
        let base = json!({ "id": "a", "title": " T ", "duration": 10, "is_downloadable": true, "user": { "name": "U" } });
        let t = track(&base).unwrap();
        assert_eq!((t.title.as_str(), t.duration_ms, t.downloadable), ("T", Some(10_000), true));
        let mut gated = base.clone();
        gated["is_stream_gated"] = json!(true);
        gated["is_download_gated"] = json!(true);
        let t = track(&gated).unwrap();
        assert_eq!((t.availability, t.downloadable), (Availability::External, false));
        let mut deleted = base;
        deleted["is_delete"] = json!(true);
        assert!(track(&deleted).is_none());
    }

    #[test]
    fn typed_genres_map_to_audius_names() {
        assert_eq!(genre_name("drum and bass"), "drum and bass");
        assert_eq!(genre_name("hip hop"), "Hip-Hop/Rap");
        assert_eq!(genre_name("lofi"), "Lo-Fi");
    }
}
