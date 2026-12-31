//! The contract between Undertone and a music source.
//!
//! To add a source, implement [`Provider`] in a new file and list it in
//! `Registry::new`. Search, playback, downloads and the UI pick it up from
//! there; the playback engine never needs to change.

use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Collection, Track};
pub use crate::recommend::Genre;
pub use crate::similar::names::Named;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// A value the user must obtain from the provider before it works.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct CredentialField {
    pub key: &'static str,
    pub label: &'static str,
}

/// How far a provider lets its music be used. Shown to the user as is.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub search: &'static [SearchKind],
    /// "full", "preview", "embedded" or "external".
    pub playback: &'static str,
    pub downloads: bool,
    pub discover: bool,
    /// Lists albums by genre, for the Recommended page.
    pub albums: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub homepage: &'static str,
    pub capabilities: Capabilities,
    pub credentials: &'static [CredentialField],
    /// Where to register for credentials.
    pub setup_url: Option<&'static str>,
    pub enabled_by_default: bool,
    /// Pages of the provider's that using it means agreeing to.
    pub terms: &'static [(&'static str, &'static str)],
    /// Works without the internet.
    pub offline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SearchKind {
    #[default]
    Tracks,
    Albums,
    Artists,
    Playlists,
    Genres,
    Podcasts,
    Stations,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SearchRequest {
    pub text: String,
    pub kind: SearchKind,
    pub limit: usize,
}

/// Tracks for track-like searches, collections for the rest.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub collections: Vec<Collection>,
}

impl From<Vec<Track>> for SearchResults {
    fn from(tracks: Vec<Track>) -> Self {
        Self { tracks, ..Default::default() }
    }
}

impl From<Vec<Collection>> for SearchResults {
    fn from(collections: Vec<Collection>) -> Self {
        Self { collections, ..Default::default() }
    }
}

/// The contents of an album, artist, playlist or podcast.
#[derive(Debug, Clone, Serialize)]
pub struct CollectionDetail {
    pub collection: Collection,
    pub description: String,
    pub tracks: Vec<Track>,
    /// For example the albums of an artist.
    pub related: Vec<Collection>,
}

/// Asks for songs to play after `seed`.
#[derive(Debug, Clone)]
pub struct SimilarRequest {
    pub seed: Track,
    /// What listeners play alongside it, best first. Often empty.
    pub wishes: Vec<Named>,
    pub limit: usize,
}

#[derive(Debug, Clone)]
pub struct Suggestion {
    pub track: Track,
    /// From 0 to 1, comparable between sources: above 0.7 somebody related
    /// these two songs, below 0.6 they only share an artist or genre.
    pub closeness: f32,
}

/// Turns a list that is sorted by relevance into suggestions.
pub fn ranked(tracks: impl IntoIterator<Item = Track>, best: f32, worst: f32) -> Vec<Suggestion> {
    let tracks: Vec<Track> = tracks.into_iter().collect();
    let step = (best - worst) / tracks.len().max(1) as f32;
    tracks.into_iter().enumerate().map(|(i, track)| Suggestion { track, closeness: best - step * i as f32 }).collect()
}

/// One row of the Discover page.
#[derive(Debug, Clone, Serialize)]
pub struct Shelf {
    pub title: String,
    pub provider: String,
    pub tracks: Vec<Track>,
    pub collections: Vec<Collection>,
}

/// One file the provider allows the user to keep.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOption {
    pub id: String,
    /// Format name such as "FLAC". Always what the provider says it sends,
    /// never a guess at higher quality.
    pub format: String,
    pub extension: String,
    pub lossless: bool,
    pub bitrate_kbps: Option<u32>,
    pub size: Option<u64>,
    #[serde(skip)]
    pub url: String,
}

#[async_trait]
pub trait Provider: Send + Sync {
    fn info(&self) -> &'static ProviderInfo;

    async fn search(&self, request: &SearchRequest) -> Result<SearchResults>;

    /// Finds the address of a track's audio.
    async fn resolve(&self, track: &Track) -> Result<Locator>;

    /// Whether a text is a link to one of its songs.
    fn is_link(&self, _text: &str) -> bool {
        false
    }

    /// The song behind such a link. Works without credentials.
    async fn open_link(&self, _link: &str) -> Result<Track> {
        Err(self.unsupported("opening links"))
    }

    /// How many days its descriptions of songs may be kept before they have to
    /// be asked for again.
    fn keeps_days(&self) -> Option<i64> {
        None
    }

    /// Describes songs again by their ids. Those that are gone are left out.
    async fn describe(&self, _ids: &[String]) -> Result<Vec<Track>> {
        Err(self.unsupported("describing songs"))
    }

    async fn collection(&self, _collection: &Collection) -> Result<CollectionDetail> {
        Err(self.unsupported("opening collections"))
    }

    /// Files the provider permits downloading; an error explains why not.
    async fn downloads(&self, _track: &Track) -> Result<Vec<DownloadOption>> {
        Err(Error::NotAllowed(format!("{} does not allow downloads.", self.info().name)))
    }

    async fn discover(&self) -> Result<Vec<Shelf>> {
        Ok(Vec::new())
    }

    /// Albums worth hearing in a genre, or in any. The more there are, the
    /// longer it takes until the Recommended page repeats itself.
    async fn albums(&self, _genre: Option<&Genre>) -> Result<Vec<Collection>> {
        Ok(Vec::new())
    }

    /// Whether the source itself can tell which of its songs go together. If
    /// not, listeners are asked, and their answer is passed to [`similar`].
    ///
    /// [`similar`]: Provider::similar
    fn knows_similar(&self) -> bool {
        false
    }

    /// Songs that go well after another one from this source.
    async fn similar(&self, _request: &SimilarRequest) -> Result<Vec<Suggestion>> {
        Ok(Vec::new())
    }

    fn unsupported(&self, what: &str) -> Error {
        Error::provider(self.info().name, format!("{what} is not supported"))
    }
}
