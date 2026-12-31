//! YouTube and YouTube Music.
//! <https://developers.google.com/youtube/v3>
//!
//! Songs play in YouTube's own embedded player, which the UI shows. Its rules
//! ask that the player stays visible and complete, advertisements included, so
//! nothing here touches the sound itself, and nothing is downloaded.
//! <https://developers.google.com/youtube/terms/required-minimum-functionality>

use super::http::{Api, some, text, year};
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Availability, Track};
use crate::similar::names::artist_key;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::HashSet;
use url::Url;

const BASE: &str = "https://www.googleapis.com/youtube/v3";
/// Describes a single video, for which YouTube asks no key.
const OEMBED: &str = "https://www.youtube.com/oembed";

pub static INFO: ProviderInfo = ProviderInfo {
    id: "youtube",
    name: "YouTube",
    description: "Plays songs from YouTube and YouTube Music in YouTube's own player, which shows its own ads. Paste a link into the search, or add your own API key to search by name.",
    homepage: "https://music.youtube.com",
    capabilities: Capabilities {
        search: &[SearchKind::Tracks],
        playback: if IN_APP { "embedded" } else { "external" },
        downloads: false,
        discover: false,
        albums: false,
    },
    credentials: &[CredentialField { key: "api_key", label: "API key" }],
    setup_url: Some("https://developers.google.com/youtube/v3/getting-started"),
    // Switching it on is how the user agrees to the terms.
    enabled_by_default: false,
    terms: &[
        ("YouTube Terms of Service", "https://www.youtube.com/t/terms"),
        ("Google Privacy Policy", "https://policies.google.com/privacy"),
    ],
    offline: false,
};

/// An iPhone does not tell YouTube which app is asking, and YouTube refuses to
/// play for strangers. There, songs open in the browser.
const IN_APP: bool = !cfg!(target_os = "ios");

pub struct YouTube {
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

fn is_id(s: &str) -> bool {
    s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The video a link leads to.
fn video_id(link: &str) -> Option<String> {
    let link = link.trim();
    let url = match Url::parse(link) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => url,
        // People also paste "youtu.be/…" without the start.
        _ if !link.contains([' ', ':']) => Url::parse(&format!("https://{link}")).ok()?,
        _ => return None,
    };
    let host = url.host_str()?;
    let mut path = url.path_segments()?;
    let id = match host.strip_prefix("www.").or(host.strip_prefix("m.")).unwrap_or(host) {
        "youtu.be" => path.next()?.to_owned(),
        "youtube.com" | "music.youtube.com" | "youtube-nocookie.com" => match path.next()? {
            "watch" => url.query_pairs().find(|(k, _)| k == "v")?.1.into_owned(),
            "embed" | "shorts" | "live" | "v" => path.next()?.to_owned(),
            _ => return None,
        },
        _ => return None,
    };
    is_id(&id).then_some(id)
}

fn song(id: &str, title: String, channel: &str) -> Track {
    Track {
        provider: INFO.id.into(),
        provider_ref: id.into(),
        title,
        artist: channel.strip_suffix(" - Topic").unwrap_or(channel).to_owned(),
        page_url: Some(format!("https://music.youtube.com/watch?v={id}")),
        availability: if IN_APP { Availability::Embedded } else { Availability::External },
        ..Default::default()
    }
}

fn track(v: &Value) -> Option<Track> {
    let id = v["id"].as_str().filter(|id| is_id(id))?;
    let s = &v["snippet"];
    let mut track = Track {
        year: year(&text(&s["publishedAt"])),
        duration_ms: duration_ms(&text(&v["contentDetails"]["duration"])),
        art: some(text(&s["thumbnails"]["high"]["url"])),
        ..song(id, text(&s["title"]), &text(&s["channelTitle"]))
    };
    // Its owner may only want it watched on YouTube.
    if v["status"]["embeddable"] == false {
        track.availability = Availability::External;
    }
    Some(track)
}

impl YouTube {
    fn key(&self) -> Result<String> {
        self.api.credential(INFO.id, "api_key")
    }

    /// Costs a hundredth of a day's free allowance.
    async fn find(&self, words: &str, limit: usize) -> Result<Vec<Track>> {
        let key = self.key()?;
        let limit = limit.clamp(1, 50).to_string();
        let query = [
            ("part", "id"),
            ("type", "video"),
            ("videoCategoryId", "10"),
            ("videoEmbeddable", "true"),
            ("maxResults", limit.as_str()),
            ("q", words),
            ("key", key.as_str()),
        ];
        let found: Value = self.api.json(&format!("{BASE}/search"), &query).await?;
        let ids: Vec<&str> =
            found["items"].as_array().into_iter().flatten().filter_map(|i| i["id"]["videoId"].as_str()).collect();
        // The search answer has no durations; this second call adds them.
        self.videos(&ids, &key).await
    }

    async fn videos(&self, ids: &[&str], key: &str) -> Result<Vec<Track>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = ids.join(",");
        let query = [("part", "snippet,contentDetails,status"), ("id", ids.as_str()), ("key", key)];
        let videos: Value = self.api.json(&format!("{BASE}/videos"), &query).await?;
        Ok(videos["items"].as_array().into_iter().flatten().filter_map(track).collect())
    }

