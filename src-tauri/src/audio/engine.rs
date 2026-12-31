//! The playback engine.
//!
//! A single thread owns the output device and up to three voices: the current
//! track, the prepared next one and, during a crossfade, the previous one. It
//! sleeps between refills and is fully idle while paused.

use super::decoder::StreamInfo;
use super::dsp::equalizer::EqualizerSettings;
use super::output::{Output, StreamProblem, Tap};
use super::source::{Locator, SourceOpener};
use super::voice::{Pull, Voice, VoiceConfig};
use crate::error::{Error, Result};
use crossbeam_channel::{Receiver, Select, Sender, unbounded};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MIX_FRAMES: usize = 1024;
/// Longest nap while playing. The buffer holds four times as much.
const REFILL: Duration = Duration::from_millis(250);

/// Something to play. `id` is the caller's own handle for it, and must be
/// different every time, even when the same file is played twice in a row.
#[derive(Debug, Clone)]
pub struct PlayItem {
    pub id: u64,
    pub locator: Locator,
    /// Linear volume correction, e.g. from ReplayGain.
    pub gain: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayState {
    Stopped,
    /// Waiting for the disk or the network.
    Loading,
    Playing,
    Paused,
}

pub enum Event {
    State(PlayState),
    /// This item is now the one being heard.
    Started { id: u64 },
    /// Technical facts about an item, once known.
    Info { id: u64, info: StreamInfo },
    /// The playhead jumped, or playback started or stopped at `secs`.
    /// Between these events the position advances steadily.
    Position { id: u64, secs: f64, speed: f32, moving: bool },
    /// The last item ended and nothing follows it.
    Finished { id: u64 },
    Failed { id: u64, message: String },
    /// The output device changed, or could not be opened.
    Device { name: String, sample_rate: u32 },
    DeviceFailed(String),
    /// Fresh source of audio for the visualiser.
    Tap(Arc<parking_lot::Mutex<Option<Tap>>>),
}

enum Command {
    Load { item: PlayItem, secs: f64, play: bool },
    SetNext(Option<PlayItem>),
    Play,
    Pause,
    Stop,
    Seek(f64),
    Volume(f32),
    Speed(f32),
    Equalizer(EqualizerSettings),
    Crossfade(f32),
    Device(String),
    Tap(bool),
    Problem(StreamProblem),
    Shutdown,
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub device_id: String,
    pub equalizer: EqualizerSettings,
    pub crossfade_secs: f32,
    pub volume: f32,
    pub speed: f32,
}

/// Handle used by the rest of the app. Every call returns immediately.
#[derive(Clone)]
pub struct Engine {
    tx: Sender<Command>,
}

impl Engine {
    pub fn start(
        opener: Arc<dyn SourceOpener>,
        config: EngineConfig,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Result<Self> {
        let (tx, rx) = unbounded();
        let problems = tx.clone();
        std::thread::Builder::new().name("audio-engine".into()).spawn(move || {
            Core {
                opener,
                config,
                emit: Box::new(on_event),
                rx,
                problems,
                output: None,
                current: None,
                next: None,
                fading: None,
                segments: VecDeque::new(),
                playing: false,
                state: PlayState::Stopped,
                tap: false,
                eq_pending: false,
                mix: Vec::with_capacity(MIX_FRAMES * 4),
                fade_buf: Vec::with_capacity(MIX_FRAMES * 4),
                reopen_at: None,
            }
            .run()
        })?;
        Ok(Self { tx })
    }

    fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }

    pub fn load(&self, item: PlayItem, secs: f64, play: bool) {
        self.send(Command::Load { item, secs, play });
    }

    /// Prepares the item that follows, for gapless playback and crossfades.
    pub fn set_next(&self, item: Option<PlayItem>) {
        self.send(Command::SetNext(item));
    }

    pub fn play(&self) {
        self.send(Command::Play);
    }

