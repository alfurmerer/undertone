//! Wires the parts of the app together. Each part only knows the ones it was
//! handed; this is the one place that knows them all.

use crate::audio::analyzer::Analyzer;
use crate::audio::engine::PlayState;
use crate::audio::output::Tap;
use crate::audio::stream::DefaultOpener;
use crate::downloads::manager::{DownloadManager, DownloadNotice, Parts};
use crate::downloads::metadata::MetadataLookup;
use crate::error::{Error, Result, blocking};
use crate::library::artwork::{ArtworkCache, Size};
use crate::library::scanner::{self, ScanProgress};
#[cfg(desktop)]
use crate::library::watcher::LibraryWatcher;
use crate::library::Database;
#[cfg(mobile)]
use crate::model::Availability;
use crate::model::Track;
use crate::net::Net;
use crate::player::{Notice, Player};
use crate::providers::Registry;
use crate::recommend::Recommender;
use crate::search::SearchEngine;
use crate::settings::{Settings, SettingsStore};
use crate::similar::Similar;
use crate::system::art_protocol::{self, ensure_cached};
use crate::system::filesystem::AppPaths;
use crate::system::media_controls::{Command, SystemMedia};
#[cfg(mobile)]
use crate::system::phone;
#[cfg(desktop)]
use crate::system::{
    islands,
    tray,
    window::{self, Material},
};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;

/// Web artwork kept on disk between sessions.
const REMOTE_ART_BYTES: u64 = 300 * 1024 * 1024;

/// Measurements sent per second. The UI draws faster and fills in between.
const MAX_FRAMES: u64 = 40;

pub struct App {
    pub handle: AppHandle,
    pub paths: AppPaths,
    pub db: Arc<Database>,
    pub settings: Arc<SettingsStore>,
    pub net: Arc<Net>,
    pub registry: Arc<Registry>,
    pub player: Arc<Player>,
    pub search: SearchEngine,
    pub recommender: Recommender,
    pub downloads: Arc<DownloadManager>,
    pub lookup: Arc<MetadataLookup>,
    pub artwork: Arc<ArtworkCache>,
    /// What the addresses of covers have to carry.
    pub art_key: String,
    pub analyzer: Arc<Analyzer>,
    /// Limits how many covers are fetched at once.
    pub fetching: Semaphore,
    pub runtime: Handle,
    scan: Scan,
    #[cfg(desktop)]
    watcher: Mutex<Option<LibraryWatcher>>,
    media: OnceLock<SystemMedia>,
    /// Visualiser subscriptions by window, dropped when a window closes.
    viewers: Mutex<HashMap<u32, String>>,
    quitting: AtomicBool,
    /// Whether music was heard at the last look, to notice when it stops.
    moving: AtomicBool,
}

#[derive(Default)]
struct Scan {
    running: AtomicBool,
    cancel: AtomicBool,
    /// Something changed during a scan, so another one follows.
    again: AtomicBool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "level", rename_all = "lowercase")]
pub enum Toast {
    Error { message: String },
    Info { message: String },
}