    /// Looks one video up without a key. `None` means it is gone, private or
    /// not allowed outside YouTube.
    async fn look_up(&self, id: &str) -> Result<Option<Track>> {
        let page = format!("https://www.youtube.com/watch?v={id}");
        let request = self.api.net.get(OEMBED)?.query(&[("url", page.as_str()), ("format", "json")]);
        let response = request.timeout(std::time::Duration::from_secs(15)).send().await?;
        if matches!(response.status().as_u16(), 400 | 401 | 403 | 404) {
            return Ok(None);
        }
        let response = response.error_for_status()?;
        let bytes = crate::net::read_limited(response, 256 * 1024).await?;
        let v: Value = serde_json::from_slice(&bytes)
            .map_err(|_| Error::provider(INFO.name, "the answer could not be understood"))?;
        let art = some(text(&v["thumbnail_url"]));
        Ok(Some(Track { art, ..song(id, text(&v["title"]), &text(&v["author_name"])) }))
    }
}

#[async_trait]
impl Provider for YouTube {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        if r.kind != SearchKind::Tracks {
            return Ok(SearchResults::default());
        }
        Ok(self.find(&r.text, r.limit).await?.into())
    }

    async fn resolve(&self, _: &Track) -> Result<Locator> {
        Err(Error::NotAllowed("YouTube only plays in its own player.".into()))
    }

    fn is_link(&self, text: &str) -> bool {
        video_id(text).is_some()
    }

    async fn open_link(&self, link: &str) -> Result<Track> {
        let id = video_id(link).ok_or_else(|| Error::Invalid("That is not a link to a YouTube video.".into()))?;
        self.look_up(&id).await?.ok_or_else(|| {
            Error::NotAllowed("This video is private, was removed, or may only be watched on YouTube.".into())
        })
    }

    /// YouTube allows thirty; the rest is for days without the app.
    fn keeps_days(&self) -> Option<i64> {
        Some(20)
    }

    async fn describe(&self, ids: &[String]) -> Result<Vec<Track>> {
        if let Ok(key) = self.key() {
            return self.videos(&ids.iter().map(String::as_str).collect::<Vec<_>>(), &key).await;
        }
        let mut found = Vec::new();
        for id in ids {
            found.extend(self.look_up(id).await?);
        }
        Ok(found)
    }

    /// YouTube has no way to ask what goes with a video any more. Songs by the
    /// artists that listeners play alongside come closest.
    async fn similar(&self, r: &SimilarRequest) -> Result<Vec<Suggestion>> {
        // A search is costly, so only for those who are listening here.
        if r.seed.provider != INFO.id || self.key().is_err() {
            return Ok(Vec::new());
        }
        let mut seen = HashSet::from([artist_key(&r.seed.artist)]);
        let mut artists: Vec<&str> =
            r.wishes.iter().map(|w| w.artist.as_str()).filter(|a| seen.insert(artist_key(a))).take(2).collect();
        if artists.is_empty() {
            artists.push(&r.seed.artist);
        }
        let mut found = Vec::new();
        for artist in artists {
            found.extend(ranked(self.find(artist, 12).await?, 0.68, 0.45));
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn iso_durations() {
        assert_eq!(duration_ms("PT3M20S"), Some(200_000));
        assert_eq!(duration_ms("PT1H0M1S"), Some(3_601_000));
        assert_eq!(duration_ms("P1D"), None);
    }

    #[test]
    fn links_are_recognised() {
        for link in [
            "https://www.youtube.com/watch?v=abcdefghi_1&list=x",
            "https://music.youtube.com/watch?list=x&v=abcdefghi_1",
            "youtu.be/abcdefghi_1?t=10",
            " https://m.youtube.com/shorts/abcdefghi_1 ",
            "https://www.youtube.com/embed/abcdefghi_1",
        ] {
            assert_eq!(video_id(link).as_deref(), Some("abcdefghi_1"), "{link}");
        }
        for other in [
            "abcdefghi_1",
            "never gonna",
            "https://youtube.com.example.org/watch?v=abcdefghi_1",
            "https://www.youtube.com/watch?v=\"><script>",
            "https://www.youtube.com/@channel",
            "javascript:youtu.be/abcdefghi_1",
        ] {
            assert_eq!(video_id(other), None, "{other}");
        }
    }

    #[test]
    fn videos_become_songs() {
        let v = |embeddable: bool| {
            track(&json!({
                "id": "abcdefghi_1",
                "snippet": { "title": "Song", "channelTitle": "Band - Topic", "publishedAt": "2020-01-02T00:00:00Z" },
                "contentDetails": { "duration": "PT3M" },
                "status": { "embeddable": embeddable },
            }))
            .unwrap()
        };
        assert_eq!((v(true).artist.as_str(), v(true).duration_ms), ("Band", Some(180_000)));
        assert_eq!(v(true).availability, Availability::Embedded);
        assert_eq!(v(false).availability, Availability::External);
    }
}
