//! Stream addresses the user adds by hand: radio stations, podcasts, or any
//! audio file on the web.

use super::http::Api;
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Availability, STREAM, Track};
use crate::net::{Reach, read_limited};
use async_trait::async_trait;
use reqwest::header;
use url::Url;

pub static INFO: ProviderInfo = ProviderInfo {
    id: STREAM,
    name: "My streams",
    description: "Stream addresses you add yourself.",
    homepage: "",
    capabilities: Capabilities { search: &[], playback: "full", downloads: false, discover: false, albums: false },
    credentials: &[],
    setup_url: None,
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

const MAX_LIST: usize = 1024 * 1024;

pub struct StreamUrl {
    pub api: Api,
}

/// The first address inside a `.pls` or `.m3u` file.
fn first_address(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .map(|l| l.split_once('=').filter(|(k, _)| k.to_ascii_lowercase().starts_with("file")).map_or(l, |(_, v)| v))
        .find(|l| l.starts_with("http://") || l.starts_with("https://"))
        .map(str::to_owned)
}

impl StreamUrl {
    /// Checks that an address leads to audio and describes it, and says whether
    /// it is in the user's own network.
    pub async fn probe(&self, address: &str, name: &str) -> Result<(Track, Reach)> {
        let invalid = || Error::Invalid("That is not a web address. It should start with http:// or https://.".into());
        let mut url = Url::parse(address.trim()).map_err(|_| invalid())?;
        // What was typed decides. A list on the web does not get to point into
        // the user's network.
        let reach = self.api.net.reach_of(&url).await?;
        for _ in 0..3 {
            if !matches!(url.scheme(), "http" | "https") {
                return Err(invalid());
            }
            let response = self.api.net.get_within(reach, url.as_str())?.send().await?.error_for_status()?;
            let kind = response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let is_list = kind.contains("mpegurl") || kind.contains("scpls") || url.path().ends_with(".pls");
            if is_list {
                let text = String::from_utf8_lossy(&read_limited(response, MAX_LIST).await?).into_owned();
                if text.contains("#EXT-X-") {
                    return Err(Error::Invalid("Segmented HLS radio streams are not supported yet.".into()));
                }
                let next = first_address(&text).ok_or_else(|| Error::Invalid("That playlist has no streams in it.".into()))?;
                url = Url::parse(&next).map_err(|_| invalid())?;
                continue;
            }
            if !(kind.starts_with("audio/") || kind == "application/ogg" || kind == "application/octet-stream") {
                return Err(Error::Invalid("That address is not an audio stream.".into()));
            }
            // A known length means a file rather than a broadcast.
            let is_file = response.headers().contains_key(header::CONTENT_LENGTH);
            let station = response.headers().get("icy-name").and_then(|v| v.to_str().ok()).unwrap_or("");
            let title = [name.trim(), station.trim(), url.host_str().unwrap_or("Stream")]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or("Stream")
                .to_owned();
            let track = Track {
                provider: STREAM.into(),
                provider_ref: url.into(),
                title,
                artist: if is_file { "Web audio" } else { "Live stream" }.into(),
                codec: match kind.as_str() {
                    "audio/mpeg" => "MP3",
                    "audio/aac" | "audio/aacp" => "AAC",
                    "audio/flac" => "FLAC",
                    "audio/ogg" | "application/ogg" => "Ogg",
                    _ => "",
                }
                .into(),
                availability: if is_file { Availability::Full } else { Availability::Live },
                ..Default::default()
            };
            return Ok((track, reach));
        }
        Err(Error::Invalid("That address only leads to more playlists.".into()))
    }
}

#[async_trait]
impl Provider for StreamUrl {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, _: &SearchRequest) -> Result<SearchResults> {
        Ok(SearchResults::default())
    }

    async fn resolve(&self, t: &Track) -> Result<Locator> {
        let url = t.provider_ref.clone();
        Ok(match t.availability {
            Availability::Live => Locator::Live { url },
            _ => Locator::Http { url, headers: Vec::new() },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_files_give_up_their_address() {
        assert_eq!(first_address("[playlist]\nFile1=http://a/b\n").as_deref(), Some("http://a/b"));
        assert_eq!(first_address("#EXTM3U\n#EXTINF:-1,X\nhttps://c/d?e=f\n").as_deref(), Some("https://c/d?e=f"));
        assert_eq!(first_address("nothing"), None);
    }
}
