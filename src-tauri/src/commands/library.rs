use super::{AppState, Tracks};
use crate::downloads::metadata::Match;
use crate::downloads::queue;
use crate::error::{Error, Result, blocking};
use crate::library::albums::{Album, AlbumSort};
use crate::library::artists::Artist;
use crate::library::artwork::{self, Palette};
use crate::library::favorites::{self, FavoriteKind};
use crate::library::history::{self, Stats};
use crate::library::tags::{self, CoverEdit, TagEdit};
use crate::library::tracks::{self, TrackQuery};
use crate::library::{albums, artists, scanner};
use crate::model::{Collection, LOCAL, Page, Track};
use crate::system::art_protocol::ensure_cached;
use crate::system::filesystem::read_file;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::command;

#[command(async)]
pub fn library_tracks(app: AppState, query: TrackQuery) -> Result<Page<Track>> {
    tracks::list(&app.db, &query)
}

#[command(async)]
pub fn library_albums(
    app: AppState,
    search: String,
    artist_id: Option<i64>,
    sort: AlbumSort,
    offset: i64,
    limit: i64,
) -> Result<Page<Album>> {
    albums::list(&app.db, &search, artist_id, sort, offset, limit)
}

#[command(async)]
pub fn library_top_artists(app: AppState, limit: i64) -> Result<Vec<Artist>> {
    artists::top(&app.db, limit)
}

/// A few albums for today.
#[command(async)]
pub fn library_picks(app: AppState, day: i64, limit: i64) -> Result<Vec<Album>> {
    albums::picks(&app.db, day, limit)
}

#[command(async)]
pub fn library_artists(app: AppState, search: String, offset: i64, limit: i64) -> Result<Page<Artist>> {
    artists::list(&app.db, &search, offset, limit)
}

#[command(async)]
pub fn library_album(app: AppState, id: i64) -> Result<Album> {
    albums::get(&app.db, id)?.ok_or_else(|| Error::NotFound("That album".into()))
}

#[command(async)]
pub fn library_artist(app: AppState, id: i64) -> Result<Artist> {
    artists::get(&app.db, id)?.ok_or_else(|| Error::NotFound("That artist".into()))
}

#[command(async)]
pub fn library_genres(app: AppState) -> Result<Vec<(String, i64)>> {
    tracks::genres(&app.db)
}

#[command(async)]
pub fn library_duplicates(app: AppState) -> Result<Vec<Vec<Track>>> {
    tracks::duplicates(&app.db)
}

#[command(async)]
pub fn library_stats(app: AppState, days: i64, offset: i64) -> Result<Stats> {
    history::stats(&app.db, days, offset)
}

#[command(async)]
pub fn recently_played(app: AppState, offset: i64, limit: i64) -> Result<Page<Track>> {
    history::recent(&app.db, offset, limit)
}

#[command(async)]
pub fn scan_library(app: AppState) {
    app.start_scan();
}

#[command(async)]
pub fn cancel_scan(app: AppState) {
    app.cancel_scan();
}

/// Adds dropped files to the library, and dropped folders to the list of
/// folders it watches.
#[command(async)]
pub fn import_paths(app: AppState, paths: Vec<PathBuf>) -> Result<Vec<i64>> {
    let (dirs, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_dir());
    if !dirs.is_empty() {
        let mut all = app.library_dirs();
        // A folder inside a library folder is covered already.
        let new: Vec<_> = dirs.into_iter().filter(|d| !all.iter().any(|known| d.starts_with(known))).collect();
        all.extend(new);
        app.patch_settings(serde_json::json!({ "general": { "libraryDirs": all } }))?;
    }
    if files.is_empty() { Ok(Vec::new()) } else { app.add_files(&files) }
}

// ---------------------------------------------------------------- favorites

/// Marks a track, which may come straight from an online search.
#[command(async)]
pub fn favorite_track(app: AppState, track: Track, on: bool) -> Result<i64> {
    let ids = tracks::ensure_ids(&app.db, std::slice::from_ref(&track))?;
    let id = *ids.first().ok_or_else(|| Error::NotFound("That track".into()))?;
    favorites::set(&app.db, FavoriteKind::Track, id, on)?;
    app.player.refresh_track();
    app.library_changed();
    Ok(id)
}

#[command(async)]
pub fn favorite_item(app: AppState, kind: FavoriteKind, id: i64, on: bool) -> Result<()> {
    favorites::set(&app.db, kind, id, on)?;
    app.library_changed();
    Ok(())
}

#[command(async)]
pub fn favorite_collection(app: AppState, collection: Collection, on: bool) -> Result<()> {
    favorites::set_collection(&app.db, &collection, on)?;
    app.library_changed();
    Ok(())
}

