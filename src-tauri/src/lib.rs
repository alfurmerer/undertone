//! Undertone: a small, fast desktop music player.

pub mod app;
pub mod audio;
mod commands;
pub mod downloads;
pub mod error;
pub mod library;
pub mod model;
pub mod net;
pub mod player;
pub mod providers;
pub mod recommend;
pub mod search;
pub mod settings;
pub mod similar;
pub mod system;

use app::App;
#[cfg(desktop)]
use std::path::PathBuf;
use std::sync::Arc;
use system::filesystem::AppPaths;
use system::{art_protocol, logging};
#[cfg(desktop)]
use system::{islands, tray, window};
use tauri::Manager;
#[cfg(desktop)]
use tauri::RunEvent;

/// Passed by Windows when it starts the app at sign-in.
#[cfg(desktop)]
const AUTOSTART_FLAG: &str = "--autostart";

/// Files named on a command line, such as by "Open with".
#[cfg(desktop)]
fn files_in(args: impl IntoIterator<Item = String>) -> Vec<PathBuf> {
    args.into_iter().skip(1).filter(|a| !a.starts_with('-')).map(PathBuf::from).filter(|p| p.is_file()).collect()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Most work is waiting for the network or disk, so a few threads do.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .max_blocking_threads(16)
        .thread_name("worker")
        .enable_all()
        .build()
        .expect("the async runtime starts");
    tauri::async_runtime::set(runtime.handle().clone());

    let result = platform_plugins(tauri::Builder::default())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("art", |ctx, request, responder| {
            let app = ctx.app_handle().state::<Arc<App>>().inner().clone();
            tauri::async_runtime::spawn(async move { responder.respond(art_protocol::serve(app, request).await) });
        })
        .setup(move |tauri_app| {
            let handle = tauri_app.handle().clone();
            let paths = AppPaths::resolve(handle.path().app_data_dir()?, handle.path().app_local_data_dir()?)?;
            // Kept for the life of the app; it flushes the log when dropped.
            if let Some(guard) = logging::init(&paths.logs) {
                handle.manage(guard);
            }
            let app = App::new(handle.clone(), paths, runtime.handle().clone())?;
            handle.manage(app.clone());
            // The app is over when this is, so the runtime lives here too.
            handle.manage(runtime);

            #[cfg(desktop)]
            {
                let general = app.settings.get().general.clone();
                let hidden = general.start_in_tray && std::env::args().any(|a| a == AUTOSTART_FLAG);
                if !hidden {
                    window::create_main(&handle)?;
                }
                tray::create(&handle)?;
                islands::sync(&app);
            }
            #[cfg(mobile)]
            system::phone::create_main(&handle)?;
            app.start_background();
            #[cfg(desktop)]
            {
                let files = files_in(std::env::args());
                if !files.is_empty() {
                    app.open_files(files);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::startup,
            commands::app::window_ready,
            commands::app::patch_settings,
            commands::app::save_preset,
            commands::app::delete_preset,
            commands::app::open_main_window,
            commands::app::toggle_mini_player,
            commands::app::layout_mini_player,
            commands::app::shape_islands,
            commands::app::hold_toggle_key,
            commands::app::quit,
            commands::app::storage,
            commands::app::clear_cache,
            commands::app::clear_play_history,
            commands::app::clear_search_history,
            commands::app::tidy_database,
            commands::player::player_snapshot,
            commands::player::play,
            commands::player::play_similar,
            commands::player::enqueue,
            commands::player::queue_page,
            commands::player::queue_play,
            commands::player::queue_remove,
            commands::player::queue_move,
            commands::player::queue_clear,
            commands::player::embed_report,
            commands::player::embed_stage,
            commands::player::toggle,
            commands::player::next,
            commands::player::previous,
            commands::player::seek,
            commands::player::seek_by,
            commands::player::set_volume,
            commands::player::change_volume,
            commands::player::set_muted,
            commands::player::set_speed,
            commands::player::set_shuffle,
            commands::player::set_repeat,
            commands::player::output_devices,
            commands::player::visualizer_start,
            commands::player::visualizer_stop,
            commands::library::library_tracks,
            commands::library::library_albums,
            commands::library::library_artists,
            commands::library::library_picks,
            commands::library::library_top_artists,
            commands::library::library_album,
            commands::library::library_artist,
            commands::library::library_genres,
            commands::library::library_duplicates,
            commands::library::library_stats,
            commands::library::recently_played,
            commands::library::scan_library,
            commands::library::cancel_scan,
            commands::library::import_paths,
            commands::library::favorite_track,
            commands::library::favorite_item,
            commands::library::favorite_collection,
            commands::library::favorite_lists,
            commands::library::cover_palette,
            commands::library::track_lyrics,
            commands::library::edit_tags,
            commands::library::lookup_tags,
            commands::library::reveal_file,
            commands::library::count_tracks,
            commands::app::phone_music,
            commands::app::phone_theme,
            commands::playlists::playlist_list,
            commands::playlists::playlist_get,
            commands::playlists::playlist_entries,
            commands::playlists::playlist_create,
            commands::playlists::playlist_update,
            commands::playlists::playlist_delete,
            commands::playlists::playlist_duplicate,
            commands::playlists::playlist_add,
            commands::playlists::playlist_remove,
            commands::playlists::playlist_move,
            commands::playlists::playlist_export,
            commands::playlists::playlist_import,
            commands::sources::search,
            commands::sources::discover,
            commands::sources::recommended,
            commands::sources::open_collection,
            commands::sources::remember_search,
            commands::sources::search_history,
            commands::sources::source_list,
            commands::sources::source_enable,
            commands::sources::source_credential,
            commands::sources::download_options,
            commands::sources::add_stream,
            commands::sources::open_page,
            commands::downloads::download_add,
            commands::downloads::download_list,
            commands::downloads::download_pause,
            commands::downloads::download_resume,
            commands::downloads::download_remove,
            commands::downloads::download_pause_all,
            commands::downloads::download_resume_all,
            commands::downloads::download_clear_history,
            commands::downloads::download_directory,
        ])
        .build(tauri::generate_context!());

    match result {
        #[cfg(mobile)]
        Ok(tauri_app) => tauri_app.run(|handle, event| {
            if let tauri::RunEvent::WindowEvent { event: tauri::WindowEvent::Suspended, .. } = event
                && let Some(app) = handle.try_state::<Arc<App>>()
            {
                app.save_session_soon();
            }
        }),
        #[cfg(desktop)]
        Ok(tauri_app) => tauri_app.run(|handle, event| {
            // Closing the last window leaves the music playing in the tray.
            if let RunEvent::ExitRequested { api, code: None, .. } = event
                && let Some(app) = handle.try_state::<Arc<App>>()
                && !app.is_quitting()
            {
                api.prevent_exit();
            }
        }),
        Err(e) => {
            tracing::error!("could not start: {e}");
            eprintln!("Undertone could not start: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(desktop)]
fn platform_plugins(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder
        // Must come first: a second start only wakes the running app.
        .plugin(tauri_plugin_single_instance::init(|handle, args, _| {
            let files = files_in(args);
            if files.is_empty() {
                window::open_main(handle);
            } else {
                handle.state::<Arc<App>>().open_files(files);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(islands::plugin())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_FLAG]),
        ))
}

#[cfg(target_os = "android")]
fn platform_plugins(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder.plugin(system::phone::plugin())
}

#[cfg(target_os = "ios")]
fn platform_plugins(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder
}
