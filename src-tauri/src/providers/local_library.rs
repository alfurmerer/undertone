//! The user's own files, so one search covers everything.

use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Result, blocking};
use crate::library::albums::AlbumSort;
use crate::library::tracks::{Sort, TrackQuery};
use crate::library::{Database, albums, artists, playlists, related, tracks};
use crate::model::{Collection, CollectionKind, LOCAL, Track};
use async_trait::async_trait;
use std::sync::Arc;

pub static INFO: ProviderInfo = ProviderInfo {
    id: LOCAL,
    name: "Your library",
    description: "Music files on this device.",
    homepage: "",
    capabilities: Capabilities {
        search: &[SearchKind::Tracks, SearchKind::Albums, SearchKind::Artists, SearchKind::Playlists, SearchKind::Genres],
        playback: "full",
        downloads: false,
        discover: false,
        albums: false,
    },
    credentials: &[],
    setup_url: None,
    enabled_by_default: true,
    terms: &[],
    offline: true,
};

pub struct LocalLibrary {
    pub db: Arc<Database>,
}

fn collection(kind: CollectionKind, id: i64, title: String, subtitle: String, art: Option<String>) -> Collection {
    Collection {
        provider: LOCAL.into(),
        provider_ref: id.to_string(),
        kind,
        title,
        subtitle,
        art,
        page_url: None,
        year: None,
        track_count: None,
        genre: String::new(),
    }
}

#[async_trait]
impl Provider for LocalLibrary {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        let (db, r) = (self.db.clone(), r.clone());
        blocking(move || {
            let limit = r.limit as i64;
            Ok(match r.kind {
                SearchKind::Tracks => {
                    let q = TrackQuery { search: r.text, limit, ..Default::default() };
                    tracks::list(&db, &q)?.items.into()
                }
                SearchKind::Genres => {
                    let q = TrackQuery { genre: Some(r.text), sort: Sort::Plays, descending: true, limit, ..Default::default() };
                    tracks::list(&db, &q)?.items.into()
                }
                SearchKind::Albums => albums::list(&db, &r.text, None, AlbumSort::Title, 0, limit)?
                    .items
                    .into_iter()
                    .map(|a| Collection {
                        year: a.year,
                        track_count: Some(a.track_count as u32),
                        ..collection(CollectionKind::Album, a.id, a.title, a.artist, a.art)
                    })
                    .collect::<Vec<_>>()
                    .into(),
                SearchKind::Artists => artists::list(&db, &r.text, 0, limit)?
                    .items
                    .into_iter()
                    .map(|a| collection(CollectionKind::Artist, a.id, a.name, String::new(), a.art))
                    .collect::<Vec<_>>()
                    .into(),
                SearchKind::Playlists => {
                    let wanted = r.text.to_lowercase();
                    playlists::list(&db)?
                        .into_iter()
                        .filter(|p| p.name.to_lowercase().contains(&wanted))
                        .map(|p| collection(CollectionKind::Playlist, p.id, p.name, String::new(), p.covers.into_iter().next()))
                        .collect::<Vec<_>>()
                        .into()
                }
                _ => SearchResults::default(),
            })
        })
        .await
    }

    async fn similar(&self, r: &SimilarRequest) -> Result<Vec<Suggestion>> {
        let (db, r) = (self.db.clone(), r.clone());
        blocking(move || {
            let found = related::find(&db, &r.seed, &r.wishes, r.limit)?;
            Ok(found.into_iter().map(|(track, closeness)| Suggestion { track, closeness }).collect())
        })
        .await
    }

    async fn resolve(&self, t: &Track) -> Result<Locator> {
        Ok(Locator::File(t.provider_ref.clone().into()))
    }
}
