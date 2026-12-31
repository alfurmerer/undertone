//! Joins the queue, library, providers and engine into one player.
//!
//! The engine only knows play ids and locators. This module decides what to
//! play, asks the right source where it is, and tells the UI what happened.
//!
//! Some sources only allow their own player, which is a web page. The UI shows
//! it and reports back with [`Report`]s; to the queue it is one more engine.

use crate::audio::decoder::StreamInfo;
use crate::audio::engine::{Engine, EngineConfig, Event, PlayItem, PlayState, replay_gain};
use crate::audio::output::Tap;
use crate::audio::queue::{Entry, Queue, Repeat};
use crate::audio::source::{Locator, SourceOpener};
use crate::error::{Error, Result, blocking};
use crate::library::{Database, history, state, tracks};
use crate::model::{Availability, LOCAL, Track, now_ms};
use crate::settings::{ReplayGainMode, SettingsStore};
use async_trait::async_trait;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Finds the playable address of an online track. Implemented by the provider
/// registry, so the player never sees an individual service.
#[async_trait]
pub trait StreamResolver: Send + Sync {
    async fn resolve(&self, track: &Track) -> Result<Locator>;

    /// Whether the UI may show the source's own player for this track.
    fn may_embed(&self, track: &Track) -> Result<()> {
        Err(Error::NotAllowed(format!("\"{}\" has no player of its own.", track.provider)))
    }
}

/// What the source's own player should be doing. The UI makes it so.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Embed {
    /// Which play this is; reports about any other are too late.
    pub id: u64,
    pub provider: String,
    pub provider_ref: String,
    pub playing: bool,
    /// Goes up with every jump to another position.
    pub seeks: u32,
}

/// What the source's own player says it is doing.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Report {
    Now {
        state: PlayState,
        secs: f64,
        duration_secs: Option<f64>,
        /// Whether somebody used the buttons inside that player, rather than
        /// the app or its window being hidden.
        by_hand: bool,
    },
    Finished,
    Failed { message: String },
}

/// Finds songs to follow a song played by itself.
#[async_trait]
pub trait Suggester: Send + Sync {
    /// Up to `limit` songs, leaving out `known`. The first seed leads; the
    /// others are only asked about once it has nothing left to give. Returns
    /// the seed that led to the songs, and their ids.
    async fn similar(&self, seeds: Vec<i64>, known: Vec<i64>, limit: usize) -> Result<(i64, Vec<i64>)>;
}

/// What the UI shows. Sent whole on every change; positions in between are
/// worked out by the UI from `position_secs`, `at_ms` and `speed`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub state: PlayState,
    pub track: Option<Track>,
    pub uid: Option<u64>,
    pub position_secs: f64,
    /// When `position_secs` was true, in milliseconds since 1970.
    pub at_ms: i64,
    pub moving: bool,
    pub duration_secs: Option<f64>,
    pub speed: f32,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub queue_index: Option<usize>,
    pub queue_length: usize,
    /// Goes up whenever the queue's contents or order change.
    pub queue_version: u64,
    /// The song whose likes are being played, if any.
    pub similar_to: Option<String>,
    pub finding_similar: bool,
    pub info: Option<StreamInfo>,
    pub embed: Option<Embed>,
    pub output_device: Option<String>,
    pub output_rate: Option<u32>,
}

pub enum Notice {
    Snapshot(Box<Snapshot>),
    /// A readable problem to show the user.
    Error(String),
    /// The next song is due, but nothing goes with the last one.
    NothingSimilar,
    /// The user wants to play something that has to be seen, and no window
    /// shows it.
    NeedsWindow,
    /// A different track began, or playback ended.
    TrackChanged(Option<Box<Track>>),
}

/// Saved so the next start can continue where this one stopped.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Session {
    queue: Queue,
    position_secs: f64,
    #[serde(default)]
    station: Option<Station>,
}

/// Keeps songs coming that go with the one the user chose.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Station {
    /// Tells an answer for this station from one for an earlier one.
    #[serde(skip)]
    id: u64,
    seed: i64,
    title: String,
    /// Everything it has added, so that a removed song does not come back.
    added: Vec<i64>,
    #[serde(skip)]
    finding: bool,
    /// The queue entry during which nothing more was found. It is tried
    /// again at the next one.
    #[serde(skip)]
    dry_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Levels {
    volume: f32,
    muted: bool,
}

impl Default for Levels {
    fn default() -> Self {
        Self { volume: 0.7, muted: false }
    }
}