    pub fn pause(&self) {
        self.send(Command::Pause);
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    pub fn seek(&self, secs: f64) {
        self.send(Command::Seek(secs));
    }

    /// `level` is the slider position from 0 to 1.
    pub fn set_volume(&self, level: f32) {
        self.send(Command::Volume(level));
    }

    pub fn set_speed(&self, speed: f32) {
        self.send(Command::Speed(speed));
    }

    pub fn set_equalizer(&self, settings: EqualizerSettings) {
        self.send(Command::Equalizer(settings));
    }

    pub fn set_crossfade(&self, secs: f32) {
        self.send(Command::Crossfade(secs));
    }

    pub fn set_device(&self, id: String) {
        self.send(Command::Device(id));
    }

    pub fn set_tap(&self, on: bool) {
        self.send(Command::Tap(on));
    }

    pub fn shutdown(&self) {
        self.send(Command::Shutdown);
    }
}

/// A cubic curve makes the slider feel even to the ear.
fn volume_gain(level: f32) -> f32 {
    level.clamp(0.0, 1.0).powi(3)
}

struct Track {
    item: PlayItem,
    voice: Voice,
    start_secs: f64,
    info_sent: bool,
}

/// Marks where in the output an item begins, so the UI changes track when
/// the listener hears it and not when it was decoded.
struct Segment {
    item: PlayItem,
    from_frame: u64,
    start_secs: f64,
    speed: f32,
}

struct Fade {
    track: Track,
    done: usize,
    length: usize,
}

struct Core {
    opener: Arc<dyn SourceOpener>,
    config: EngineConfig,
    emit: Box<dyn Fn(Event) + Send>,
    rx: Receiver<Command>,
    problems: Sender<Command>,
    output: Option<Output>,
    current: Option<Track>,
    next: Option<Track>,
    fading: Option<Fade>,
    segments: VecDeque<Segment>,
    playing: bool,
    state: PlayState,
    tap: bool,
    eq_pending: bool,
    mix: Vec<f32>,
    fade_buf: Vec<f32>,
    /// When to try a lost device again.
    reopen_at: Option<Instant>,
}

impl Core {
    fn run(mut self) {
        loop {
            let command = self.wait();
            match command {
                Some(Command::Shutdown) => return,
                Some(command) => self.handle(command),
                None => {}
            }
            // Handle everything already queued before doing any mixing, so a
            // dragged slider does not cause one refill per step.
            while let Ok(command) = self.rx.try_recv() {
                if matches!(command, Command::Shutdown) {
                    return;
                }
                self.handle(command);
            }
            self.tick();
        }
    }

    /// Sleeps until a command arrives, a voice has audio, or it is time to
    /// refill. Without a track it sleeps until a command.
    fn wait(&self) -> Option<Command> {
        let suspending = self.output.as_ref().is_some_and(|o| !self.playing && !o.is_suspended());
        let timeout = if suspending {
            Some(Duration::from_millis(20))
        } else if self.reopen_at.is_some() {
            Some(Duration::from_secs(1))
        } else if self.playing && self.current.is_some() || self.is_draining() {
            Some(self.time_to_next_event())
        } else {
            None
        };

        let mut select = Select::new();
        let commands = select.recv(&self.rx);
        let waits: Vec<_> = [&self.current, &self.next]
            .into_iter()
            .flatten()
            .filter(|t| !t.voice.is_ready() && t.voice.failure().is_none())
            .chain(self.starving())
            .map(|t| t.voice.wait_handle())
            .collect();
        for wait in &waits {
            wait.register(&mut select);
        }
        let ready = match timeout {
            Some(t) => select.ready_timeout(t).ok(),
            None => Some(select.ready()),
        };
        if ready == Some(commands) { self.rx.try_recv().ok() } else { None }
    }

    /// The current track, when the buffer has room but no audio is ready.
    fn starving(&self) -> Option<&Track> {
        let output = self.output.as_ref()?;
        (self.playing && output.space() > output.sample_rate as usize / 2).then_some(self.current.as_ref()?)
    }

    /// Until the buffer needs filling or the next track becomes audible.
    fn time_to_next_event(&self) -> Duration {
        let Some(output) = &self.output else { return REFILL };
        let played = output.played();
        let boundary = self
            .segments
            .get(1)
            .map(|s| s.from_frame)
            .or_else(|| self.is_draining().then(|| output.written()));
        match boundary {
            Some(frame) => {
                let secs = frame.saturating_sub(played) as f64 / output.sample_rate as f64;
                Duration::from_secs_f64(secs).clamp(Duration::from_millis(5), REFILL)
            }
            None => REFILL,
        }
    }

