use super::AppState;
use crate::error::{Error, Result, blocking};
use crate::library::history;
use crate::model::{Collection, Track};
use crate::providers::ProviderStatus;
use crate::providers::traits::{CollectionDetail, DownloadOption, Shelf};
use crate::recommend::Row;
use crate::search::{Answer, Query};
use tauri::command;
use tauri::ipc::Channel;

/// Sends each source's answer as soon as it arrives.
#[command]
pub async fn search(app: AppState<'_>, query: Query, answers: Channel<Answer>) -> Result<()> {
    app.search
        .search(query, move |answer| {
            let _ = answers.send(answer);
        })
        .await
}

#[command]
pub async fn discover(app: AppState<'_>, shelves: Channel<Vec<Shelf>>) -> Result<()> {
    app.search
        .discover(move |found| {
            let _ = shelves.send(found);
        })
        .await
}

/// Rows of albums by genre. `day` is today on the user's calendar, counted
/// from 1970, `count` the most rows wanted; `again` names one row to choose
/// afresh.
#[command]
pub async fn recommended(app: AppState<'_>, day: i64, count: usize, again: Option<String>, rows: Channel<Row>) -> Result<()> {
    app.recommender
        .rows(day, count, again.as_deref(), move |row| {
            let _ = rows.send(row);
        })
        .await
}

#[command]
pub async fn open_collection(app: AppState<'_>, collection: Collection) -> Result<CollectionDetail> {
    app.search.collection(&collection).await
}

#[command(async)]
pub fn remember_search(app: AppState, text: String) -> Result<()> {
    if app.settings.get().privacy.save_search_history {
        app.search.remember(&text)?;
    }
    Ok(())
}

#[command(async)]
pub fn search_history(app: AppState) -> Result<Vec<String>> {
    history::searches(&app.db, 12)
}

#[command(async)]
pub fn source_list(app: AppState) -> Vec<ProviderStatus> {
    app.registry.statuses()
}

#[command(async)]
pub fn source_enable(app: AppState, id: String, enabled: bool) -> Result<()> {
    app.registry.set_enabled(&id, enabled)?;
    if !enabled {
        app.player.close_embed(Some(&id));
    }
    app.search.clear();
    Ok(())
}

/// Saves a credential in the Windows Credential Manager. An empty value
/// removes it. There is no command that reads one back.
#[command(async)]
pub fn source_credential(app: AppState, id: String, field: String, value: String) -> Result<()> {
    app.registry.set_credential(&id, &field, value.trim())?;
    app.search.clear();
    Ok(())
}

#[command]
pub async fn download_options(app: AppState<'_>, track: Track) -> Result<Vec<DownloadOption>> {
    app.registry.get(&track.provider)?.downloads(&track).await
}

/// Checks a stream address and saves it to the library.
#[command]
pub async fn add_stream(app: AppState<'_>, address: String, name: String) -> Result<Track> {
    let mut track = app.registry.probe_stream(&address, &name).await?;
    let db = app.db.clone();
    let track = blocking(move || {
        track.in_library = true;
        let id = db.write(|tx| crate::library::tracks::upsert_online(tx, &track))?;
        crate::library::tracks::get(&db, id)?.ok_or_else(|| Error::Internal("the stream was not saved".into()))
    })
    .await?;
    app.library_changed();
    Ok(track)
}

/// Opens a page in the user's browser.
#[command(async)]
pub fn open_page(app: AppState, url: String) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;
    let web = url::Url::parse(&url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
    if !web {
        return Err(Error::Invalid("That is not a web address.".into()));
    }
    app.handle.opener().open_url(url, None::<&str>).map_err(|e| Error::Internal(e.to_string()))
}
