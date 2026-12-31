//! The iTunes catalogue: nearly every commercial release, with 30-second
//! previews meant for exactly this use.
//! <https://performance-partners.apple.com/search-api>

use super::http::{Api, some, text, year};
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Availability, Collection, CollectionKind, Track};
use crate::similar::names::{artist_key, genre_likeness, genre_parts, is_original, title_key};
use async_trait::async_trait;
use futures_util::{StreamExt, stream};
use serde_json::Value;

pub static INFO: ProviderInfo = ProviderInfo {
    id: "itunes",
    name: "iTunes previews",
    description: "The big commercial catalogue as 30-second previews, with a link to the full song.",
    homepage: "https://music.apple.com",
    capabilities: Capabilities {
        search: &[SearchKind::Tracks, SearchKind::Albums, SearchKind::Artists],
        playback: "preview",
        downloads: false,
        discover: false,
        albums: true,
    },
    credentials: &[],
    setup_url: None,
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

pub struct Apple {
    pub api: Api,
}

/// Cover addresses contain their size, and other sizes can be asked for.
pub fn larger_art(v: &Value) -> Option<String> {
    v["artworkUrl100"].as_str().map(|u| u.replace("100x100bb", "600x600bb"))
}

fn track(v: &Value) -> Option<Track> {
    if v["wrapperType"] != "track" || v["kind"] != "song" {
        return None;
    }
    let preview = some(text(&v["previewUrl"]));
    Some(Track {
        provider: INFO.id.into(),
        provider_ref: preview.clone().unwrap_or_else(|| text(&v["trackId"])),
        title: text(&v["trackName"]),
        artist: text(&v["artistName"]),
        album: text(&v["collectionName"]),
        genre: text(&v["primaryGenreName"]),
        year: year(&text(&v["releaseDate"])),
        track_no: v["trackNumber"].as_u64().map(|n| n as u32),
        disc_no: v["discNumber"].as_u64().map(|n| n as u32),
        duration_ms: v["trackTimeMillis"].as_i64(),
        codec: "AAC".into(),
        bitrate_kbps: Some(256),
        art: larger_art(v),
        page_url: some(text(&v["trackViewUrl"])),
        availability: if preview.is_some() { Availability::Preview } else { Availability::External },
        ..Default::default()
    })
}

fn collection(v: &Value) -> Option<Collection> {
    let (id, kind, title, subtitle, page) = match v["wrapperType"].as_str()? {
        "collection" => (
            &v["collectionId"],
            CollectionKind::Album,
            text(&v["collectionName"]),
            text(&v["artistName"]),
            &v["collectionViewUrl"],
        ),
        "artist" => (
            &v["artistId"],
            CollectionKind::Artist,
            text(&v["artistName"]),
            text(&v["primaryGenreName"]),
            &v["artistLinkUrl"],
        ),
        _ => return None,
    };
    Some(Collection {
        provider: INFO.id.into(),
        provider_ref: some(text(id))?,
        kind,
        title,
        subtitle,
        art: larger_art(v),
        page_url: some(text(page)),
        year: year(&text(&v["releaseDate"])),
        track_count: v["trackCount"].as_u64().map(|n| n as u32),
        genre: text(&v["primaryGenreName"]),
    })
}

impl Apple {
    async fn results(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<Value>> {
        let answer: Value = self.api.json(&format!("https://itunes.apple.com/{path}"), query).await?;
        Ok(answer["results"].as_array().cloned().unwrap_or_default())
    }
}

/// Apple's numbers for the genres on the Recommended page.
fn genre_number(genre: &Genre) -> Option<u32> {
    Some(match genre.id {
        "pop" => 14,
        "hiphop" => 18,
        "electronic" => 7,
        "rock" => 21,
        "alternative" => 20,
        "rnb" => 15,
        "dance" => 17,
        "jazz" => 11,
        "classical" => 5,
        "metal" => 1153,
        "folk" => 10,
        "country" => 6,
        "blues" => 2,
        "latin" => 12,
        "reggae" => 24,
        "soundtrack" => 16,
        "world" => 19,
        "kpop" => 51,
        _ => return None,
    })
}

/// An entry of Apple's album charts, which come as a news feed.
fn charted(v: &Value) -> Option<Collection> {
    let label = |key: &str| text(&v[key]["label"]);
    let cover = v["im:image"].as_array()?.last().map(|i| text(&i["label"])).unwrap_or_default();
    let cover = cover.rsplit_once('/').map(|(address, _)| format!("{address}/600x600bb.jpg"));
    Some(Collection {
        provider: INFO.id.into(),
        provider_ref: some(text(&v["id"]["attributes"]["im:id"]))?,
        kind: CollectionKind::Album,
        title: some(label("im:name"))?,
        subtitle: label("im:artist"),
        art: cover.filter(|u| u.starts_with("https://")),
        page_url: some(label("id")),
        year: year(&label("im:releaseDate")),
        track_count: label("im:itemCount").parse().ok(),
        genre: text(&v["category"]["attributes"]["label"]),
    })
}

impl Apple {
    async fn chart(&self, country: &str, genre: Option<u32>) -> Result<Vec<Collection>> {
        let genre = genre.map(|n| format!("/genre={n}")).unwrap_or_default();
        let address = format!("https://itunes.apple.com/{country}/rss/topalbums/limit=100{genre}/json");
        let answer: Value = self.api.json(&address, &[]).await?;
        // One entry comes as itself, several as a list.
        Ok(match &answer["feed"]["entry"] {
            Value::Array(entries) => entries.iter().filter_map(charted).collect(),
            entry => charted(entry).into_iter().collect(),
        })
    }
}

/// Named songs looked up for one batch. Each is a request, and Apple allows
/// about twenty a minute.
const LOOKUPS: usize = 10;

impl Apple {
    async fn songs(&self, query: &[(&str, &str)]) -> Result<Vec<Track>> {
        let mut query = query.to_vec();
        query.extend([("media", "music"), ("entity", "song")]);
        let found = self.results("search", &query).await?;
        Ok(found.iter().filter_map(track).filter(|t| t.availability == Availability::Preview).collect())
    }

    /// The song somebody named, or one by the artist if only that is known.
    async fn named(&self, wish: &Named) -> Result<Option<Track>> {
        let by_artist = |t: &Track| artist_key(&t.artist) == artist_key(&wish.artist);
        if wish.title.is_empty() {
            let found = self.songs(&[("term", &wish.artist), ("attribute", "artistTerm"), ("limit", "8")]).await?;
            return Ok(fastrand::choice(found.into_iter().filter(by_artist).collect::<Vec<_>>()));
        }
        let term = format!("{} {}", wish.title, wish.artist);
        let found = self.songs(&[("term", &term), ("limit", "5")]).await?;
        // The released version over "(Demo)" or "(Radio Edit)".
        let same = |t: &Track| by_artist(t) && title_key(&t.title) == title_key(&wish.title);
        Ok(found.into_iter().filter(same).min_by_key(|t| (!is_original(&t.title), t.title.chars().count())))
    }
}

#[async_trait]
impl Provider for Apple {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        let entity = match r.kind {
            SearchKind::Tracks => "song",
            SearchKind::Albums => "album",
            SearchKind::Artists => "musicArtist",
            _ => return Ok(SearchResults::default()),
        };
        let limit = r.limit.to_string();
        let query = [("term", r.text.as_str()), ("media", "music"), ("entity", entity), ("limit", limit.as_str())];
        let found = self.results("search", &query).await?;
        Ok(SearchResults {
            tracks: found.iter().filter_map(track).collect(),
            collections: found.iter().filter_map(collection).collect(),
        })
    }

    async fn resolve(&self, t: &Track) -> Result<Locator> {
        if !t.provider_ref.starts_with("https://") {
            return Err(Error::provider(INFO.name, "this song has no preview"));
        }
        Ok(Locator::Http { url: t.provider_ref.clone(), headers: Vec::new() })
    }

    async fn albums(&self, genre: Option<&Genre>) -> Result<Vec<Collection>> {
        let number = genre.map(genre_number);
        if number == Some(None) {
            return Ok(Vec::new());
        }
        let mut found = self.chart("us", number.flatten()).await?;
        if found.len() < 48 {
            // Some American charts are short; the British ones fill them up.
            found.extend(self.chart("gb", number.flatten()).await.unwrap_or_default());
        }
        Ok(found)
    }

    async fn similar(&self, r: &SimilarRequest) -> Result<Vec<Suggestion>> {
        let wishes: Vec<Named> = r.wishes.iter().take(LOOKUPS).cloned().collect();
        let answers: Vec<Result<Option<Track>>> =
            stream::iter(wishes).map(|wish| async move { self.named(&wish).await }).buffered(4).collect().await;
        let named = answers.into_iter().filter_map(|a| a.inspect_err(|e| tracing::debug!("iTunes: {e}")).ok().flatten());
        let mut out = ranked(named, 1.0, 0.75);
        if out.len() < LOOKUPS / 2 {
            // Nobody knows the song, so its artist and genre have to do.
            let artist = [("term", r.seed.artist.as_str()), ("attribute", "artistTerm"), ("limit", "25")];
            let by_artist = |t: &Track| artist_key(&t.artist) == artist_key(&r.seed.artist);
            out.extend(ranked(self.songs(&artist).await?.into_iter().filter(by_artist), 0.6, 0.5));
            if let Some(genre) = genre_parts(&r.seed.genre).first() {
                let mut alike = self.songs(&[("term", genre), ("attribute", "genreIndex"), ("limit", "200")]).await?;
                alike.retain(|t| genre_likeness(&t.genre, &r.seed.genre) >= 0.5);
                fastrand::shuffle(&mut alike);
                out.extend(ranked(alike.into_iter().take(r.limit), 0.55, 0.4));
            }
        }
        Ok(out)
    }

    async fn collection(&self, c: &Collection) -> Result<CollectionDetail> {
        let id = c.provider_ref.as_str();
        let songs = self.results("lookup", &[("id", id), ("entity", "song"), ("limit", "100")]).await?;
        let related = if c.kind == CollectionKind::Artist {
            self.results("lookup", &[("id", id), ("entity", "album"), ("limit", "30")])
                .await?
                .iter()
                .filter(|v| v["wrapperType"] == "collection")
                .filter_map(collection)
                .collect()
        } else {
            Vec::new()
        };
        Ok(CollectionDetail {
            collection: c.clone(),
            description: String::new(),
            tracks: songs.iter().filter_map(track).collect(),
            related,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn chart_entries_become_albums() {
        let entry = json!({
            "im:name": { "label": "Boston" }, "im:artist": { "label": "Boston" }, "im:itemCount": { "label": "8" },
            "im:image": [{ "label": "https://x/y.jpg/55x55bb.png" }, { "label": "https://x/y.jpg/170x170bb.png" }],
            "id": { "label": "https://music.apple.com/a", "attributes": { "im:id": "913902091" } },
            "category": { "attributes": { "label": "Rock" } }, "im:releaseDate": { "label": "1976-08-25T00:00:00-07:00" }
        });
        let c = charted(&entry).unwrap();
        assert_eq!((c.provider_ref.as_str(), c.year, c.track_count), ("913902091", Some(1976), Some(8)));
        assert_eq!(c.art.as_deref(), Some("https://x/y.jpg/600x600bb.jpg"));
        assert!(charted(&json!({})).is_none());
    }
}
