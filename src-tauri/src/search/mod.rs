//! One search across every active source.

pub(crate) mod cache;

use crate::error::{Error, Result, blocking};
use crate::library::{Database, history, tracks};
use crate::model::Collection;
use crate::providers::Registry;
use crate::providers::traits::{CollectionDetail, SearchKind, SearchRequest, SearchResults, Shelf};
use cache::Cache;
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const RESULTS_FOR: Duration = Duration::from_secs(10 * 60);
const DISCOVER_FOR: Duration = Duration::from_secs(60 * 60);
const MAX_LIMIT: usize = 50;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub text: String,
    #[serde(default)]
    pub kind: SearchKind,
    /// Empty means every active source.
    #[serde(default)]
    pub providers: Vec<String>,
    pub limit: usize,
}

/// One source's answer. They arrive as each source replies, so a slow one
/// never holds up the rest.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub provider: String,
    pub results: SearchResults,
    pub error: Option<ErrorInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorInfo {
    pub kind: &'static str,
    pub message: String,
}

impl From<&Error> for ErrorInfo {
    fn from(e: &Error) -> Self {
        Self { kind: e.kind(), message: e.to_string() }
    }
}

pub struct SearchEngine {
    registry: Arc<Registry>,
    db: Arc<Database>,
    results: Cache<(&'static str, SearchRequest), SearchResults>,
    details: Cache<String, CollectionDetail>,
    shelves: Cache<&'static str, Vec<Shelf>>,
    /// Counts searches; an older one stops when a newer one starts.
    latest: AtomicU64,
}

impl SearchEngine {
    pub fn new(registry: Arc<Registry>, db: Arc<Database>) -> Self {
        Self {
            registry,
            db,
            results: Cache::new(96, RESULTS_FOR),
            details: Cache::new(32, RESULTS_FOR),
            shelves: Cache::new(16, DISCOVER_FOR),
            latest: AtomicU64::new(0),
        }
    }

    /// Asks every matching source at once and hands over answers as they come.
    pub async fn search(&self, query: Query, mut on_answer: impl FnMut(Answer) + Send) -> Result<()> {
        let ticket = self.latest.fetch_add(1, Ordering::SeqCst) + 1;
        let text = query.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return Ok(());
        }
        let request = SearchRequest { text, kind: query.kind, limit: query.limit.clamp(1, MAX_LIMIT) };
        if let Some(provider) = self.registry.for_link(&request.text) {
            let found = async {
                let provider = provider?;
                let mut tracks = vec![provider.open_link(&request.text).await?];
                let db = self.db.clone();
                blocking(move || tracks::annotate(&db, &mut tracks).map(|()| tracks)).await
            };
            let answer = match found.await {
                Ok(tracks) => Answer { provider: tracks[0].provider.clone(), results: tracks.into(), error: None },
                Err(e) => Answer { provider: String::new(), results: SearchResults::default(), error: Some((&e).into()) },
            };
            if self.latest.load(Ordering::SeqCst) == ticket {
                on_answer(answer);
            }
            return Ok(());
        }
        let mut pending: FuturesUnordered<_> = self
            .registry
            .active()
            .into_iter()
            .filter(|p| p.info().capabilities.search.contains(&request.kind))
            .filter(|p| query.providers.is_empty() || query.providers.iter().any(|id| id == p.info().id))
            .map(|provider| {
                let request = request.clone();
                async move {
                    let info = provider.info();
                    // The library changes and is instant, so it is never cached.
                    let key = (info.id, request.clone());
                    if !info.offline
                        && let Some(hit) = self.results.get(&key)
                    {
                        return (info.id, Ok(hit));
                    }
                    let found = provider.search(&request).await;
                    if let (Ok(found), false) = (&found, info.offline) {
                        self.results.put(key, found.clone());
                    }
                    (info.id, found)
                }
            })
            .collect();

        while let Some((id, found)) = pending.next().await {
            if self.latest.load(Ordering::SeqCst) != ticket {
                return Ok(());
            }
            let answer = match found {
                Ok(mut results) => {
                    let db = self.db.clone();
                    let results = blocking(move || {
                        tracks::annotate(&db, &mut results.tracks)?;
                        Ok(results)
                    })
                    .await?;
                    Answer { provider: id.into(), results, error: None }
                }
                Err(e) => {
                    tracing::warn!("search at {id}: {e}");
                    Answer { provider: id.into(), results: SearchResults::default(), error: Some((&e).into()) }
                }
            };
            on_answer(answer);
        }
        Ok(())
    }

    /// Saves a search the user acted on, rather than every keystroke.
    pub fn remember(&self, text: &str) -> Result<()> {
        history::record_search(&self.db, text)
    }

    pub async fn collection(&self, c: &Collection) -> Result<CollectionDetail> {
        let key = format!("{}:{:?}:{}", c.provider, c.kind, c.provider_ref);
        let mut detail = match self.details.get(&key) {
            Some(hit) => hit,
            None => {
                let detail = self.registry.get(&c.provider)?.collection(c).await?;
                self.details.put(key, detail.clone());
                detail
            }
        };
        let db = self.db.clone();
        blocking(move || {
            tracks::annotate(&db, &mut detail.tracks)?;
            Ok(detail)
        })
        .await
    }

    /// Fills the Discover page, one source at a time as they answer.
    pub async fn discover(&self, mut on_shelves: impl FnMut(Vec<Shelf>) + Send) -> Result<()> {
        let mut pending: FuturesUnordered<_> = self
            .registry
            .active()
            .into_iter()
            .filter(|p| p.info().capabilities.discover)
            .map(|p| async move {
                let id = p.info().id;
                if let Some(hit) = self.shelves.get(&id) {
                    return (id, Ok(hit));
                }
                let found = p.discover().await;
                if let Ok(found) = &found {
                    self.shelves.put(id, found.clone());
                }
                (id, found)
            })
            .collect();
        let (mut answered, mut last_error) = (false, None);
        while let Some((id, found)) = pending.next().await {
            match found {
                Ok(mut shelves) => {
                    answered = true;
                    let db = self.db.clone();
                    let shelves = blocking(move || {
                        shelves.retain(|s| !s.tracks.is_empty() || !s.collections.is_empty());
                        for s in &mut shelves {
                            tracks::annotate(&db, &mut s.tracks)?;
                        }
                        Ok(shelves)
                    })
                    .await?;
                    on_shelves(shelves);
                }
                Err(e) => {
                    tracing::warn!("discover at {id}: {e}");
                    last_error = Some(e);
                }
            }
        }
        // One source being down is not worth a message; all of them is.
        match last_error {
            Some(e) if !answered => Err(e),
            _ => Ok(()),
        }
    }

    pub fn clear(&self) {
        self.results.clear();
        self.details.clear();
        self.shelves.clear();
    }
}
