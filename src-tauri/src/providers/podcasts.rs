//! Podcasts, found in Apple's directory and read from their own RSS feeds.

use super::apple::larger_art;
use super::http::{Api, some, text, year};
use super::internet_archive::strip_html;
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::library::playlist_files::resolve_entity;
use crate::net::read_limited;
use crate::model::{Availability, Collection, CollectionKind, Track};
use async_trait::async_trait;
use quick_xml::events::{BytesStart, Event};
use serde_json::Value;

/// Feeds of long-running shows are huge; the newest episodes are enough.
const MAX_EPISODES: usize = 300;
const MAX_FEED_BYTES: usize = 32 * 1024 * 1024;

pub static INFO: ProviderInfo = ProviderInfo {
    id: "podcasts",
    name: "Podcasts",
    description: "Shows from Apple's podcast directory, played and downloaded straight from their publishers.",
    homepage: "https://podcasts.apple.com",
    capabilities: Capabilities {
        search: &[SearchKind::Podcasts],
        playback: "full",
        downloads: true,
        discover: false,
        albums: false,
    },
    credentials: &[],
    setup_url: None,
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

pub struct Podcasts {
    pub api: Api,
}

#[derive(Default)]
struct Feed {
    title: String,
    description: String,
    image: Option<String>,
    episodes: Vec<Track>,
}

fn attribute(e: &BytesStart, name: &str) -> Option<String> {
    let value = e.try_get_attribute(name).ok()??;
    Some(quick_xml::escape::unescape(&value.value).map(|s| s.into_owned()).unwrap_or_default())
}

/// `3725`, `62:05` or `1:02:05`.
fn duration_ms(s: &str) -> Option<i64> {
    s.trim().split(':').try_fold(0i64, |t, p| Some(t * 60 + p.trim().parse::<i64>().ok()?)).filter(|s| *s > 0).map(|s| s * 1000)
}

fn parse_feed(xml: &str) -> Result<Feed> {
    let mut reader = quick_xml::Reader::from_str(xml);
    // Real feeds are often slightly broken; read what can be read.
    reader.config_mut().check_end_names = false;
    let mut feed = Feed::default();
    let mut episode: Option<Track> = None;
    let mut content = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                content.clear();
                match e.name().as_ref() {
                    "item" => {
                        episode = Some(Track {
                            provider: INFO.id.into(),
                            availability: Availability::Full,
                            // A feed enclosure is published to be downloaded.
                            downloadable: true,
                            genre: "Podcast".into(),
                            ..Default::default()
                        });
                    }
                    "enclosure" => {
                        if let (Some(ep), Some(url)) = (&mut episode, attribute(&e, "url")) {
                            let kind = attribute(&e, "type").unwrap_or_default();
                            ep.codec = if kind.contains("mp4") || kind.contains("m4a") { "AAC" } else { "MP3" }.into();
                            ep.provider_ref = url;
                        }
                    }
                    "itunes:image" => {
                        let image = attribute(&e, "href").filter(|u| u.starts_with("https://"));
                        match &mut episode {
                            Some(ep) => ep.art = image,
                            None => feed.image = image,
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => content += &t,
            Ok(Event::CData(t)) => content += &t,
            Ok(Event::GeneralRef(r)) => content += &resolve_entity(&r),
            Ok(Event::End(e)) => {
                let value = content.trim();
                match (e.name().as_ref(), &mut episode) {
                    ("title", Some(ep)) => ep.title = value.into(),
                    ("title", None) if feed.title.is_empty() => feed.title = value.into(),
                    ("description", None) => feed.description = strip_html(value),
                    ("itunes:duration", Some(ep)) => ep.duration_ms = duration_ms(value),
                    ("itunes:episode", Some(ep)) => ep.track_no = value.parse().ok(),
                    ("pubDate", Some(ep)) => {
                        // "Tue, 02 Jan 2024 10:00:00 GMT"
                        ep.year = value.split_whitespace().nth(3).and_then(year);
                    }
                    ("link", Some(ep)) => ep.page_url = some(value.into()).filter(|u| u.starts_with("http")),
                    ("item", _) => {
                        feed.episodes.extend(episode.take().filter(|ep| ep.provider_ref.starts_with("http")));
                        if feed.episodes.len() >= MAX_EPISODES {
                            break;
                        }
                    }
                    _ => {}
                }
                content.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) if feed.episodes.is_empty() => {
                return Err(Error::provider(INFO.name, format!("the feed could not be read: {e}")));
            }
            Err(_) => break,
            _ => {}
        }
    }
    for ep in &mut feed.episodes {
        ep.album = feed.title.clone();
        ep.artist = feed.title.clone();
        ep.art = ep.art.take().or_else(|| feed.image.clone());
    }
    Ok(feed)
}

#[async_trait]
impl Provider for Podcasts {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        if r.kind != SearchKind::Podcasts {
            return Ok(SearchResults::default());
        }
        let limit = r.limit.to_string();
        let query = [("term", r.text.as_str()), ("media", "podcast"), ("limit", limit.as_str())];
        let answer: Value = self.api.json("https://itunes.apple.com/search", &query).await?;
        let shows = answer["results"].as_array().cloned().unwrap_or_default();
        Ok(shows
            .iter()
            .filter_map(|v| {
                Some(Collection {
                    provider: INFO.id.into(),
                    provider_ref: some(text(&v["feedUrl"]))?,
                    kind: CollectionKind::Podcast,
                    title: text(&v["collectionName"]),
                    subtitle: text(&v["artistName"]),
                    art: larger_art(v),
                    page_url: some(text(&v["collectionViewUrl"])),
                    year: None,
                    track_count: v["trackCount"].as_u64().map(|n| n as u32),
                    genre: text(&v["primaryGenreName"]),
                })
            })
            .collect::<Vec<_>>()
            .into())
    }

    async fn resolve(&self, t: &Track) -> Result<Locator> {
        Ok(Locator::Http { url: t.provider_ref.clone(), headers: Vec::new() })
    }

    async fn collection(&self, c: &Collection) -> Result<CollectionDetail> {
        let response = self.api.net.get_public(&c.provider_ref)?.send().await?.error_for_status()?;
        let bytes = read_limited(response, MAX_FEED_BYTES).await?;
        let xml = String::from_utf8_lossy(&bytes).into_owned();
        let feed = tokio::task::spawn_blocking(move || parse_feed(&xml)).await??;
        Ok(CollectionDetail {
            collection: c.clone(),
            description: feed.description,
            tracks: feed.episodes,
            related: Vec::new(),
        })
    }

    async fn downloads(&self, t: &Track) -> Result<Vec<DownloadOption>> {
        let aac = t.codec == "AAC";
        Ok(vec![DownloadOption {
            id: "episode".into(),
            format: t.codec.clone(),
            extension: if aac { "m4a" } else { "mp3" }.into(),
            lossless: false,
            bitrate_kbps: None,
            size: None,
            url: t.provider_ref.clone(),
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feeds_are_read() {
        let feed = parse_feed(
            r#"<?xml version="1.0"?><rss xmlns:itunes="x"><channel><title>Show &amp; Tell</title>
            <description><![CDATA[<p>About</p>]]></description><itunes:image href="https://x/y.jpg"/>
            <item><title><![CDATA[One]]></title><enclosure url="https://x/1.mp3?a=1&amp;b=2" type="audio/mpeg" length="1"/>
            <itunes:duration>1:02:05</itunes:duration><pubDate>Tue, 02 Jan 2024 10:00:00 GMT</pubDate></item>
            <item><title>No audio</title></item></channel></rss>"#,
        )
        .unwrap();
        assert_eq!((feed.title.as_str(), feed.description.as_str()), ("Show & Tell", "About"));
        assert_eq!(feed.episodes.len(), 1);
        let ep = &feed.episodes[0];
        assert_eq!((ep.title.as_str(), ep.provider_ref.as_str()), ("One", "https://x/1.mp3?a=1&b=2"));
        assert_eq!((ep.duration_ms, ep.year, ep.artist.as_str()), (Some(3_725_000), Some(2024), "Show & Tell"));
        assert_eq!(ep.art.as_deref(), Some("https://x/y.jpg"));
    }

    #[test]
    fn durations_come_in_three_shapes() {
        assert_eq!(duration_ms("90"), Some(90_000));
        assert_eq!(duration_ms("01:30"), Some(90_000));
        assert_eq!(duration_ms("soon"), None);
    }
}