struct Inner {
    queue: Queue,
    queue_version: u64,
    track: Option<Track>,
    info: Option<StreamInfo>,
    state: PlayState,
    /// Engine play ids of what is loaded and what is prepared to follow.
    playing: Option<(u64, Entry)>,
    prepared: Option<(u64, Entry)>,
    /// Facts about the prepared track, which arrive before it starts.
    prepared_info: Option<StreamInfo>,
    position: (f64, i64, bool),
    speed: f32,
    levels: Levels,
    device: Option<(String, u32)>,
    /// Milliseconds of the current track that were actually heard.
    heard_ms: i64,
    counted: bool,
    /// Tracks in a row that would not play.
    failures: u32,
    /// The restored track is only loaded once the user presses play.
    restored_at: Option<f64>,
    station: Option<Station>,
    /// The next song is due, but still being looked for.
    owes_next: bool,
    /// Set while the source's own player has the current track.
    embed: Option<Embed>,
    stage: Stage,
}

/// Whether a source's own player can be seen right now, as it has to be.
#[derive(Default)]
struct Stage {
    page: bool,
    minimized: bool,
}

impl Stage {
    fn is_seen(&self) -> bool {
        self.page && !self.minimized
    }
}

/// How a track is going to be played.
enum Ready {
    Sound(PlayItem),
    /// By the source's own player, under this play id.
    Page(u64),
}

pub struct Player {
    engine: Engine,
    db: Arc<Database>,
    settings: Arc<SettingsStore>,
    resolver: Arc<dyn StreamResolver>,
    suggester: Arc<dyn Suggester>,
    runtime: tokio::runtime::Handle,
    inner: Mutex<Inner>,
    next_play_id: AtomicU64,
    /// Bumped by every load, so a slow lookup cannot override a newer choice.
    load_ticket: AtomicU64,
    notify: Box<dyn Fn(Notice) + Send + Sync>,
    on_tap: Box<dyn Fn(Tap) + Send + Sync>,
}

/// Give up after this many unplayable tracks in a row.
const MAX_FAILURES: u32 = 4;
/// Similar songs added at a time, and how few may be left before more come.
const SIMILAR_BATCH: usize = 10;
const SIMILAR_LOW: usize = 3;

