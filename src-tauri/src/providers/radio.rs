//! Internet radio from the community-run Radio Browser directory.
//! <https://api.radio-browser.info>

use super::http::{Api, part, some, text};
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Availability, Track};
use async_trait::async_trait;
use serde_json::Value;

/// Resolves to whichever mirrors are up.
const BASE: &str = "https://all.api.radio-browser.info/json";

pub static INFO: ProviderInfo = ProviderInfo {
    id: "radio",
    name: "Radio Browser",
    description: "Tens of thousands of live internet radio stations.",
    homepage: "https://www.radio-browser.info",
    capabilities: Capabilities {
        search: &[SearchKind::Stations, SearchKind::Genres],
        playback: "full",
        downloads: false,
        discover: true,
        albums: false,
    },
    credentials: &[],
    setup_url: None,
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

pub struct Radio {
    pub api: Api,
}

fn station(v: &Value) -> Option<Track> {
    // Segmented (HLS) radio is not supported by the live stream reader.
    if v["hls"].as_i64() == Some(1) {
        return None;
    }
    let codec = match text(&v["codec"]).as_str() {
        "MP3" => "MP3",
        "AAC" | "AAC+" => "AAC",
        "OGG" => "Vorbis",
        "FLAC" => "FLAC",
        _ => return None,
    };
    let tags = text(&v["tags"]);
    let genre = tags.split(',').next().unwrap_or("").trim().to_owned();
    let place = text(&v["country"]);
    Some(Track {
        provider: INFO.id.into(),
        provider_ref: some(text(&v["stationuuid"]))?,
        title: text(&v["name"]),
        artist: if place.is_empty() { "Live radio".into() } else { place },
        album: "Live radio".into(),
        genre,
        codec: codec.into(),
        bitrate_kbps: v["bitrate"].as_u64().map(|b| b as u32).filter(|b| *b > 0),
        art: some(text(&v["favicon"])).filter(|u| u.starts_with("https://")),
        page_url: some(text(&v["homepage"])),
        availability: Availability::Live,
        ..Default::default()
    })
}

impl Radio {
    async fn stations(&self, query: &[(&str, &str)]) -> Result<Vec<Track>> {
        let mut query = query.to_vec();
        query.extend([("hidebroken", "true"), ("order", "clickcount"), ("reverse", "true")]);
        let found: Vec<Value> = self.api.json(&format!("{BASE}/stations/search"), &query).await?;
        let mut stations: Vec<Track> = found.iter().filter_map(station).collect();
        // The same station is often listed several times.
        let mut seen = std::collections::HashSet::new();
        stations.retain(|t| seen.insert(t.title.to_lowercase()));
        Ok(stations)
    }
}

#[async_trait]
impl Provider for Radio {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        let field = match r.kind {
            SearchKind::Stations => "name",
            SearchKind::Genres => "tag",
            _ => return Ok(SearchResults::default()),
        };
        let limit = r.limit.to_string();
        let text = r.text.to_lowercase();
        Ok(self.stations(&[(field, &text), ("limit", &limit)]).await?.into())
    }

    async fn resolve(&self, t: &Track) -> Result<Locator> {
        // This address also counts the listen, which the directory asks for.
        let answer: Value = self.api.json(&format!("{BASE}/url/{}", part(&t.provider_ref)), &[]).await?;
        let url = some(text(&answer["url"])).ok_or_else(|| Error::NotFound("That station".into()))?;
        Ok(Locator::Live { url })
    }

    async fn discover(&self) -> Result<Vec<Shelf>> {
        let tracks = self.stations(&[("limit", "30"), ("tag", "music")]).await?;
        Ok(vec![Shelf {
            title: "Radio stations on air".into(),
            provider: INFO.id.into(),
            tracks: tracks.into_iter().take(15).collect(),
            collections: vec![],
        }])
    }
}
