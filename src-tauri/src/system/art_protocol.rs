//! Serves covers to the UI as `http://art.localhost/<key>?s=m`, and web
//! covers as `/remote?u=<address>&s=m`. Web pictures are shrunk and cached
//! first, so a page of large covers stays cheap to show.

use crate::app::App;
use crate::error::{Error, Result, blocking};
use crate::library::artwork::{ArtworkCache, Size};
use crate::net::read_limited;
use std::sync::Arc;
use tauri::http::{Request, Response, StatusCode, header};
use url::Url;

const MAX_PICTURE: usize = 20 * 1024 * 1024;

pub async fn serve(app: Arc<App>, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    match picture(&app, &request.uri().to_string()).await {
        Ok(bytes) => Response::builder()
            .header(header::CONTENT_TYPE, "image/jpeg")
            // A key always names the same picture.
            .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .body(bytes),
        Err(e) => {
            tracing::debug!("artwork: {e}");
            Response::builder()
                .status(StatusCode::NOT_FOUND)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .body(Vec::new())
        }
    }
    .unwrap_or_default()
}

async fn picture(app: &App, uri: &str) -> Result<Vec<u8>> {
    let missing = || Error::NotFound("That cover".into());
    let url = Url::parse(uri).map_err(|_| missing())?;
    let query = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    let size = Size::parse(query("s").as_deref().unwrap_or("m"));
    let key = match url.path().trim_start_matches('/') {
        "remote" => ensure_cached(app, &query("u").ok_or_else(missing)?).await?,
        key => key.to_owned(),
    };
    let path = app.artwork.path(&key, size).ok_or_else(missing)?;
    Ok(tokio::fs::read(path).await?)
}

/// The cache key for a cover value, fetching it first if it is on the web.
pub async fn ensure_cached(app: &App, art: &str) -> Result<String> {
    if !art.starts_with("https://") {
        return Ok(art.to_owned());
    }
    let key = ArtworkCache::remote_key(art);
    let done = app.artwork.path(&key, Size::Small).is_some_and(|p| p.exists());
    if !done {
        // A long result list must not open dozens of connections.
        let _permit = app.fetching.acquire().await.map_err(|e| Error::Internal(e.to_string()))?;
        let response = app.net.get_public(art)?.send().await?.error_for_status()?;
        let bytes = read_limited(response, MAX_PICTURE).await?;
        let (artwork, key) = (app.artwork.clone(), key.clone());
        blocking(move || artwork.store_as(&key, &bytes)).await?;
    }
    Ok(key)
}