impl App {
    pub fn new(handle: AppHandle, paths: AppPaths, runtime: Handle) -> Result<Arc<Self>> {
        let settings = Arc::new(SettingsStore::load(paths.settings()));
        let current = settings.get();
        let net = Arc::new(Net::default());
        net.set_local_only(current.privacy.local_only);
        let db = Arc::new(Database::open(&paths.database())?);
        #[cfg(target_os = "ios")]
        adopt_folder(&handle, &db, &settings)?;
        #[cfg(mobile)]
        {
            crate::system::secrets::keep_in(&handle.path().app_data_dir()?);
            phone::prepare_audio();
        }
        let registry = Arc::new(Registry::new(db.clone(), net.clone()));
        let art_key = art_protocol::key(&db)?;
        let artwork = Arc::new(ArtworkCache::new(paths.artwork.clone()));
        let lookup = Arc::new(MetadataLookup::new(net.clone()));

        // The player and the analyser refer to each other, so one of them has
        // to be filled in later.
        let player_slot: Arc<OnceLock<Weak<Player>>> = Arc::default();
        let slot = player_slot.clone();
        let analyzer = Arc::new(Analyzer::start(move |active| {
            if let Some(player) = slot.get().and_then(Weak::upgrade) {
                player.set_visualizing(active);
            }
        })?);
        let opener = DefaultOpener::new(net.clone(), runtime.clone(), paths.cache.clone());
        let similar = Similar::new(registry.clone(), db.clone(), settings.clone(), net.clone());
        let (on_notice, on_tap) = (handle.clone(), analyzer.clone());
        let player = Player::new(
            Arc::new(opener),
            registry.clone(),
            Arc::new(similar),
            db.clone(),
            settings.clone(),
            runtime.clone(),
            move |notice| {
                if let Some(app) = on_notice.try_state::<Arc<App>>() {
                    app.on_player(notice);
                }
            },
            move |tap: Tap| on_tap.attach(tap),
        )?;
        let _ = player_slot.set(Arc::downgrade(&player));

        #[cfg(desktop)]
        let default_dir = handle.path().audio_dir().or_else(|_| handle.path().home_dir())?.join("Undertone");
        #[cfg(mobile)]
        let default_dir = phone::download_folder(&handle)?;
        let on_download = handle.clone();
        let downloads = DownloadManager::new(Parts {
            db: db.clone(),
            net: net.clone(),
            registry: registry.clone(),
            settings: settings.clone(),
            artwork: artwork.clone(),
            lookup: lookup.clone(),
            partial: paths.partial.clone(),
            default_dir,
            runtime: runtime.clone(),
            notify: Arc::new(move |notice| {
                let _ = on_download.emit("download", &notice);
                if matches!(notice, DownloadNotice::Finished { .. }) {
                    let _ = on_download.emit("library", ());
                }
            }),
        });

        Ok(Arc::new(Self {
            search: SearchEngine::new(registry.clone(), db.clone()),
            recommender: Recommender::new(registry.clone(), db.clone()),
            handle,
            paths,
            db,
            settings,
            net,
            registry,
            player,
            downloads,
            lookup,
            artwork,
            art_key,
            analyzer,
            fetching: Semaphore::new(6),
            runtime,
            scan: Scan::default(),
            #[cfg(desktop)]
            watcher: Mutex::new(None),
            media: OnceLock::new(),
            viewers: Mutex::default(),
            quitting: AtomicBool::new(false),
            moving: AtomicBool::new(false),
        }))
    }

