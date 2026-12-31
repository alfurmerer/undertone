//! Music sources and the registry that holds them.

mod apple;
mod audius;
pub(crate) mod http;
mod internet_archive;
mod jamendo;
mod local_library;
mod podcasts;
mod radio;
mod soundcloud;
mod stream_url;
pub mod traits;
mod youtube;

use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::library::{Database, state, tracks};
use crate::model::{STREAM, Track, now_ms};
use crate::net::Net;
use crate::player::StreamResolver;
use crate::system::secrets;
use async_trait::async_trait;
use parking_lot::RwLock;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use traits::{Provider, ProviderInfo};

pub struct Registry {
    providers: Vec<Arc<dyn Provider>>,
    streams: stream_url::StreamUrl,
    /// The user's choices; anything missing uses the provider's default.
    switches: RwLock<HashMap<String, bool>>,
    db: Arc<Database>,
    net: Arc<Net>,
}

/// A provider as shown in Settings.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    #[serde(flatten)]
    pub info: &'static ProviderInfo,
    pub enabled: bool,
    /// All credentials it needs are saved.
    pub configured: bool,
}

impl Registry {
    pub fn new(db: Arc<Database>, net: Arc<Net>) -> Self {
        let api = |info: &'static ProviderInfo| http::Api { net: net.clone(), name: info.name };
        let providers: Vec<Arc<dyn Provider>> = vec![
            Arc::new(local_library::LocalLibrary { db: db.clone() }),
            Arc::new(audius::Audius { api: api(&audius::INFO) }),
            Arc::new(internet_archive::InternetArchive { api: api(&internet_archive::INFO) }),
            Arc::new(jamendo::Jamendo { api: api(&jamendo::INFO) }),
            Arc::new(soundcloud::SoundCloud::new(api(&soundcloud::INFO))),
            Arc::new(apple::Apple { api: api(&apple::INFO) }),
            Arc::new(youtube::YouTube { api: api(&youtube::INFO) }),
            Arc::new(podcasts::Podcasts { api: api(&podcasts::INFO) }),
            Arc::new(radio::Radio { api: api(&radio::INFO) }),
            Arc::new(stream_url::StreamUrl { api: api(&stream_url::INFO) }),
        ];
        Self::with_providers(providers, db, net)
    }

    /// A registry with a chosen set of sources.
    pub fn with_providers(providers: Vec<Arc<dyn Provider>>, db: Arc<Database>, net: Arc<Net>) -> Self {
        let switches = state::provider_switches(&db).unwrap_or_default();
        let streams = stream_url::StreamUrl {
            api: http::Api { net: net.clone(), name: stream_url::INFO.name },
        };
        Self { providers, streams, switches: RwLock::new(switches), db, net }
    }

    pub fn get(&self, id: &str) -> Result<Arc<dyn Provider>> {
        self.providers
            .iter()
            .find(|p| p.info().id == id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("The source \"{id}\"")))
    }

    fn is_enabled(&self, info: &ProviderInfo) -> bool {
        self.switches.read().get(info.id).copied().unwrap_or(info.enabled_by_default)
    }

    /// Providers that can answer right now: switched on, set up, and allowed
    /// by local-only mode.
    pub fn active(&self) -> Vec<Arc<dyn Provider>> {
        let local_only = self.net.is_local_only();
        self.providers
            .iter()
            .filter(|p| {
                let info = p.info();
                self.is_enabled(info) && (info.offline || !local_only) && is_configured(info)
            })
            .cloned()
            .collect()
    }

    pub fn statuses(&self) -> Vec<ProviderStatus> {
        self.providers
            .iter()
            .map(|p| ProviderStatus {
                info: p.info(),
                enabled: self.is_enabled(p.info()),
                configured: is_configured(p.info()),
            })
            .collect()
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        self.get(id)?;
        state::set_provider_enabled(&self.db, id, enabled)?;
        self.switches.write().insert(id.to_owned(), enabled);
        Ok(())
    }

    pub fn set_credential(&self, id: &str, field: &str, value: &str) -> Result<()> {
        let provider = self.get(id)?;
        if !provider.info().credentials.iter().any(|c| c.key == field) {
            return Err(Error::Invalid(format!("{} has no setting called \"{field}\".", provider.info().name)));
        }
        secrets::set(id, field, value)
    }

    /// The source whose link this is, if it is one.
    pub fn for_link(&self, text: &str) -> Option<Result<Arc<dyn Provider>>> {
        let provider = self.providers.iter().find(|p| p.info().id != STREAM && p.is_link(text))?;
        Some(self.may_use(provider.info()).map(|()| provider.clone()))
    }

    /// Whether a source may be contacted at all, with or without a key.
    fn may_use(&self, info: &ProviderInfo) -> Result<()> {
        if !info.offline {
            self.net.check_online()?;
        }
        if !self.is_enabled(info) {
            return Err(Error::NotAllowed(format!("Turn on {} in Settings, under Sources, to play this.", info.name)));
        }
        Ok(())
    }

    /// Asks again about stored songs of sources that only allow keeping what
    /// they say for a while.
    pub async fn refresh_stored(&self) -> Result<()> {
        for provider in &self.providers {
            let info = provider.info();
            let Some(days) = provider.keeps_days() else { continue };
            let key = format!("refreshed.{}", info.id);
            let last: i64 = state::get(&self.db, &key).unwrap_or(0);
            if now_ms() - last < days * 86_400_000 || self.may_use(info).is_err() {
                continue;
            }
            let refs = tracks::refs_of(&self.db, info.id)?;
            for some in refs.chunks(50) {
                let found = provider.describe(some).await?;
                self.db.write(|tx| {
                    for id in some {
                        match found.iter().find(|t| t.provider_ref == *id) {
                            Some(track) => drop(tracks::upsert_online(tx, track)?),
                            None => tracks::forget_online(tx, info.id, id)?,
                        }
                    }
                    Ok(())
                })?;
            }
            state::set(&self.db, &key, &now_ms())?;
        }
        Ok(())
    }

    pub async fn probe_stream(&self, address: &str, name: &str) -> Result<Track> {
        if let Some(provider) = self.for_link(address) {
            return provider?.open_link(address).await;
        }
        self.streams.probe(address, name).await
    }
}

fn is_configured(info: &ProviderInfo) -> bool {
    info.credentials.iter().all(|c| secrets::get(info.id, c.key).is_some())
}

#[async_trait]
impl StreamResolver for Registry {
    async fn resolve(&self, track: &Track) -> Result<Locator> {
        if !track.availability.is_playable() {
            return Err(Error::NotAllowed(match &track.page_url {
                Some(_) => "It only plays on the provider's own site.".into(),
                None => "It is no longer available.".into(),
            }));
        }
        let locator = self.get(&track.provider)?.resolve(track).await?;
        // Only an address the user typed may lead into their own network.
        if track.provider != STREAM
            && let Locator::Http { url, .. } | Locator::Hls { url, .. } | Locator::Live { url } = &locator
        {
            self.net.check_public(url)?;
        }
        Ok(locator)
    }

    fn may_embed(&self, track: &Track) -> Result<()> {
        self.may_use(self.get(&track.provider)?.info())
    }
}