    /// Everything is decoded and only the buffer is left to play.
    fn is_draining(&self) -> bool {
        self.playing && self.current.is_none() && !self.segments.is_empty()
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Load { item, secs, play } => self.load(item, secs, play),
            Command::SetNext(item) => self.set_next(item),
            Command::Play => self.play(),
            Command::Pause => self.pause(),
            Command::Stop => self.stop(),
            Command::Seek(secs) => self.seek(secs),
            Command::Volume(level) => {
                self.config.volume = level;
                if let Some(output) = &self.output {
                    output.set_volume(volume_gain(level));
                }
            }
            Command::Speed(speed) => {
                let speed = if speed.is_finite() { speed.clamp(0.25, 3.0) } else { 1.0 };
                if (speed - self.config.speed).abs() > 0.001 {
                    let at = self.position();
                    self.config.speed = speed;
                    // Audio already in the buffer has the old speed.
                    if let Some((_, secs)) = at {
                        self.seek(secs);
                    }
                }
            }
            Command::Equalizer(settings) => {
                self.config.equalizer = settings;
                self.eq_pending = true;
            }
            Command::Crossfade(secs) => self.config.crossfade_secs = secs,
            Command::Device(id) => {
                if id != self.config.device_id {
                    self.config.device_id = id;
                    self.reopen();
                }
            }
            Command::Tap(on) => {
                self.tap = on;
                if let Some(output) = &self.output {
                    output.set_tap(on);
                }
            }
            Command::Problem(StreamProblem::Lost(message)) => {
                tracing::warn!("audio device lost: {message}");
                self.reopen();
            }
            Command::Shutdown => {}
        }
    }

    // ------------------------------------------------------------- the device

    fn ensure_output(&mut self) -> bool {
        if self.output.is_some() {
            return true;
        }
        let problems = self.problems.clone();
        let opened = Output::open(&self.config.device_id, &self.config.equalizer, move |p| {
            let _ = problems.send(Command::Problem(p));
        });
        match opened {
            Ok((output, tap)) => {
                output.set_volume(volume_gain(self.config.volume));
                output.set_tap(self.tap);
                (self.emit)(Event::Device {
                    name: output.device_name.clone(),
                    sample_rate: output.sample_rate,
                });
                (self.emit)(Event::Tap(Arc::new(parking_lot::Mutex::new(Some(tap)))));
                self.output = Some(output);
                self.reopen_at = None;
                true
            }
            Err(e) => {
                tracing::warn!("could not open the sound device: {e}");
                (self.emit)(Event::DeviceFailed(e.to_string()));
                false
            }
        }
    }

    /// Opens the device again and continues from the same position. Voices
    /// restart because the new device may use another sample rate.
    fn reopen(&mut self) {
        let resume = self.audible_item().zip(self.position().map(|(_, secs)| secs));
        let next = self.next.take().map(|t| t.item).or_else(|| {
            // The next track may already have been playing into the buffer.
            let audible = self.segments.front()?.item.id;
            self.current.as_ref().filter(|c| c.item.id != audible).map(|c| c.item.clone())
        });
        let was_playing = self.playing;
        self.output = None;
        self.clear_voices();
        let Some((item, secs)) = resume else { return };
        self.load(item, secs, was_playing);
        self.set_next(next);
    }

    // ---------------------------------------------------------------- control

    fn voice(&self, item: &PlayItem, secs: f64) -> Track {
        let config = VoiceConfig {
            output_rate: self.output.as_ref().map_or(48_000, |o| o.sample_rate),
            speed: self.config.speed,
            gain: item.gain,
            start_secs: secs,
        };
        Track {
            voice: Voice::spawn(self.opener.clone(), item.locator.clone(), config),
            item: item.clone(),
            start_secs: secs,
            info_sent: false,
        }
    }

    fn clear_voices(&mut self) {
        self.current = None;
        self.next = None;
        self.fading = None;
        self.segments.clear();
    }

