//! Domain types shared by the library, providers, player and UI.

use serde::{Deserialize, Serialize};

/// Provider id of files on this computer.
pub const LOCAL: &str = "local";
/// Provider id of stream addresses the user typed in.
pub const STREAM: &str = "stream";

/// What pressing play on a track will do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Availability {
    /// The whole recording plays here.
    #[default]
    Full,
    /// The source only offers a short excerpt.
    Preview,
    /// An endless stream such as a radio station.
    Live,
    /// Plays here, but only in the source's own player, which has to be seen.
    Embedded,
    /// Only plays on the provider's own site.
    External,
    Unavailable,
}

impl Availability {
    pub fn as_str(self) -> &'static str {
        match self {
            Availability::Full => "full",
            Availability::Preview => "preview",
            Availability::Live => "live",
            Availability::Embedded => "embedded",
            Availability::External => "external",
            Availability::Unavailable => "unavailable",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "preview" => Availability::Preview,
            "live" => Availability::Live,
            "embedded" => Availability::Embedded,
            "external" => Availability::External,
            "unavailable" => Availability::Unavailable,
            _ => Availability::Full,
        }
    }

    pub fn is_playable(self) -> bool {
        !matches!(self, Availability::External | Availability::Unavailable)
    }
}

/// A song, episode or station from any source.
///
/// `(provider, provider_ref)` identifies it everywhere; `id` is set once it
/// has a row in the local database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Track {
    pub id: Option<i64>,
    pub provider: String,
    /// The file path for local tracks, the service's own id otherwise.
    pub provider_ref: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub artist_id: Option<i64>,
    pub album_id: Option<i64>,
    pub genre: String,
    pub year: Option<i32>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub duration_ms: Option<i64>,
    pub codec: String,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u32>,
    pub channels: Option<u32>,
    /// A key into the artwork cache, or an `https://` address.
    pub art: Option<String>,
    /// The track's page at its provider.
    pub page_url: Option<String>,
    pub availability: Availability,
    /// True only when the provider says this recording may be downloaded.
    pub downloadable: bool,
    pub license: Option<String>,
    pub favorite: bool,
    pub in_library: bool,
    pub play_count: i64,
    pub last_played_at: Option<i64>,
    pub added_at: Option<i64>,
}

/// Loudness data read from tags, in decibels and linear peak.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ReplayGain {
    pub track_gain: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain: Option<f32>,
    pub album_peak: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum CollectionKind {
    Album,
    Artist,
    Playlist,
    Podcast,
}

/// An album, artist, playlist or podcast at an online source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub provider: String,
    pub provider_ref: String,
    pub kind: CollectionKind,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub art: Option<String>,
    #[serde(default)]
    pub page_url: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub track_count: Option<u32>,
    #[serde(default)]
    pub genre: String,
}

/// One slice of a longer list, plus the length of the whole.
#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