#[derive(Serialize)]
pub struct Favorites {
    albums: Vec<Album>,
    artists: Vec<Artist>,
    collections: Vec<Collection>,
}

#[command(async)]
pub fn favorite_lists(app: AppState) -> Result<Favorites> {
    Ok(Favorites {
        albums: albums::favorites(&app.db)?,
        artists: artists::favorites(&app.db)?,
        collections: favorites::collections(&app.db)?,
    })
}

// ---------------------------------------------------------------- artwork

#[command]
pub async fn cover_palette(app: AppState<'_>, art: String) -> Result<Palette> {
    let key = ensure_cached(&app, &art).await?;
    let (db, cache) = (app.db.clone(), app.artwork.clone());
    blocking(move || artwork::palette(&db, &cache, &key)).await
}

// ------------------------------------------------------------------- tags

fn local_file(app: &AppState, id: i64) -> Result<PathBuf> {
    let track = tracks::get(&app.db, id)?.ok_or_else(|| Error::NotFound("That track".into()))?;
    if track.provider != LOCAL {
        return Err(Error::Invalid("Only files on this device have tags to edit.".into()));
    }
    Ok(track.provider_ref.into())
}

#[command(async)]
pub fn track_lyrics(app: AppState, id: i64) -> Option<String> {
    tags::read_lyrics(&local_file(&app, id).ok()?)
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CoverChoice {
    Keep,
    Remove,
    File { path: PathBuf },
    Web { url: String },
}

/// Writes tags to one or more files. Fields left out keep their value, which
/// is how several files are edited at once.
#[command]
pub async fn edit_tags(app: AppState<'_>, ids: Vec<i64>, edit: TagEdit, cover: CoverChoice) -> Result<()> {
    let picture = match cover {
        CoverChoice::Keep => None,
        CoverChoice::Remove => Some(None),
        CoverChoice::File { path } => Some(Some(blocking(move || read_file(&path, 20 * 1024 * 1024)).await?)),
        CoverChoice::Web { url } => {
            let picture = app.lookup.picture(&url).await?;
            Some(Some(picture.ok_or_else(|| Error::NotFound("A cover for this album".into()))?))
        }
    };
    let files = ids.iter().map(|id| local_file(&app, *id)).collect::<Result<Vec<_>>>()?;
    let (db, art) = (app.db.clone(), app.artwork.clone());
    let result = blocking(move || {
        for path in &files {
            let cover = match &picture {
                None => CoverEdit::Keep,
                Some(None) => CoverEdit::Remove,
                Some(Some(bytes)) => CoverEdit::Replace(bytes.clone()),
            };
            tags::write_replacing(path, &edit, cover)?;
            scanner::add_file(&db, &art, path)?;
        }
        Ok(())
    })
    .await;
    // Some files may have changed even if a later one failed.
    app.player.refresh_track();
    app.library_changed();
    result
}

/// Looks a song up in MusicBrainz.
#[command]
pub async fn lookup_tags(app: AppState<'_>, title: String, artist: String) -> Result<Vec<Match>> {
    app.lookup.search(&title, &artist).await
}

#[command(async)]
pub fn reveal_file(app: AppState, path: Option<PathBuf>, id: Option<i64>) -> Result<()> {
    #[cfg(desktop)]
    use tauri_plugin_opener::OpenerExt;
    let (path, own) = match (path, id) {
        // Whatever else came along, a path is looked at below.
        (Some(path), _) => (path, false),
        (None, Some(id)) => (local_file(&app, id)?, true),
        _ => return Ok(()),
    };
    // The buttons for this only ever name files and folders of the app.
    let ours = [app.paths.data.clone(), app.downloads.directory()];
    // "..\" would lead out of a folder again.
    let straight = !path.components().any(|part| part == std::path::Component::ParentDir);
    let known = straight && ours.iter().chain(&app.library_dirs()).any(|dir| path.starts_with(dir));
    let finished = || queue::has_file(&app.db, &path);
    if !own && !known && !finished()? {
        return Err(Error::NotAllowed("Undertone does not manage that folder.".into()));
    }
    if !path.exists() {
        return Err(Error::NotFound("The file".into()));
    }
    #[cfg(desktop)]
    return app.handle.opener().reveal_item_in_dir(path).map_err(|e| Error::Internal(e.to_string()));
    #[cfg(mobile)]
    Err(Error::Invalid("Phones have no window to show a folder in.".into()))
}

/// How many tracks a selection holds, for "Add 1,204 songs to…".
#[command(async)]
pub fn count_tracks(app: AppState, tracks: Tracks) -> Result<usize> {
    Ok(tracks.ids(&app.db)?.len())
}
