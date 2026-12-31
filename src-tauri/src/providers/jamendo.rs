//! Jamendo: Creative Commons music. Needs a free client id.
//! <https://developer.jamendo.com/v3.0>

use super::http::{Api, some, text, year};
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Availability, Collection, CollectionKind, Track};
use async_trait::async_trait;
use serde_json::Value;

const BASE: &str = "https://api.jamendo.com/v3.0";

pub static INFO: ProviderInfo = ProviderInfo {
    id: "jamendo",
    name: "Jamendo",
    description: "Creative Commons music, with FLAC downloads where the artist allows them.",
    homepage: "https://www.jamendo.com",
    capabilities: Capabilities {
        search: &[SearchKind::Tracks, SearchKind::Albums, SearchKind::Artists, SearchKind::Genres],
        playback: "full",
        downloads: true,
        discover: true,
        albums: false,
    },
    credentials: &[CredentialField { key: "client_id", label: "Client ID" }],
    setup_url: Some("https://devportal.jamendo.com"),
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

pub struct Jamendo {
    pub api: Api,
}

impl Jamendo {
    async fn list(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<Value>> {
        let id = self.api.credential(INFO.id, "client_id")?;
        let mut query = query.to_vec();
        query.extend([("client_id", id.as_str()), ("format", "json")]);
        let answer: Value = self.api.json(&format!("{BASE}/{path}/"), &query).await?;
        // Failures arrive with status 200 and a message in the header.
        if answer["headers"]["status"] == "failed" {
            let message = text(&answer["headers"]["error_message"]);
            return Err(Error::provider(INFO.name, message));
        }
        Ok(answer["results"].as_array().cloned().unwrap_or_default())
    }
}

fn track(v: &Value) -> Option<Track> {
    Some(Track {
        provider: INFO.id.into(),
        provider_ref: some(text(&v["id"]))?,
        title: text(&v["name"]),
        artist: text(&v["artist_name"]),
        album: text(&v["album_name"]),
        genre: text(&v["musicinfo"]["tags"]["genres"]),
        year: year(&text(&v["releasedate"])),
        track_no: v["position"].as_u64().map(|n| n as u32).filter(|n| *n > 0),
        duration_ms: text(&v["duration"]).parse::<i64>().ok().map(|s| s * 1000),
        codec: "MP3".into(),
        art: some(text(&v["album_image"])).or_else(|| some(text(&v["image"]))),
        page_url: some(text(&v["shareurl"])),
        availability: Availability::Full,
        downloadable: v["audiodownload_allowed"].as_bool().unwrap_or(false),
        license: some(text(&v["license_ccurl"])).map(|_| "Creative Commons".into()),
        ..Default::default()
    })
}

fn collection(v: &Value, kind: CollectionKind) -> Option<Collection> {
    Some(Collection {
        provider: INFO.id.into(),
        provider_ref: some(text(&v["id"]))?,
        kind,
        title: text(&v["name"]),
        subtitle: text(&v["artist_name"]),
        art: some(text(&v["image"])),
        page_url: some(text(&v["shareurl"])),
        year: year(&text(&v["releasedate"])),
        track_count: None,
        genre: String::new(),
    })
}

const TRACK_EXTRAS: [(&str, &str); 3] =
    [("include", "musicinfo"), ("audioformat", "mp32"), ("imagesize", "500")];

#[async_trait]
impl Provider for Jamendo {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        let limit = r.limit.to_string();
        let mut query = vec![("limit", limit.as_str())];
        Ok(match r.kind {
            SearchKind::Tracks | SearchKind::Genres => {
                query.extend(TRACK_EXTRAS);
                let field = if r.kind == SearchKind::Tracks { "search" } else { "fuzzytags" };
                query.extend([(field, r.text.as_str()), ("order", "popularity_total")]);
                self.list("tracks", &query).await?.iter().filter_map(track).collect::<Vec<_>>().into()
            }
            SearchKind::Albums => {
                query.extend([("namesearch", r.text.as_str()), ("imagesize", "400")]);
                let found = self.list("albums", &query).await?;
                found.iter().filter_map(|v| collection(v, CollectionKind::Album)).collect::<Vec<_>>().into()
            }
            SearchKind::Artists => {
                query.push(("namesearch", r.text.as_str()));
                let found = self.list("artists", &query).await?;
                found.iter().filter_map(|v| collection(v, CollectionKind::Artist)).collect::<Vec<_>>().into()
            }
            _ => SearchResults::default(),
        })
    }

    async fn resolve(&self, t: &Track) -> Result<Locator> {
        let mut query = vec![("id", t.provider_ref.as_str())];
        query.extend(TRACK_EXTRAS);
        let found = self.list("tracks", &query).await?;
        let url = found
            .first()
            .and_then(|v| some(text(&v["audio"])))
            .ok_or_else(|| Error::NotFound("That track".into()))?;
        Ok(Locator::Http { url, headers: Vec::new() })
    }

    async fn collection(&self, c: &Collection) -> Result<CollectionDetail> {
        let field = if c.kind == CollectionKind::Artist { "artist_id" } else { "album_id" };
        let mut query = vec![(field, c.provider_ref.as_str()), ("limit", "100")];
        query.extend(TRACK_EXTRAS);
        let tracks = self.list("tracks", &query).await?.iter().filter_map(track).collect();
        let related = if c.kind == CollectionKind::Artist {
            let query = [("artist_id", c.provider_ref.as_str()), ("limit", "30"), ("imagesize", "400")];
            let albums = self.list("albums", &query).await.unwrap_or_default();
            albums.iter().filter_map(|v| collection(v, CollectionKind::Album)).collect()
        } else {
            Vec::new()
        };
        Ok(CollectionDetail { collection: c.clone(), description: String::new(), tracks, related })
    }

    fn knows_similar(&self) -> bool {
        true
    }

    async fn similar(&self, r: &SimilarRequest) -> Result<Vec<Suggestion>> {
        let limit = r.limit.to_string();
        let mut query = vec![("id", r.seed.provider_ref.as_str()), ("limit", limit.as_str())];
        query.extend(TRACK_EXTRAS);
        let found = self.list("tracks/similar", &query).await?;
        Ok(ranked(found.iter().filter_map(track), 0.95, 0.65))
    }

    async fn downloads(&self, t: &Track) -> Result<Vec<DownloadOption>> {
        let mut options = Vec::new();
        let formats = [("flac", "FLAC", "flac", true), ("mp32", "MP3", "mp3", false), ("ogg", "Vorbis", "ogg", false)];
        for (id, format, extension, lossless) in formats {
            let found =
                self.list("tracks", &[("id", &t.provider_ref), ("audiodlformat", id)]).await?;
            let Some(v) = found.first().filter(|v| v["audiodownload_allowed"] == true) else { break };
            if let Some(url) = some(text(&v["audiodownload"])) {
                options.push(DownloadOption {
                    id: id.into(),
                    format: format.into(),
                    extension: extension.into(),
                    lossless,
                    bitrate_kbps: None,
                    size: None,
                    url,
                });
            }
        }
        if options.is_empty() {
            return Err(Error::NotAllowed(
                "The artist has not made this track available for download.".into(),
            ));
        }
        Ok(options)
    }

    async fn discover(&self) -> Result<Vec<Shelf>> {
        if crate::system::secrets::get(INFO.id, "client_id").is_none() {
            return Ok(Vec::new());
        }
        let mut query = vec![("limit", "20"), ("order", "popularity_week")];
        query.extend(TRACK_EXTRAS);
        Ok(vec![Shelf {
            title: "Popular on Jamendo".into(),
            provider: INFO.id.into(),
            tracks: self.list("tracks", &query).await?.iter().filter_map(track).collect(),
            collections: vec![],
        }])
    }
}