    fn load(&mut self, item: PlayItem, secs: f64, play: bool) {
        self.clear_voices();
        self.playing = play;
        if !self.ensure_output() {
            // Keep the track, so playback resumes when a device appears.
            self.reopen_at.get_or_insert(Instant::now() + Duration::from_secs(2));
        }
        if let Some(output) = &mut self.output {
            output.restart_feed();
        }
        self.current = Some(self.voice(&item, secs));
        self.segments.push_back(Segment {
            item: item.clone(),
            from_frame: 0,
            start_secs: secs,
            speed: self.config.speed,
        });
        (self.emit)(Event::Started { id: item.id });
        self.emit_position(false);
        self.set_state(PlayState::Loading);
    }

    fn set_next(&mut self, item: Option<PlayItem>) {
        // The upcoming track may already be mixed into the buffer. If it is
        // still the right one there is nothing to do.
        if let (Some(item), Some(current)) = (&item, &self.current)
            && self.segments.front().is_some_and(|s| s.item.id != current.item.id)
            && current.item.id == item.id
        {
            return;
        }
        match (&item, &self.next) {
            (Some(item), Some(next))
                if next.item.id == item.id && next.item.locator == item.locator => {}
            (Some(item), _) => {
                let track = self.voice(item, 0.0);
                self.next = Some(track);
            }
            (None, _) => self.next = None,
        }
    }

    fn play(&mut self) {
        if self.current.is_none() && self.segments.is_empty() {
            return;
        }
        self.playing = true;
        if self.output.is_none() {
            self.reopen();
        }
    }

    fn pause(&mut self) {
        if !self.playing {
            return;
        }
        self.playing = false;
        if let Some(output) = &mut self.output {
            output.pause();
        }
        self.set_state(PlayState::Paused);
        self.emit_position(false);
    }

    fn stop(&mut self) {
        self.playing = false;
        self.clear_voices();
        if let Some(output) = &mut self.output {
            output.pause();
            output.restart_feed();
        }
        self.set_state(PlayState::Stopped);
    }

    fn seek(&mut self, secs: f64) {
        let Some(audible) = self.audible_item() else { return };
        let secs = secs.max(0.0);
        let can_reuse = self.fading.is_none()
            && self.current.as_ref().is_some_and(|c| c.item.id == audible.id && c.voice.failure().is_none());
        if !can_reuse {
            // The next track had begun to play into the buffer. Go back to
            // the one being heard, and queue the other again.
            let next = self
                .current
                .take()
                .filter(|c| c.item.id != audible.id)
                .or(self.next.take())
                .map(|t| t.item);
            let play = self.playing;
            self.load(audible, secs, play);
            self.set_next(next);
            return;
        }

        let current = self.current.as_mut().expect("checked above");
        let secs = match current.voice.info.as_ref() {
            Some(info) if !info.seekable => return,
            Some(info) => info.duration_secs.map_or(secs, |d| secs.min(d)),
            None => secs,
        };
        current.voice.seek(secs, self.config.speed);
        current.start_secs = secs;
        self.segments.clear();
        self.segments.push_back(Segment {
            item: audible,
            from_frame: 0,
            start_secs: secs,
            speed: self.config.speed,
        });
        if let Some(output) = &mut self.output {
            output.restart_feed();
        }
        self.emit_position(false);
        if self.playing {
            self.set_state(PlayState::Loading);
        }
    }

    // --------------------------------------------------------------- playing

    fn tick(&mut self) {
        if self.reopen_at.is_some_and(|t| Instant::now() >= t) {
            self.reopen_at = None;
            self.reopen();
        }
        if self.eq_pending
            && let Some(output) = &mut self.output
        {
            self.eq_pending = !output.set_equalizer(&self.config.equalizer);
        }
        self.report_info();
        self.fill();
        self.advance_segments();
        self.update_output();
    }

    fn report_info(&mut self) {
        for track in [&mut self.current, &mut self.next].into_iter().flatten() {
            track.voice.peek();
            if let (false, Some(info)) = (track.info_sent, &track.voice.info) {
                track.info_sent = true;
                (self.emit)(Event::Info { id: track.item.id, info: info.clone() });
            }
        }
        if let Some(message) = self.next.as_ref().and_then(|n| n.voice.failure()) {
            // Reported when its turn comes; the current track is unaffected.
            tracing::debug!("next track is not playable: {message}");
        }
    }

