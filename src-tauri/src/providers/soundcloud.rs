//! SoundCloud through its official API. Needs a registered app.
//! <https://developers.soundcloud.com/docs/api/guide>
//!
//! Only tracks SoundCloud marks as playable or as previews are offered, and
//! downloads are not: the API grants those per signed-in user.

use super::http::{Api, part, some, text, year};
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Availability, Collection, CollectionKind, Track};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const BASE: &str = "https://api.soundcloud.com";
const TOKEN_URL: &str = "https://secure.soundcloud.com/oauth/token";

pub static INFO: ProviderInfo = ProviderInfo {
    id: "soundcloud",
    name: "SoundCloud",
    description: "Tracks, sets and artists through the official API. Needs your own app credentials.",
    homepage: "https://soundcloud.com",
    capabilities: Capabilities {
        search: &[SearchKind::Tracks, SearchKind::Playlists, SearchKind::Artists, SearchKind::Genres],
        playback: "full",
        downloads: false,
        discover: false,
        albums: false,
    },
    credentials: &[
        CredentialField { key: "client_id", label: "Client ID" },
        CredentialField { key: "client_secret", label: "Client secret" },
    ],
    setup_url: Some("https://developers.soundcloud.com/docs/api/register-app"),
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

struct Token {
    access: String,
    refresh: Option<String>,
    expires: Instant,
    /// Tokens belong to one client id; changing it in Settings drops them.
    client_id: String,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
}

pub struct SoundCloud {
    api: Api,
    token: Mutex<Option<Token>>,
}

impl SoundCloud {
    pub fn new(api: Api) -> Self {
        Self { api, token: Mutex::new(None) }
    }

    /// New tokens are strictly rationed, so one is kept and then refreshed.
    async fn token(&self) -> Result<String> {
        let id = self.api.credential(INFO.id, "client_id")?;
        let secret = self.api.credential(INFO.id, "client_secret")?;
        let mut slot = self.token.lock().await;
        let previous = slot.take().filter(|t| t.client_id == id);
        if let Some(token) = previous.as_ref().filter(|t| t.expires > Instant::now()) {
            let access = token.access.clone();
            *slot = previous;
            return Ok(access);
        }
        let ask = async |form: &[(&str, &str)]| -> Result<TokenAnswer> {
            let request = self.api.net.post(TOKEN_URL)?.basic_auth(&id, Some(&secret)).form(form);
            self.api.send(request).await
        };
        let refresh = previous.and_then(|t| t.refresh);
        let refreshed = match &refresh {
            Some(refresh) => ask(&[("grant_type", "refresh_token"), ("refresh_token", refresh)]).await.ok(),
            None => None,
        };
        let answer = match refreshed {
            Some(answer) => answer,
            None => ask(&[("grant_type", "client_credentials")]).await?,
        };
        let lifetime = answer.expires_in.unwrap_or(3600).saturating_sub(60);
        *slot = Some(Token {
            access: answer.access_token.clone(),
            refresh: answer.refresh_token,
            expires: Instant::now() + Duration::from_secs(lifetime),
            client_id: id,
        });
        Ok(answer.access_token)
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let token = self.token().await?;
        let request = self
            .api
            .net
            .get(&format!("{BASE}{path}"))?
            .query(query)
            .header("Authorization", format!("OAuth {token}"));
        self.api.send(request).await
    }
}

/// Lists arrive bare or wrapped in `{ "collection": [...] }`.
fn items(v: &Value) -> &[Value] {
    v.as_array().or(v["collection"].as_array()).map(Vec::as_slice).unwrap_or_default()
}

fn reference(v: &Value) -> Option<String> {
    some(text(&v["urn"])).or_else(|| some(text(&v["id"])))
}

fn artwork(v: &Value) -> Option<String> {
    let url = some(text(&v["artwork_url"])).or_else(|| some(text(&v["user"]["avatar_url"])))?;
    Some(url.replace("-large.", "-t500x500."))
}

fn track(v: &Value) -> Option<Track> {
    Some(Track {
        provider: INFO.id.into(),
        provider_ref: reference(v)?,
        title: text(&v["title"]),
        artist: some(text(&v["metadata_artist"])).unwrap_or_else(|| text(&v["user"]["username"])),
        genre: text(&v["genre"]),
        year: v["release_year"].as_i64().map(|y| y as i32).or_else(|| year(&text(&v["created_at"]))),
        duration_ms: v["duration"].as_i64(),
        codec: "AAC".into(),
        bitrate_kbps: Some(160),
        art: artwork(v),
        page_url: some(text(&v["permalink_url"])),
        availability: match v["access"].as_str() {
            Some("playable") => Availability::Full,
            Some("preview") => Availability::Preview,
            _ => Availability::External,
        },
        license: some(text(&v["license"])).filter(|l| l.starts_with("cc-")).map(|l| l.replace("cc-", "CC ").to_uppercase()),
        ..Default::default()
    })
}

fn collection(v: &Value, kind: CollectionKind) -> Option<Collection> {
    let is_artist = kind == CollectionKind::Artist;
    Some(Collection {
        provider: INFO.id.into(),
        provider_ref: reference(v)?,
        kind,
        title: text(&v[if is_artist { "username" } else { "title" }]),
        subtitle: if is_artist { text(&v["city"]) } else { text(&v["user"]["username"]) },
        art: if is_artist { some(text(&v["avatar_url"])).map(|u| u.replace("-large.", "-t500x500.")) } else { artwork(v) },
        page_url: some(text(&v["permalink_url"])),
        year: None,
        track_count: v["track_count"].as_u64().map(|n| n as u32),
        genre: text(&v["genre"]),
    })
}

#[async_trait]
impl Provider for SoundCloud {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        let limit = r.limit.to_string();
        let paging = [("limit", limit.as_str()), ("linked_partitioning", "true")];
        let with = |extra: &[(&'static str, &'static str)], field: &'static str| {
            let mut q: Vec<(&str, &str)> = paging.to_vec();
            q.push((field, r.text.as_str()));
            q.extend_from_slice(extra);
            q
        };
        Ok(match r.kind {
            SearchKind::Tracks | SearchKind::Genres => {
                let field = if r.kind == SearchKind::Tracks { "q" } else { "genres" };
                let found = self.get("/tracks", &with(&[("access", "playable,preview")], field)).await?;
                items(&found).iter().filter_map(track).collect::<Vec<_>>().into()
            }
            SearchKind::Playlists => {
                let found = self.get("/playlists", &with(&[("show_tracks", "false")], "q")).await?;
                items(&found).iter().filter_map(|v| collection(v, CollectionKind::Playlist)).collect::<Vec<_>>().into()
            }
            SearchKind::Artists => {
                let found = self.get("/users", &with(&[], "q")).await?;
                items(&found).iter().filter_map(|v| collection(v, CollectionKind::Artist)).collect::<Vec<_>>().into()
            }
            _ => SearchResults::default(),
        })
    }

    async fn resolve(&self, t: &Track) -> Result<Locator> {
        let streams = self.get(&format!("/tracks/{}/streams", part(&t.provider_ref)), &[]).await?;
        for field in ["hls_aac_160_url", "hls_aac_96_url"] {
            if let Some(url) = some(text(&streams[field])) {
                let token = self.token().await?;
                let headers = vec![("Authorization".into(), format!("OAuth {token}"))];
                return Ok(Locator::Hls { url, headers });
            }
        }
        match some(text(&streams["preview_mp3_128_url"])) {
            Some(url) => {
                let token = self.token().await?;
                Ok(Locator::Http { url, headers: vec![("Authorization".into(), format!("OAuth {token}"))] })
            }
            None => Err(Error::provider(INFO.name, "this track cannot be played outside SoundCloud")),
        }
    }

    fn knows_similar(&self) -> bool {
        true
    }

    async fn similar(&self, r: &SimilarRequest) -> Result<Vec<Suggestion>> {
        let limit = r.limit.to_string();
        let query = [("limit", limit.as_str()), ("linked_partitioning", "true"), ("access", "playable,preview")];
        let found = self.get(&format!("/tracks/{}/related", part(&r.seed.provider_ref)), &query).await?;
        Ok(ranked(items(&found).iter().filter_map(track), 0.95, 0.65))
    }

    async fn collection(&self, c: &Collection) -> Result<CollectionDetail> {
        let id = &c.provider_ref;
        let path = match c.kind {
            CollectionKind::Artist => format!("/users/{id}/tracks"),
            _ => format!("/playlists/{id}/tracks"),
        };
        let query = [("limit", "100"), ("linked_partitioning", "true"), ("access", "playable,preview")];
        let found = self.get(&path, &query).await?;
        Ok(CollectionDetail {
            collection: c.clone(),
            description: String::new(),
            tracks: items(&found).iter().filter_map(track).collect(),
            related: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn access_decides_availability() {
        let t = |access: &str| {
            track(&json!({ "urn": "soundcloud:tracks:1", "title": "T", "access": access, "user": { "username": "U" } })).unwrap()
        };
        assert_eq!(t("playable").availability, Availability::Full);
        assert_eq!(t("preview").availability, Availability::Preview);
        assert_eq!(t("blocked").availability, Availability::External);
        assert_eq!(t("playable").provider_ref, "soundcloud:tracks:1");
    }

    #[test]
    fn both_list_shapes_are_read() {
        assert_eq!(items(&json!([1, 2])).len(), 2);
        assert_eq!(items(&json!({ "collection": [1] })).len(), 1);
    }
}
