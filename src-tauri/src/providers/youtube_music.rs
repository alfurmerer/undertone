//! YouTube Music search through the official YouTube Data API.
//! <https://developers.google.com/youtube/v3>
//!
//! YouTube's terms do not let other apps play its audio on its own, so
//! results open in YouTube Music. Nothing is streamed or downloaded here.

use super::http::{Api, some, text, year};
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Availability, Track};
use async_trait::async_trait;
use serde_json::Value;

const BASE: &str = "https://www.googleapis.com/youtube/v3";

pub static INFO: ProviderInfo = ProviderInfo {
    id: "youtube",
    name: "YouTube Music",
    description: "Finds songs and opens them in YouTube Music, as YouTube's terms require. Needs your own API key.",
    homepage: "https://music.youtube.com",
    capabilities: Capabilities {
        search: &[SearchKind::Tracks],
        playback: "external",
        downloads: false,
        discover: false,
        albums: false,
    },
    credentials: &[CredentialField { key: "api_key", label: "API key" }],
    setup_url: Some("https://developers.google.com/youtube/v3/getting-started"),
    enabled_by_default: true,
    offline: false,
};

pub struct YouTubeMusic {
    pub api: Api,
}

/// `PT1H2M3S` in milliseconds.
fn duration_ms(iso: &str) -> Option<i64> {
    let (mut total, mut number) = (0i64, 0i64);
    for c in iso.strip_prefix("PT")?.chars() {
        match c {
            '0'..='9' => number = number * 10 + c.to_digit(10)? as i64,
            'H' | 'M' | 'S' => {
                total += number * match c { 'H' => 3600, 'M' => 60, _ => 1 };
                number = 0;
            }
            _ => return None,
        }
    }
    Some(total * 1000)
}

fn track(v: &Value) -> Option<Track> {
    let id = v["id"].as_str()?;
    let s = &v["snippet"];
    let channel = text(&s["channelTitle"]);
    Some(Track {
        provider: INFO.id.into(),
        provider_ref: id.into(),
        title: text(&s["title"]),
        artist: channel.strip_suffix(" - Topic").unwrap_or(&channel).to_owned(),
        year: year(&text(&s["publishedAt"])),
        duration_ms: duration_ms(&text(&v["contentDetails"]["duration"])),
        art: some(text(&s["thumbnails"]["high"]["url"])),
        page_url: Some(format!("https://music.youtube.com/watch?v={id}")),
        availability: Availability::External,
        ..Default::default()
    })
}

#[async_trait]
impl Provider for YouTubeMusic {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        if r.kind != SearchKind::Tracks {
            return Ok(SearchResults::default());
        }
        let key = self.api.credential(INFO.id, "api_key")?;
        let limit = r.limit.min(50).to_string();
        let query = [
            ("part", "id"),
            ("type", "video"),
            ("videoCategoryId", "10"),
            ("maxResults", limit.as_str()),
            ("q", r.text.as_str()),
            ("key", key.as_str()),
        ];
        let found: Value = self.api.json(&format!("{BASE}/search"), &query).await?;
        let ids: Vec<&str> = found["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i["id"]["videoId"].as_str())
            .collect();
        if ids.is_empty() {
            return Ok(SearchResults::default());
        }
        // The search answer has no durations; this second call adds them.
        let ids = ids.join(",");
        let query = [("part", "snippet,contentDetails"), ("id", ids.as_str()), ("key", key.as_str())];
        let videos: Value = self.api.json(&format!("{BASE}/videos"), &query).await?;
        Ok(videos["items"].as_array().into_iter().flatten().filter_map(track).collect::<Vec<_>>().into())
    }

    async fn resolve(&self, _: &Track) -> Result<Locator> {
        Err(Error::NotAllowed("YouTube only allows playback on its own site. Use the link to open it there.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_durations() {
        assert_eq!(duration_ms("PT3M20S"), Some(200_000));
        assert_eq!(duration_ms("PT1H0M1S"), Some(3_601_000));
        assert_eq!(duration_ms("P1D"), None);
    }
}
