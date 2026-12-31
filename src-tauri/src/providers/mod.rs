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
mod youtube_music;

use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::library::{Database, state};
use crate::model::{STREAM, Track};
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
            Arc::new(youtube_music::YouTubeMusic { api: api(&youtube_music::INFO) }),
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

    pub async fn probe_stream(&self, address: &str, name: &str) -> Result<Track> {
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
}