    /// Mixes audio into the output buffer until it is full or nothing more is
    /// ready.
    fn fill(&mut self) {
        loop {
            let Some(output) = &self.output else { return };
            if output.space() < MIX_FRAMES || self.current.is_none() {
                return;
            }
            self.maybe_start_crossfade();
            let current = self.current.as_mut().expect("checked above");
            self.mix.clear();
            match current.voice.pull(MIX_FRAMES, &mut self.mix) {
                Pull::Samples => {
                    self.blend_fade();
                    let output = self.output.as_mut().expect("checked above");
                    output.write(&self.mix);
                }
                Pull::Pending => return,
                Pull::End => self.current_ended(),
                Pull::Failed(message) => {
                    let id = current.item.id;
                    self.current = None;
                    self.fading = None;
                    // Let what is buffered play out, then report.
                    let nothing_heard = self.segments.back().is_some_and(|s| {
                        self.output.as_ref().is_some_and(|o| o.written() <= s.from_frame)
                    });
                    if nothing_heard {
                        self.segments.pop_back();
                    }
                    self.playing &= !self.segments.is_empty();
                    if self.segments.is_empty() {
                        self.next = None;
                        self.set_state(PlayState::Stopped);
                    }
                    (self.emit)(Event::Failed { id, message });
                    return;
                }
            }
        }
    }

    /// The current voice has no more audio: continue with the next one in the
    /// very next frame.
    fn current_ended(&mut self) {
        self.current = None;
        self.fading = None;
        if let Some(next) = self.next.take() {
            self.begin(next);
        }
    }

    fn begin(&mut self, track: Track) {
        let from_frame = self.output.as_ref().map_or(0, |o| o.written());
        self.segments.push_back(Segment {
            item: track.item.clone(),
            from_frame,
            start_secs: track.start_secs,
            speed: self.config.speed,
        });
        self.current = Some(track);
    }

    fn maybe_start_crossfade(&mut self) {
        let wanted = self.config.crossfade_secs as f64;
        if wanted < 0.1 || self.fading.is_some() {
            return;
        }
        let (Some(current), Some(next), Some(output)) = (&self.current, &self.next, &self.output) else {
            return;
        };
        let Some(duration) = current.voice.info.as_ref().and_then(|i| i.duration_secs) else { return };
        let next_is_short = next
            .voice
            .info
            .as_ref()
            .is_none_or(|i| i.duration_secs.is_none_or(|d| d < wanted * 2.0));
        if !next.voice.is_ready() || next.voice.failure().is_some() || next_is_short {
            return;
        }
        let rate = output.sample_rate as f64;
        let speed = self.config.speed as f64;
        let position = current.start_secs + current.voice.frames_out as f64 / rate * speed;
        let left = (duration - position) / speed;
        if left > wanted || left < 0.05 || duration < wanted * 2.0 {
            return;
        }
        let track = self.current.take().expect("checked above");
        let next = self.next.take().expect("checked above");
        self.fading = Some(Fade { track, done: 0, length: (left * rate) as usize });
        self.begin(next);
    }

    /// Adds the outgoing track under the incoming one with equal power.
    fn blend_fade(&mut self) {
        let Some(fade) = &mut self.fading else { return };
        self.fade_buf.clear();
        while self.fade_buf.len() < self.mix.len() {
            let missing = (self.mix.len() - self.fade_buf.len()) / 2;
            if fade.track.voice.pull(missing, &mut self.fade_buf) != Pull::Samples {
                break;
            }
        }
        self.fade_buf.resize(self.mix.len(), 0.0);
        for (new, old) in self.mix.chunks_exact_mut(2).zip(self.fade_buf.chunks_exact(2)) {
            let t = (fade.done as f32 / fade.length as f32).min(1.0) * std::f32::consts::FRAC_PI_2;
            let (up, down) = t.sin_cos();
            new[0] = new[0] * up + old[0] * down;
            new[1] = new[1] * up + old[1] * down;
            fade.done += 1;
        }
        if fade.done >= fade.length {
            self.fading = None;
        }
    }