impl Player {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        opener: Arc<dyn SourceOpener>,
        resolver: Arc<dyn StreamResolver>,
        suggester: Arc<dyn Suggester>,
        db: Arc<Database>,
        settings: Arc<SettingsStore>,
        runtime: tokio::runtime::Handle,
        notify: impl Fn(Notice) + Send + Sync + 'static,
        on_tap: impl Fn(Tap) + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        let audio = settings.get().audio.clone();
        let levels: Levels = state::get(&db, "levels").unwrap_or_default();
        let config = EngineConfig {
            device_id: audio.output_device,
            equalizer: audio.equalizer,
            crossfade_secs: audio.crossfade_secs,
            volume: if levels.muted { 0.0 } else { levels.volume },
            speed: 1.0,
        };
        // The engine reports to a channel, because the player it reports to
        // does not exist yet.
        let (tx, rx) = std::sync::mpsc::channel();
        let engine = Engine::start(opener, config, move |e| {
            let _ = tx.send(e);
        })?;
        let player = Arc::new(Self {
            engine,
            db,
            settings,
            resolver,
            suggester,
            runtime,
            inner: Mutex::new(Inner {
                queue: Queue::default(),
                queue_version: 0,
                track: None,
                info: None,
                state: PlayState::Stopped,
                playing: None,
                prepared: None,
                prepared_info: None,
                position: (0.0, now_ms(), false),
                speed: 1.0,
                levels,
                device: None,
                heard_ms: 0,
                counted: false,
                failures: 0,
                restored_at: None,
                station: None,
                owes_next: false,
                embed: None,
                stage: Stage::default(),
            }),
            next_play_id: AtomicU64::new(1),
            load_ticket: AtomicU64::new(0),
            notify: Box::new(notify),
            on_tap: Box::new(on_tap),
        });
        let weak = Arc::downgrade(&player);
        std::thread::Builder::new().name("player-events".into()).spawn(move || {
            while let Ok(event) = rx.recv() {
                let Some(player) = weak.upgrade() else { return };
                player.on_event(event);
            }
        })?;
        Ok(player)
    }

    // --------------------------------------------------------------- session

    pub fn restore_session(self: &Arc<Self>) {
        let Some(session) = state::get::<Session>(&self.db, "session") else { return };
        let Some(entry) = session.queue.current() else { return };
        let Ok(Some(track)) = tracks::get(&self.db, entry.track_id) else { return };
        {
            let mut inner = self.inner.lock();
            inner.queue = session.queue;
            inner.station = session.station;
            inner.queue_version += 1;
            inner.track = Some(track);
            inner.state = PlayState::Paused;
            inner.position = (session.position_secs, now_ms(), false);
            inner.restored_at = Some(session.position_secs);
        }
        self.publish();
    }

    pub fn save_session(&self) {
        let session = {
            let inner = self.inner.lock();
            Session {
                queue: inner.queue.clone(),
                position_secs: inner.position_now(),
                station: inner.station.clone(),
            }
        };
        if let Err(e) = state::set(&self.db, "session", &session) {
            tracing::warn!("could not save the session: {e}");
        }
    }

    // ----------------------------------------------------------------- queue

    pub fn play_tracks(self: &Arc<Self>, ids: &[i64], start: usize, shuffle: Option<bool>) {
        let entry = {
            let mut inner = self.inner.lock();
            if let Some(on) = shuffle {
                // Shuffling before replacing makes the first track random too.
                inner.queue.clear();
                let start = if on && !ids.is_empty() { fastrand::usize(..ids.len()) } else { start };
                inner.queue.replace(ids, start);
                inner.queue.set_shuffle(on);
            } else {
                inner.queue.replace(ids, start);
            }
            inner.queue_version += 1;
            inner.failures = 0;
            inner.station = None;
            inner.queue.current()
        };
        match entry {
            Some(entry) => self.load(entry, 0.0, true),
            None => self.stop(),
        }
    }

    /// Plays one song, followed by songs that go with it for as long as the
    /// user listens.
    pub fn play_similar(self: &Arc<Self>, seed: i64, title: String) {
        let entry = {
            let mut inner = self.inner.lock();
            inner.queue.replace(&[seed], 0);
            inner.queue_version += 1;
            inner.failures = 0;
            // Any number that was not used before will do.
            let id = self.next_play_id.fetch_add(1, Ordering::SeqCst);
            inner.station = Some(Station { id, seed, title, added: Vec::new(), finding: false, dry_at: None });
            inner.queue.current()
        };
        if let Some(entry) = entry {
            self.load(entry, 0.0, true);
        }
        self.top_up();
    }

    /// Looks for more similar songs when few are left.
    fn top_up(self: &Arc<Self>) {
        let (id, seeds, known) = {
            let mut guard = self.inner.lock();
            let inner = &mut *guard;
            let Some(station) = &mut inner.station else { return };
            let Some(current) = inner.queue.current() else { return };
            // A repeating queue is meant to go round, once it is one.
            let round = inner.queue.repeat == Repeat::All && !station.added.is_empty();
            let waits = station.finding || station.dry_at == Some(current.uid);
            if waits || round || inner.queue.upcoming() >= SIMILAR_LOW {
                return;
            }
            station.finding = true;
            let mut known = station.added.clone();
            known.extend(inner.queue.entries().iter().rev().take(500).map(|e| e.track_id));
            // Once the chosen song runs out, the one playing now takes over.
            let mut seeds = vec![station.seed, current.track_id];
            seeds.dedup();
            (station.id, seeds, known)
        };
        self.publish();
        let me = self.clone();
        self.runtime.spawn(async move {
            let first = seeds[0];
            let (leader, found) = me.suggester.similar(seeds, known, SIMILAR_BATCH).await.unwrap_or_else(|e| {
                tracing::warn!("similar songs: {e}");
                (first, Vec::new())
            });
            me.on_similar(id, leader, found);
        });
    }

    fn on_similar(self: &Arc<Self>, id: u64, leader: i64, found: Vec<i64>) {
        let lead = tracks::get(&self.db, leader).ok().flatten();
        let due = {
            let mut guard = self.inner.lock();
            let inner = &mut *guard;
            // Something else may have been played while this was looked up.
            let Some(station) = inner.station.as_mut().filter(|s| s.id == id) else { return };
            station.finding = false;
            if found.is_empty() {
                station.dry_at = inner.queue.current().map(|e| e.uid);
            } else {
                if let Some(lead) = lead.filter(|_| station.seed != leader) {
                    station.seed = leader;
                    station.title = lead.title;
                }
                station.added.extend(&found);
                inner.queue.suggest(&found);
                inner.queue_version += 1;
            }
            let due = std::mem::take(&mut inner.owes_next);
            if due && found.is_empty() {
                if inner.playing.is_none() {
                    inner.state = PlayState::Stopped;
                    inner.position = (0.0, now_ms(), false);
                }
                (self.notify)(Notice::NothingSimilar);
            }
            due && !found.is_empty()
        };
        if due { self.next() } else { self.queue_changed() }
    }

    pub fn enqueue(self: &Arc<Self>, ids: &[i64], next: bool) {
        let start = {
            let mut inner = self.inner.lock();
            let was_empty = inner.queue.is_empty();
            if next {
                inner.queue.insert_next(ids);
            } else {
                inner.queue.append(ids);
            }
            inner.queue_version += 1;
            // Adding to an empty queue starts it.
            was_empty.then(|| inner.queue.skip_next()).flatten()
        };
        match start {
            Some(entry) => self.load(entry, 0.0, true),
            None => self.queue_changed(),
        }
    }

    pub fn play_entry(self: &Arc<Self>, uid: u64) {
        let entry = self.inner.lock().queue.select(uid);
        if let Some(entry) = entry {
            self.load(entry, 0.0, true);
        }
    }

    pub fn remove_entry(self: &Arc<Self>, uid: u64) {
        let (changed, current, was_playing) = {
            let mut inner = self.inner.lock();
            let changed = inner.queue.remove(uid);
            inner.queue_version += 1;
            let was_playing = matches!(inner.state, PlayState::Playing | PlayState::Loading);
            (changed, inner.queue.current(), was_playing)
        };
        match (changed, current) {
            (false, _) => self.queue_changed(),
            (true, Some(entry)) => self.load(entry, 0.0, was_playing),
            (true, None) => self.stop(),
        }
    }

    pub fn move_entry(self: &Arc<Self>, from: usize, to: usize) {
        let mut inner = self.inner.lock();
        inner.queue.move_entry(from, to);
        inner.queue_version += 1;
        drop(inner);
        self.queue_changed();
    }

    pub fn clear_upcoming(self: &Arc<Self>) {
        let mut inner = self.inner.lock();
        inner.queue.clear_upcoming();
        inner.queue_version += 1;
        // Otherwise it would fill up again right away.
        inner.station = None;
        drop(inner);
        self.queue_changed();
    }

    pub fn queue_page(&self, offset: usize, limit: usize) -> Result<Vec<(u64, Track)>> {
        let entries: Vec<Entry> =
            self.inner.lock().queue.entries().iter().skip(offset).take(limit.min(500)).copied().collect();
        self.db.read(|c| {
            entries
                .iter()
                .map(|e| {
                    // Keep positions intact even if a row has disappeared.
                    let track = tracks::get_in(c, e.track_id)?.unwrap_or_else(|| Track {
                        title: "Removed track".into(),
                        availability: Availability::Unavailable,
                        ..Default::default()
                    });
                    Ok((e.uid, track))
                })
                .collect()
        })
    }

    pub fn set_shuffle(self: &Arc<Self>, on: bool) {
        let mut inner = self.inner.lock();
        inner.queue.set_shuffle(on);
        inner.queue_version += 1;
        drop(inner);
        self.queue_changed();
    }

    pub fn set_repeat(self: &Arc<Self>, repeat: Repeat) {
        self.inner.lock().queue.repeat = repeat;
        self.queue_changed();
    }

    fn queue_changed(self: &Arc<Self>) {
        self.prepare_next();
        self.publish();
        self.top_up();
    }

    // -------------------------------------------------------------- transport

    pub fn toggle(self: &Arc<Self>) {
        let state = self.inner.lock().state;
        match state {
            PlayState::Playing | PlayState::Loading => self.pause(),
            PlayState::Paused | PlayState::Stopped => self.play(),
        }
    }

    pub fn play(self: &Arc<Self>) {
        let reload = {
            let mut inner = self.inner.lock();
            let live = inner.track.as_ref().is_some_and(|t| t.availability == Availability::Live);
            let restored = inner.restored_at.take();
            if let Some(embed) = &mut inner.embed {
                embed.playing = true;
                let seen = inner.stage.is_seen();
                if seen && inner.state != PlayState::Playing {
                    inner.state = PlayState::Loading;
                }
                drop(inner);
                if !seen {
                    (self.notify)(Notice::NeedsWindow);
                }
                return self.publish();
            }
            // A finished queue starts again, and a paused radio station
            // rejoins the broadcast instead of playing old audio.
            if restored.is_some() || inner.state == PlayState::Stopped || live {
                let entry = inner.queue.current().or_else(|| inner.queue.skip_next());
                entry.map(|e| (e, restored.unwrap_or(0.0)))
            } else {
                None
            }
        };
        match reload {
            Some((entry, at)) => self.load(entry, at, true),
            None => self.engine.play(),
        }
    }

    pub fn pause(&self) {
        let waiting = {
            let mut inner = self.inner.lock();
            if inner.embed.is_some() {
                inner.rest_embed(false);
                drop(inner);
                return self.publish();
            }
            let waiting = std::mem::take(&mut inner.owes_next) && inner.playing.is_none();
            if waiting {
                inner.state = PlayState::Stopped;
                inner.position = (0.0, now_ms(), false);
            }
            waiting
        };
        if waiting { self.publish() } else { self.engine.pause() }
    }

    pub fn stop(&self) {
        self.load_ticket.fetch_add(1, Ordering::SeqCst);
        self.engine.stop();
        {
            let mut inner = self.inner.lock();
            self.count_play(&mut inner);
            inner.playing = None;
            inner.prepared = None;
            inner.owes_next = false;
            inner.embed = None;
            inner.track = None;
            inner.info = None;
            inner.state = PlayState::Stopped;
            inner.position = (0.0, now_ms(), false);
        }
        (self.notify)(Notice::TrackChanged(None));
        self.publish();
    }

    pub fn next(self: &Arc<Self>) {
        let (entry, wait) = {
            let mut inner = self.inner.lock();
            let entry = inner.queue.skip_next();
            // Nothing follows yet, but it is on its way.
            let wait = entry.is_none() && inner.is_finding();
            if wait {
                self.leave_track(&mut inner, 0.0);
                inner.owes_next = true;
            }
            (entry, wait)
        };
        match entry {
            Some(entry) => self.load(entry, 0.0, true),
            None if wait => {
                self.engine.stop();
                self.publish();
            }
            None => self.pause(),
        }
    }

    /// Restarts the track, or goes back one if it has only just begun.
    pub fn previous(self: &Arc<Self>) {
        let entry = {
            let mut inner = self.inner.lock();
            if inner.position_now() > 3.0 { None } else { inner.queue.skip_previous() }
        };
        match entry {
            Some(entry) => self.load(entry, 0.0, true),
            None => self.seek(0.0),
        }
    }

    pub fn seek(&self, secs: f64) {
        if !secs.is_finite() {
            return;
        }
        {
            let mut inner = self.inner.lock();
            if inner.restored_at.is_some() {
                inner.restored_at = Some(secs.max(0.0));
                inner.position = (secs.max(0.0), now_ms(), false);
                drop(inner);
                return self.publish();
            }
            if inner.embed.is_some() {
                inner.accumulate_heard();
                let moving = inner.position.2;
                let end = inner.duration().unwrap_or(f64::MAX);
                inner.position = (secs.clamp(0.0, end), now_ms(), moving);
                inner.embed.iter_mut().for_each(|e| e.seeks += 1);
                drop(inner);
                return self.publish();
            }
        }
        self.engine.seek(secs);
    }

    pub fn seek_by(&self, delta: f64) {
        let now = self.inner.lock().position_now();
        self.seek((now + delta).max(0.0));
    }

    pub fn set_volume(&self, volume: f32) {
        let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { return };
        self.set_levels(|l| *l = Levels { volume, muted: false });
    }

    pub fn change_volume(&self, delta: f32) {
        let volume = self.inner.lock().levels.volume;
        self.set_volume(volume + delta);
    }

    pub fn set_muted(&self, muted: bool) {
        self.set_levels(|l| l.muted = muted);
    }

    fn set_levels(&self, change: impl FnOnce(&mut Levels)) {
        let levels = {
            let mut inner = self.inner.lock();
            change(&mut inner.levels);
            inner.levels.clone()
        };
        self.engine.set_volume(if levels.muted { 0.0 } else { levels.volume });
        self.publish();
    }

    pub fn set_speed(&self, speed: f32) {
        if speed.is_finite() {
            let speed = speed.clamp(0.25, 3.0);
            self.inner.lock().speed = speed;
            self.engine.set_speed(speed);
            self.publish();
        }
    }

    pub fn set_visualizing(&self, on: bool) {
        self.engine.set_tap(on);
    }

    /// Passes changed audio settings on to the engine.
    pub fn apply_audio_settings(self: &Arc<Self>, old: &crate::settings::Audio) {
        let new = self.settings.get().audio.clone();
        if new.equalizer != old.equalizer {
            self.engine.set_equalizer(new.equalizer);
        }
        if new.crossfade_secs != old.crossfade_secs {
            self.engine.set_crossfade(new.crossfade_secs);
        }
        if new.output_device != old.output_device {
            self.engine.set_device(new.output_device.clone());
        }
        if (new.replay_gain, new.replay_gain_preamp_db) != (old.replay_gain, old.replay_gain_preamp_db) {
            // Affects the next track; prepare it again with the new gain.
            self.inner.lock().prepared = None;
            self.prepare_next();
        }
    }

    pub fn shutdown(&self) {
        {
            let mut inner = self.inner.lock();
            self.count_play(&mut inner);
            let _ = state::set(&self.db, "levels", &inner.levels);
        }
        self.save_session();
        self.engine.shutdown();
    }

    // --------------------------------------------------------------- loading

    /// Ends the current track to make way for one that is not ready yet.
    /// Returns the ticket that says whether it is still wanted once it is.
    fn leave_track(&self, inner: &mut Inner, at: f64) -> u64 {
        self.count_play(inner);
        inner.restored_at = None;
        inner.owes_next = false;
        inner.playing = None;
        inner.prepared = None;
        inner.prepared_info = None;
        inner.info = None;
        inner.embed = None;
        inner.state = PlayState::Loading;
        inner.position = (at, now_ms(), false);
        self.load_ticket.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn load(self: &Arc<Self>, entry: Entry, at: f64, play: bool) {
        // Silence the old track right away; finding the new one takes time.
        let ticket = self.leave_track(&mut self.inner.lock(), at);
        self.engine.stop();
        let me = self.clone();
        self.runtime.spawn(async move {
            let result = me.item_for(entry).await;
            if me.load_ticket.load(Ordering::SeqCst) != ticket {
                return;
            }
            match result {
                Ok((track, ready)) => {
                    {
                        let mut inner = me.inner.lock();
                        let id = match &ready {
                            Ready::Sound(item) => item.id,
                            Ready::Page(id) => *id,
                        };
                        inner.playing = Some((id, entry));
                        inner.track = Some(track.clone());
                        inner.heard_ms = 0;
                        inner.counted = false;
                        if let Ready::Page(id) = ready {
                            inner.embed = Some(Embed {
                                id,
                                provider: track.provider.clone(),
                                provider_ref: track.provider_ref.clone(),
                                playing: play,
                                seeks: 0,
                            });
                            // Without a window it waits until there is one.
                            if !(play && inner.stage.is_seen()) {
                                inner.state = PlayState::Paused;
                            }
                        }
                    }
                    (me.notify)(Notice::TrackChanged(Some(Box::new(track))));
                    me.publish();
                    if let Ready::Sound(item) = ready {
                        me.engine.load(item, at, play);
                    }
                    me.prepare_next();
                    me.top_up();
                }
                Err(e) => me.skip_unplayable(e.to_string()),
            }
        });
    }

    /// Looks the track up and asks its source for an address.
    async fn item_for(&self, entry: Entry) -> Result<(Track, Ready)> {
        let (db, settings) = (self.db.clone(), self.settings.get());
        let (track, rg) = blocking(move || {
            let track = tracks::get(&db, entry.track_id)?
                .ok_or_else(|| Error::NotFound("That track".into()))?;
            Ok((track, tracks::replay_gain(&db, entry.track_id)?))
        })
        .await?;
        if track.availability == Availability::Embedded {
            self.resolver.may_embed(&track)?;
            return Ok((track, Ready::Page(self.next_play_id.fetch_add(1, Ordering::SeqCst))));
        }
        let locator = if track.provider == LOCAL {
            Locator::File(PathBuf::from(&track.provider_ref))
        } else {
            self.resolver.resolve(&track).await?
        };
        let audio = &settings.audio;
        let gain = match audio.replay_gain {
            ReplayGainMode::Off => 1.0,
            ReplayGainMode::Track => {
                replay_gain(rg.track_gain.or(rg.album_gain), rg.track_peak, audio.replay_gain_preamp_db)
            }
            ReplayGainMode::Album => {
                let peak = rg.album_peak.or(rg.track_peak);
                replay_gain(rg.album_gain.or(rg.track_gain), peak, audio.replay_gain_preamp_db)
            }
        };
        let id = self.next_play_id.fetch_add(1, Ordering::SeqCst);
        Ok((track, Ready::Sound(PlayItem { id, locator, gain })))
    }

    /// Gets the following track ready, so it can start without a gap.
    fn prepare_next(self: &Arc<Self>) {
        let next = {
            let mut inner = self.inner.lock();
            // The source's own player says when it is done; nothing can follow
            // it without a gap.
            if inner.playing.is_none() || inner.embed.is_some() {
                return;
            }
            let next = inner.queue.peek_next();
            if next.is_some() && next == inner.prepared.map(|(_, e)| e) {
                return;
            }
            inner.prepared = None;
            inner.prepared_info = None;
            next
        };
        let Some(next) = next else { return self.engine.set_next(None) };
        let ticket = self.load_ticket.load(Ordering::SeqCst);
        let me = self.clone();
        self.runtime.spawn(async move {
            let item = me.item_for(next).await;
            let mut inner = me.inner.lock();
            // The queue may have changed while the source was answering.
            if me.load_ticket.load(Ordering::SeqCst) != ticket
                || inner.queue.peek_next() != Some(next)
                || inner.prepared.is_some()
            {
                return;
            }
            match item {
                Ok((_, Ready::Page(_))) => me.engine.set_next(None),
                Ok((_, Ready::Sound(item))) => {
                    inner.prepared = Some((item.id, next));
                    me.engine.set_next(Some(item));
                }
                // It is tried again, and reported, when its turn comes.
                Err(e) => {
                    tracing::debug!("next track could not be prepared: {e}");
                    me.engine.set_next(None);
                }
            }
        });
    }

    fn skip_unplayable(self: &Arc<Self>, message: String) {
        let next = {
            let mut inner = self.inner.lock();
            inner.failures += 1;
            inner.embed = None;
            inner.state = PlayState::Stopped;
            let title = inner
                .queue
                .current()
                .and_then(|e| tracks::get(&self.db, e.track_id).ok().flatten())
                .map(|t| t.title);
            let text = match title {
                Some(title) => format!("Could not play \"{title}\". {message}"),
                None => message,
            };
            (self.notify)(Notice::Error(text));
            let give_up = inner.failures >= MAX_FAILURES || inner.queue.repeat == Repeat::One;
            if give_up { None } else { inner.queue.peek_next().and_then(|e| inner.queue.select(e.uid)) }
        };
        match next {
            Some(entry) => self.load(entry, 0.0, true),
            None => self.publish(),
        }
    }

    // ---------------------------------------------------------------- events

    /// The source's own player reports what it is doing.
    pub fn on_report(self: &Arc<Self>, id: u64, report: Report) {
        let mut inner = self.inner.lock();
        if inner.embed.as_ref().is_none_or(|e| e.id != id) {
            return;
        }
        match report {
            Report::Now { state, secs, duration_secs, by_hand } => {
                let secs = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
                inner.accumulate_heard();
                inner.position = (secs, now_ms(), state == PlayState::Playing);
                inner.state = state;
                if state == PlayState::Playing {
                    inner.failures = 0;
                }
                if by_hand {
                    inner.embed.iter_mut().for_each(|e| e.playing = state == PlayState::Playing);
                }
                // Links do not come with a length; the player knows it.
                let length = duration_secs.filter(|d| d.is_finite() && *d > 0.0).map(|d| (d * 1000.0) as i64);
                let learned = match (&mut inner.track, length) {
                    (Some(track), Some(ms)) if track.duration_ms.is_none() => {
                        track.duration_ms = Some(ms);
                        Some(track.clone())
                    }
                    _ => None,
                };
                drop(inner);
                self.publish();
                if let Some(track) = learned {
                    let db = self.db.clone();
                    self.runtime.spawn_blocking(move || {
                        if let Err(e) = db.write(|tx| tracks::upsert_online(tx, &track)) {
                            tracing::warn!("could not save a length: {e}");
                        }
                    });
                }
            }
            Report::Finished => {
                drop(inner);
                self.on_finished();
            }
            Report::Failed { message } => {
                drop(inner);
                self.skip_unplayable(message);
            }
        }
    }

    /// Ends a track that needs the source's own player, for when that may not be
    /// contacted any more.
    pub fn close_embed(&self, of: Option<&str>) {
        if self.inner.lock().embed.as_ref().is_some_and(|e| of.is_none_or(|id| e.provider == id)) {
            self.stop();
        }
    }

    /// Whether the page with a source's own player is on show.
    pub fn set_stage(&self, on: bool) {
        self.change_stage(|stage| stage.page = on);
    }

    /// The page itself is not told when its window is minimised.
    pub fn set_minimized(&self, on: bool) {
        self.change_stage(|stage| stage.minimized = on);
    }

    fn change_stage(&self, change: impl FnOnce(&mut Stage)) {
        let mut inner = self.inner.lock();
        let before = inner.stage.is_seen();
        change(&mut inner.stage);
        let seen = inner.stage.is_seen();
        if seen == before || inner.embed.as_ref().is_none_or(|e| !e.playing) {
            return;
        }
        // It carries on by itself when it can be seen again.
        if seen {
            inner.state = PlayState::Loading;
        } else {
            inner.rest_embed(true);
        }
        drop(inner);
        self.publish();
    }

    fn on_event(self: &Arc<Self>, event: Event) {
        // The engine is silent while a source's own player has the track. What
        // it still says is about the one before.
        let old = matches!(event, Event::State(_) | Event::Finished { .. } | Event::Started { .. });
        if old && self.inner.lock().embed.is_some() {
            return;
        }
        match event {
            Event::State(state) => {
                let mut inner = self.inner.lock();
                // While a new track is being looked up, the engine reports
                // that the old one stopped. The UI should keep the spinner.
                if inner.playing.is_none() && inner.state == PlayState::Loading {
                    return;
                }
                inner.state = state;
                if state == PlayState::Playing {
                    inner.failures = 0;
                }
                drop(inner);
                self.publish();
            }
            Event::Position { id, secs, speed: _, moving } => {
                let mut inner = self.inner.lock();
                if inner.playing.is_none_or(|(playing, _)| playing != id) {
                    return;
                }
                inner.accumulate_heard();
                inner.position = (secs, now_ms(), moving);
                drop(inner);
                self.publish();
            }
            Event::Info { id, info } => {
                let mut inner = self.inner.lock();
                if inner.playing.is_some_and(|(playing, _)| playing == id) {
                    inner.info = Some(info);
                    drop(inner);
                    self.publish();
                } else if inner.prepared.is_some_and(|(prepared, _)| prepared == id) {
                    inner.prepared_info = Some(info);
                }
            }
            Event::Started { id } => self.on_started(id),
            Event::Finished { .. } => self.on_finished(),
            Event::Failed { id, message } => self.on_failed(id, message),
            Event::Device { name, sample_rate } => {
                self.inner.lock().device = Some((name, sample_rate));
                self.publish();
            }
            Event::DeviceFailed(message) => {
                self.inner.lock().device = None;
                (self.notify)(Notice::Error(message));
                self.publish();
            }
            Event::Tap(slot) => {
                if let Some(tap) = slot.lock().take() {
                    (self.on_tap)(tap);
                }
            }
        }
    }

    /// The engine moved on to the prepared track by itself.
    fn on_started(self: &Arc<Self>, id: u64) {
        let entry = {
            let mut inner = self.inner.lock();
            let Some((_, entry)) = inner.prepared.filter(|(prepared, _)| *prepared == id) else {
                return;
            };
            self.count_play(&mut inner);
            inner.playing = Some((id, entry));
            inner.prepared = None;
            inner.info = inner.prepared_info.take();
            inner.queue.select(entry.uid);
            inner.position = (0.0, now_ms(), true);
            inner.heard_ms = 0;
            inner.counted = false;
            entry
        };
        let track = tracks::get(&self.db, entry.track_id).ok().flatten();
        self.inner.lock().track = track.clone();
        (self.notify)(Notice::TrackChanged(track.map(Box::new)));
        self.publish();
        self.prepare_next();
        self.top_up();
    }

    fn on_finished(self: &Arc<Self>) {
        let next = {
            let mut inner = self.inner.lock();
            inner.accumulate_heard();
            self.count_play(&mut inner);
            inner.playing = None;
            inner.embed = None;
            // Normally nothing is left. If preparing the next track failed,
            // this is its turn to be tried properly.
            let next = inner.queue.peek_next();
            if next.is_none() {
                inner.owes_next = inner.is_finding();
                inner.state = if inner.owes_next { PlayState::Loading } else { PlayState::Stopped };
                inner.position = (0.0, now_ms(), false);
            }
            next.and_then(|e| inner.queue.select(e.uid))
        };
        match next {
            Some(entry) => self.load(entry, 0.0, true),
            None => self.publish(),
        }
    }

    fn on_failed(self: &Arc<Self>, id: u64, message: String) {
        let is_current = {
            let mut inner = self.inner.lock();
            if let Some((_, entry)) = inner.prepared.filter(|(prepared, _)| *prepared == id) {
                // The prepared track broke as it was about to begin.
                inner.queue.select(entry.uid);
                inner.prepared = None;
                true
            } else {
                inner.playing.is_some_and(|(playing, _)| playing == id)
            }
        };
        if is_current {
            self.skip_unplayable(message);
        }
    }

    /// Records a play once half the track, or four minutes, has been heard.
    fn count_play(&self, inner: &mut Inner) {
        inner.accumulate_heard();
        let Some((_, entry)) = inner.playing else { return };
        if inner.counted || !self.settings.get().privacy.save_play_history {
            return;
        }
        let half = inner.duration().map_or(30_000, |d| (d * 500.0) as i64);
        if inner.heard_ms >= half.clamp(1_000, 240_000) {
            inner.counted = true;
            let (db, heard) = (self.db.clone(), inner.heard_ms);
            self.runtime.spawn_blocking(move || {
                if let Err(e) = history::record_play(&db, entry.track_id, heard) {
                    tracing::warn!("could not record a play: {e}");
                }
            });
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let inner = self.inner.lock();
        Snapshot {
            state: inner.state,
            track: inner.track.clone(),
            uid: inner.queue.current().map(|e| e.uid),
            position_secs: inner.position.0,
            at_ms: inner.position.1,
            moving: inner.position.2,
            duration_secs: inner.duration(),
            speed: inner.speed,
            volume: inner.levels.volume,
            muted: inner.levels.muted,
            shuffle: inner.queue.is_shuffled(),
            repeat: inner.queue.repeat,
            queue_index: inner.queue.current_index(),
            queue_length: inner.queue.len(),
            queue_version: inner.queue_version,
            similar_to: inner.station.as_ref().map(|s| s.title.clone()),
            finding_similar: inner.is_finding(),
            info: inner.info.clone(),
            embed: inner.embed.clone().map(|e| Embed { playing: e.playing && inner.stage.is_seen(), ..e }),
            output_device: inner.device.as_ref().map(|d| d.0.clone()),
            output_rate: inner.device.as_ref().map(|d| d.1),
        }
    }

    /// Re-reads the current track, e.g. after its tags or heart changed.
    pub fn refresh_track(&self) {
        let id = self.inner.lock().track.as_ref().and_then(|t| t.id);
        if let Some(Ok(track)) = id.map(|id| tracks::get(&self.db, id)) {
            self.inner.lock().track = track;
            self.publish();
        }
    }

    fn publish(&self) {
        (self.notify)(Notice::Snapshot(Box::new(self.snapshot())));
    }
}

impl Inner {
    fn is_finding(&self) -> bool {
        self.station.as_ref().is_some_and(|s| s.finding)
    }

    /// Pauses the source's own player where it is.
    fn rest_embed(&mut self, wants_more: bool) {
        self.accumulate_heard();
        self.position.2 = false;
        self.state = PlayState::Paused;
        self.embed.iter_mut().for_each(|e| e.playing = wants_more);
    }

    fn position_now(&self) -> f64 {
        let (secs, at, moving) = self.position;
        if moving { secs + (now_ms() - at) as f64 / 1000.0 * self.speed as f64 } else { secs }
    }

    fn duration(&self) -> Option<f64> {
        let track = self.track.as_ref()?;
        if track.availability == Availability::Live {
            return None;
        }
        self.info
            .as_ref()
            .and_then(|i| i.duration_secs)
            .or(track.duration_ms.map(|ms| ms as f64 / 1000.0))
    }

    /// Adds the time since the last position report, if music was playing.
    fn accumulate_heard(&mut self) {
        let (_, at, moving) = self.position;
        if moving {
            let now = now_ms();
            let secs = self.position_now();
            self.heard_ms += (now - at).max(0);
            self.position = (secs, now, moving);
        }
    }
}