    /// Work that can wait until the window is on screen.
    pub fn start_background(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let media = SystemMedia::start(&self.handle, move |command| {
            let Some(app) = weak.upgrade() else { return };
            let p = &app.player;
            match command {
                Command::Play => p.play(),
                Command::Pause => p.pause(),
                Command::Toggle => p.toggle(),
                Command::Next => p.next(),
                Command::Previous => p.previous(),
                Command::Stop => p.stop(),
                Command::SeekBy(secs) => p.seek_by(secs),
                Command::SeekTo(secs) => p.seek(secs),
            }
        });
        let _ = self.media.set(media);
        self.analyzer.set_fps(self.visualizer_fps());

        if self.settings.get().general.restore_session {
            self.player.restore_session();
        }
        let app = self.clone();
        self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let worker = app.clone();
            let result = blocking(move || {
                worker.downloads.resume_session()?;
                worker.artwork.trim_remote(REMOTE_ART_BYTES)?;
                worker.watch_library();
                Ok(())
            })
            .await;
            if let Err(e) = result {
                tracing::warn!("background start: {e}");
            }
            if let Err(e) = app.registry.refresh_stored().await {
                tracing::warn!("stored songs were not refreshed: {e}");
            }
            if app.settings.get().general.watch_library {
                app.start_scan();
            }
        });
    }

    fn visualizer_fps(&self) -> u32 {
        self.settings.get().appearance.get("visualizerFps").and_then(|v| v.as_u64()).unwrap_or(60).min(MAX_FRAMES) as u32
    }

    /// The see-through material the user chose for the main window.
    #[cfg(desktop)]
    pub fn material(&self) -> Material {
        let settings = self.settings.get();
        settings
            .appearance
            .get("windowMaterial")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    // ------------------------------------------------------------ settings

    pub fn patch_settings(self: &Arc<Self>, patch: serde_json::Value) -> Result<Arc<Settings>> {
        let old = self.settings.get();
        let new = self.settings.patch(patch)?;
        self.apply_settings(&old, &new);
        let _ = self.handle.emit("settings", &*new);
        Ok(new)
    }

    fn apply_settings(self: &Arc<Self>, old: &Settings, new: &Settings) {
        if new.audio != old.audio {
            self.player.apply_audio_settings(&old.audio);
        }
        if new.privacy.local_only != old.privacy.local_only {
            self.net.set_local_only(new.privacy.local_only);
            if new.privacy.local_only {
                self.player.close_embed(None);
            }
        }
        if new.downloads != old.downloads || new.privacy != old.privacy {
            self.downloads.fill();
        }
        #[cfg(desktop)]
        if new.general.start_with_windows != old.general.start_with_windows {
            self.set_autostart(new.general.start_with_windows);
        }
        if (&new.general.library_dirs, new.general.watch_library)
            != (&old.general.library_dirs, old.general.watch_library)
        {
            self.watch_library();
        }
        if new.general.library_dirs != old.general.library_dirs {
            self.start_scan();
        }
        if new.appearance != old.appearance {
            self.analyzer.set_fps(self.visualizer_fps());
            #[cfg(desktop)]
            if new.appearance.get("windowMaterial") != old.appearance.get("windowMaterial")
                && let Some(main) = self.handle.get_webview_window(window::MAIN)
                && !islands::active()
            {
                window::set_material(&main, self.material());
            }
            #[cfg(desktop)]
            if ["interface", "islands"].iter().any(|k| new.appearance.get(*k) != old.appearance.get(*k)) {
                islands::sync(self);
            }
        }
    }

    #[cfg(desktop)]
    fn set_autostart(&self, on: bool) {
        use tauri_plugin_autostart::ManagerExt;
        let autostart = self.handle.autolaunch();
        let result = if on { autostart.enable() } else { autostart.disable() };
        if let Err(e) = result {
            tracing::warn!("autostart: {e}");
            self.toast_error("Windows did not accept the change to start with Windows.");
        }
    }

    // ------------------------------------------------------------- library

    pub fn library_changed(&self) {
        let _ = self.handle.emit("library", ());
    }

    /// Phones look for new music when the app starts instead.
    #[cfg(mobile)]
    fn watch_library(self: &Arc<Self>) {}

    #[cfg(desktop)]
    fn watch_library(self: &Arc<Self>) {
        let settings = self.settings.get();
        let mut slot = self.watcher.lock();
        *slot = None;
        if !settings.general.watch_library || settings.general.library_dirs.is_empty() {
            return;
        }
        let weak = Arc::downgrade(self);
        match LibraryWatcher::start(&settings.general.library_dirs, move || {
            if let Some(app) = weak.upgrade() {
                app.start_scan();
            }
        }) {
            Ok(watcher) => *slot = Some(watcher),
            Err(e) => tracing::warn!("{e}"),
        }
    }

    /// Scans the library folders in the background. A request during a scan
    /// is remembered and runs afterwards.
    pub fn start_scan(self: &Arc<Self>) {
        if self.scan.running.swap(true, Ordering::SeqCst) {
            self.scan.again.store(true, Ordering::SeqCst);
            return;
        }
        self.scan.cancel.store(false, Ordering::SeqCst);
        let app = self.clone();
        self.runtime.spawn_blocking(move || {
            loop {
                app.scan.again.store(false, Ordering::SeqCst);
                app.scan_once();
                let stop = app.scan.cancel.load(Ordering::SeqCst);
                if stop || !app.scan.again.load(Ordering::SeqCst) {
                    break;
                }
            }
            let stopped = app.scan.cancel.load(Ordering::SeqCst);
            app.scan.running.store(false, Ordering::SeqCst);
            // A request that arrived in the very last moment still counts.
            if !stopped && app.scan.again.swap(false, Ordering::SeqCst) {
                app.start_scan();
            }
        });
    }

    fn scan_once(&self) {
        let roots = self.settings.get().general.library_dirs.clone();
        if roots.is_empty() {
            return;
        }
        let started = Instant::now();
        let last = Mutex::new(Instant::now());
        let report = |p: ScanProgress| {
            let mut last = last.lock();
            if p.done == p.total || last.elapsed() > Duration::from_millis(150) {
                *last = Instant::now();
                let _ = self.handle.emit("scan", p);
            }
        };
        match scanner::scan(&self.db, &self.artwork, &roots, &self.scan.cancel, &report) {
            Ok(r) => {
                tracing::info!("scan took {:?}: {r:?}", started.elapsed());
                let _ = self.handle.emit("scanned", &r);
                if r.added + r.updated + r.removed > 0 {
                    self.library_changed();
                }
            }
            Err(e) => {
                tracing::error!("scan: {e}");
                self.toast_error(&format!("The library scan stopped. {e}"));
                let _ = self.handle.emit("scanned", ());
            }
        }
    }

    pub fn cancel_scan(&self) {
        self.scan.cancel.store(true, Ordering::SeqCst);
    }

    /// Library folders, used to decide where dropped files belong.
    pub fn library_dirs(&self) -> Vec<PathBuf> {
        self.settings.get().general.library_dirs.clone()
    }

    // -------------------------------------------------------------- player

    fn on_player(self: &Arc<Self>, notice: Notice) {
        match notice {
            Notice::Snapshot(s) => {
                self.analyzer.set_playing(s.moving);
                if self.moving.swap(s.moving, Ordering::Relaxed) && !s.moving {
                    self.save_session_soon();
                }
                if let Some(media) = self.media.get() {
                    let state = if cfg!(mobile) && s.embed.is_some() { PlayState::Stopped } else { s.state };
                    media.set_playback(state, s.position_secs);
                }
                let _ = self.handle.emit("player", &*s);
            }
            Notice::Error(message) => self.toast_error(&message),
            #[cfg(desktop)]
            Notice::NeedsWindow => window::open_main(&self.handle),
            #[cfg(mobile)]
            Notice::NeedsWindow => {}
            Notice::NothingSimilar => drop(self.handle.emit("nothing-similar", ())),
            Notice::TrackChanged(track) => {
                self.save_session_soon();
                self.announce(track.map(|t| *t));
            }
        }
    }

    /// The app may end without warning: Windows shuts down, a phone needs the
    /// memory. So the queue is stored as it changes, not only at the end.
    pub fn save_session_soon(self: &Arc<Self>) {
        let app = self.clone();
        self.runtime.spawn_blocking(move || app.player.save_session());
    }

    /// Tells Windows and the tray icon what is playing.
    fn announce(self: &Arc<Self>, track: Option<Track>) {
        // On a phone the web page takes the sound for itself, and gives it up
        // to anybody else who asks, this app included.
        #[cfg(mobile)]
        let track = track.filter(|t| t.availability != Availability::Embedded);
        let Some(track) = track else {
            #[cfg(desktop)]
            tray::set_tooltip(&self.handle, "Undertone");
            if let Some(media) = self.media.get() {
                media.set_track(None);
            }
            return;
        };
        #[cfg(desktop)]
        let by = if track.artist.is_empty() { String::new() } else { format!("\n{}", track.artist) };
        #[cfg(desktop)]
        tray::set_tooltip(&self.handle, &format!("{}{by}", track.title));
        let app = self.clone();
        self.runtime.spawn(async move {
            let cover = match &track.art {
                Some(art) => ensure_cached(&app, art).await.ok().and_then(|key| app.artwork.path(&key, Size::Medium)),
                None => None,
            };
            if let Some(media) = app.media.get() {
                media.set_track(Some((track, cover.filter(|p| p.exists()))));
            }
        });
    }

    pub fn toast_error(&self, message: &str) {
        let _ = self.handle.emit("toast", Toast::Error { message: message.to_owned() });
    }

    // ------------------------------------------------------------- windows

    /// Remembers which window a visualiser belongs to.
    pub fn add_viewer(&self, id: u32, window: &str) {
        self.viewers.lock().insert(id, window.to_owned());
    }

    pub fn remove_viewer(&self, id: u32) {
        self.viewers.lock().remove(&id);
        self.analyzer.unsubscribe(id);
    }

    #[cfg(desktop)]
    pub fn window_closed(&self, label: &str) {
        if label == window::MAIN {
            self.player.set_stage(false);
            self.player.set_minimized(false);
        }
        let gone: Vec<u32> = self.viewers.lock().iter().filter(|(_, w)| *w == label).map(|(id, _)| *id).collect();
        for id in gone {
            self.remove_viewer(id);
        }
        // With the tray turned off, the last window closing ends the app.
        let none_left = self.handle.webview_windows().keys().all(|l| l == label);
        if none_left && !self.settings.get().general.close_to_tray {
            self.quit();
        }
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub fn quit(&self) {
        if self.quitting.swap(true, Ordering::SeqCst) {
            return;
        }
        #[cfg(desktop)]
        {
            if let Some(main) = self.handle.get_webview_window(window::MAIN) {
                window::save_main(self, &main);
            }
            if let Some(mini) = self.handle.get_webview_window(window::MINI) {
                window::save_mini(self, &mini);
            }
        }
        self.cancel_scan();
        self.player.shutdown();
        self.db.optimize();
        self.handle.exit(0);
    }

    /// Plays files handed over by Windows, for example with "Open with".
    pub fn open_files(self: &Arc<Self>, paths: Vec<PathBuf>) {
        let app = self.clone();
        self.runtime.spawn(async move {
            let worker = app.clone();
            let ids = blocking(move || worker.add_files(&paths)).await;
            match ids {
                Ok(ids) if !ids.is_empty() => app.player.play_tracks(&ids, 0, None),
                Ok(_) => {}
                Err(e) => app.toast_error(&e.to_string()),
            }
        });
    }

    /// Adds single files to the library and returns their ids.
    pub fn add_files(&self, paths: &[PathBuf]) -> Result<Vec<i64>> {
        let files: Vec<_> = paths.iter().filter(|p| crate::system::filesystem::is_audio_file(p)).collect();
        if files.is_empty() {
            return Err(Error::Invalid("There is no music that Undertone can play in what you opened.".into()));
        }
        let ids = files
            .into_iter()
            .map(|p| scanner::add_file(&self.db, &self.artwork, p))
            .collect::<Result<Vec<_>>>()?;
        self.library_changed();
        Ok(ids)
    }
}

/// An iPhone gives the app a new folder with every update and moves its files
/// along. Everything that was stored by its full path has to follow.
#[cfg(target_os = "ios")]
fn adopt_folder(handle: &AppHandle, db: &Database, settings: &SettingsStore) -> Result<()> {
    use crate::library::{relocate, state};
    let here = handle.path().document_dir()?;
    let before: Option<PathBuf> = state::get(db, "phone.folder");
    if before.as_ref() == Some(&here) {
        return Ok(());
    }
    if let Some(before) = before {
        relocate::moved(db, &before, &here)?;
    }
    settings.patch(serde_json::json!({ "general": { "libraryDirs": [here] } }))?;
    state::set(db, "phone.folder", &here)
}