    /// Announces tracks as they become audible, and the end of the queue.
    fn advance_segments(&mut self) {
        let Some(output) = &self.output else { return };
        let played = output.played();
        let mut moved = false;
        while self.segments.get(1).is_some_and(|s| s.from_frame <= played) {
            self.segments.pop_front();
            moved = true;
        }
        if moved {
            let id = self.segments[0].item.id;
            (self.emit)(Event::Started { id });
            self.emit_position(self.state == PlayState::Playing);
        }
        if self.is_draining() && played >= output.written() {
            let id = self.segments.pop_front().map_or(0, |s| s.item.id);
            self.playing = false;
            self.segments.clear();
            if let Some(output) = &mut self.output {
                output.pause();
            }
            self.set_state(PlayState::Stopped);
            (self.emit)(Event::Finished { id });
        }
    }

    /// Starts, stops or holds the device according to what is available.
    fn update_output(&mut self) {
        let Some(output) = &mut self.output else { return };
        if !self.playing {
            output.suspend_if_silent();
            if self.state == PlayState::Loading && self.current.as_ref().is_some_and(|c| c.voice.is_ready()) {
                self.set_state(PlayState::Paused);
            }
            return;
        }
        let buffered = output.written() - output.played();
        let enough = output.sample_rate as u64 / 20;
        let is_playing = self.state == PlayState::Playing;
        if !is_playing && (buffered >= enough || self.current.is_none() && buffered > 0) {
            if let Err(e) = output.play() {
                tracing::warn!("could not start the device: {e}");
                self.reopen_at = Some(Instant::now() + Duration::from_secs(1));
                return;
            }
            output.take_underruns();
            self.set_state(PlayState::Playing);
            self.emit_position(true);
        } else if is_playing && buffered == 0 && self.current.is_some() {
            // Ran dry, almost always because of a slow connection.
            tracing::debug!("buffering");
            output.pause();
            self.set_state(PlayState::Loading);
            self.emit_position(false);
        }
    }

    // -------------------------------------------------------------- reporting

    fn audible_item(&self) -> Option<PlayItem> {
        self.segments.front().map(|s| s.item.clone())
    }

    fn position(&self) -> Option<(u64, f64)> {
        let segment = self.segments.front()?;
        let frames = self
            .output
            .as_ref()
            .map_or(0, |o| o.played().saturating_sub(segment.from_frame));
        let rate = self.output.as_ref().map_or(48_000, |o| o.sample_rate) as f64;
        Some((segment.item.id, segment.start_secs + frames as f64 / rate * segment.speed as f64))
    }

    fn emit_position(&self, moving: bool) {
        if let Some((id, secs)) = self.position() {
            (self.emit)(Event::Position { id, secs, speed: self.config.speed, moving });
        }
    }

    fn set_state(&mut self, state: PlayState) {
        if self.state != state {
            self.state = state;
            (self.emit)(Event::State(state));
        }
    }
}

/// Converts a ReplayGain value to a linear gain that cannot clip.
pub fn replay_gain(gain_db: Option<f32>, peak: Option<f32>, preamp_db: f32) -> f32 {
    let Some(gain_db) = gain_db else { return 1.0 };
    let gain = super::dsp::db_to_gain((gain_db + preamp_db).clamp(-24.0, 24.0));
    match peak {
        Some(peak) if peak > 0.0 => gain.min(1.0 / peak),
        _ => gain.min(1.0_f32.max(super::dsp::db_to_gain(preamp_db))),
    }
}

impl From<StreamProblem> for Error {
    fn from(p: StreamProblem) -> Self {
        let StreamProblem::Lost(message) = p;
        Error::Audio(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_gain_never_clips() {
        assert_eq!(replay_gain(None, Some(0.9), 0.0), 1.0);
        assert!((replay_gain(Some(-6.0), Some(1.0), 0.0) - 0.501).abs() < 0.01);
        assert!((replay_gain(Some(6.0), Some(0.8), 0.0) - 1.25).abs() < 0.001);
        assert_eq!(replay_gain(Some(6.0), None, 0.0), 1.0);
    }

    #[test]
    fn volume_curve_reaches_both_ends() {
        assert_eq!(volume_gain(0.0), 0.0);
        assert_eq!(volume_gain(1.0), 1.0);
        assert_eq!(volume_gain(7.0), 1.0);
    }
}
