//! The sound card side: a cpal stream fed from a lock-free ring buffer.
//!
//! The callback runs on a real-time thread. It never allocates, locks or
//! logs; everything it needs arrives through ring buffers and atomics.

use super::dsp::Effect;
use super::dsp::equalizer::{Equalizer, EqualizerSettings};
use super::dsp::limiter::Limiter;
use crate::error::{Error, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// Frames processed at a time inside the callback.
const BLOCK: usize = 256;
/// Length of the fades that hide pauses and seeks.
const FADE_SECS: f32 = 0.012;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

pub fn devices() -> Vec<DeviceInfo> {
    let host = cpal::default_host();
    let default = host.default_output_device().and_then(|d| d.id().ok()).map(|id| id.to_string());
    let Ok(devices) = host.output_devices() else { return Vec::new() };
    devices
        .filter_map(|d| {
            let id = d.id().ok()?.to_string();
            let name = d.description().ok()?.name().to_owned();
            Some(DeviceInfo { is_default: default.as_ref() == Some(&id), id, name })
        })
        .collect()
}

/// A stretch of audio on its way to the callback. A seek replaces the whole
/// feed, so stale audio can never be heard after it.
struct Feed {
    audio: Consumer<f32>,
    /// Frames of this feed the sound card has taken.
    played: Arc<AtomicU64>,
}

/// State shared with the callback.
struct Shared {
    playing: AtomicBool,
    volume: AtomicU32,
    /// The callback has faded out and is only writing silence.
    silent: AtomicBool,
    underruns: AtomicU32,
    /// Someone is looking at the visualiser.
    tap: AtomicBool,
}

pub struct Output {
    stream: cpal::Stream,
    running: bool,
    shared: Arc<Shared>,
    feeds: Producer<Feed>,
    retired: Consumer<Feed>,
    equalizer: Producer<EqualizerSettings>,
    writer: Producer<f32>,
    played: Arc<AtomicU64>,
    written: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub device_name: String,
}

/// Audio copied out of the callback for the visualiser.
pub struct Tap {
    pub audio: Consumer<f32>,
    pub sample_rate: u32,
}

/// Why the stream needs attention.
#[derive(Debug, Clone)]
pub enum StreamProblem {
    /// The device went away or changed format; open it again.
    Lost(String),
}

fn ring_capacity(sample_rate: u32) -> usize {
    // One second: long enough that the engine can sleep, short enough that
    // setting changes are heard soon.
    sample_rate as usize * 2
}

fn audio_error(e: cpal::Error) -> Error {
    Error::Audio(match e.kind() {
        ErrorKind::DeviceBusy => "another app is using the sound device exclusively".into(),
        ErrorKind::DeviceNotAvailable => "the sound device is not connected".into(),
        _ => e.to_string(),
    })
}

impl Output {
    /// Opens `device_id`, or the Windows default when it is empty or gone.
    /// The device's own sample rate is used, because in shared mode Windows
    /// would otherwise resample a second time.
    pub fn open(
        device_id: &str,
        equalizer: &EqualizerSettings,
        on_problem: impl Fn(StreamProblem) + Send + 'static,
    ) -> Result<(Self, Tap)> {
        let host = cpal::default_host();
        let device = device_id
            .parse()
            .ok()
            .and_then(|id| host.device_by_id(&id))
            .or_else(|| host.default_output_device())
            .ok_or_else(|| Error::Audio("no sound device was found".into()))?;
        let supported = device.default_output_config().map_err(audio_error)?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let device_name =
            device.description().map(|d| d.name().to_owned()).unwrap_or_else(|_| "Speakers".into());

        let shared = Arc::new(Shared {
            playing: AtomicBool::new(false),
            volume: AtomicU32::new(1f32.to_bits()),
            silent: AtomicBool::new(true),
            underruns: AtomicU32::new(0),
            tap: AtomicBool::new(false),
        });
        let (writer, audio) = RingBuffer::new(ring_capacity(config.sample_rate));
        let played = Arc::new(AtomicU64::new(0));
        let (feeds, new_feeds) = RingBuffer::new(8);
        let (retired_tx, retired) = RingBuffer::new(16);
        let (eq_tx, eq_rx) = RingBuffer::new(32);
        let (tap_tx, tap_rx) = RingBuffer::new(config.sample_rate as usize / 2);

        let mut eq = Equalizer::new(config.sample_rate);
        eq.set(equalizer);
        let renderer = Renderer {
            shared: shared.clone(),
            feed: Feed { audio, played: played.clone() },
            new_feeds,
            retired: retired_tx,
            eq_updates: eq_rx,
            tap: tap_tx,
            equalizer: eq,
            limiter: Limiter::new(config.sample_rate),
            fade: 0.0,
            fade_step: 1.0 / (FADE_SECS * config.sample_rate as f32),
            volume: 1.0,
            block: [0.0; BLOCK * 2],
        };
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, config, renderer, on_problem),
            SampleFormat::I16 => build::<i16>(&device, config, renderer, on_problem),
            SampleFormat::I24 => build::<cpal::I24>(&device, config, renderer, on_problem),
            SampleFormat::I32 => build::<i32>(&device, config, renderer, on_problem),
            other => return Err(Error::Audio(format!("the device uses an unknown format ({other})"))),
        }
        .map_err(audio_error)?;

        let output = Self {
            stream,
            running: false,
            shared,
            feeds,
            retired,
            equalizer: eq_tx,
            writer,
            played,
            written: 0,
            sample_rate: config.sample_rate,
            channels: config.channels,
            device_name,
        };
        Ok((output, Tap { audio: tap_rx, sample_rate: config.sample_rate }))
    }

    /// Stereo frames that fit in the buffer right now.
    pub fn space(&self) -> usize {
        self.writer.slots() / 2
    }

    pub fn write(&mut self, stereo: &[f32]) {
        let (_, rest) = self.writer.push_partial_slice(stereo);
        debug_assert!(rest.is_empty(), "wrote more than space() allows");
        self.written += (stereo.len() - rest.len()) as u64 / 2;
    }

    /// Frames written since the last [`Self::restart_feed`].
    pub fn written(&self) -> u64 {
        self.written
    }

    pub fn played(&self) -> u64 {
        self.played.load(Ordering::Acquire)
    }

    /// Discards buffered audio. The callback fades out what it was playing
    /// and continues with whatever is written next.
    pub fn restart_feed(&mut self) {
        while self.retired.pop().is_ok() {}
        // Seeking repeatedly while suspended queues feeds that nothing picks
        // up. Wake the silent callback for a moment to clear them.
        if self.feeds.slots() < 4 && !self.running && self.stream.play().is_ok() {
            self.shared.silent.store(false, Ordering::Release);
            self.running = true;
        }
        let (writer, audio) = RingBuffer::new(ring_capacity(self.sample_rate));
        let played = Arc::new(AtomicU64::new(0));
        if self.feeds.push(Feed { audio, played: played.clone() }).is_ok() {
            self.writer = writer;
            self.played = played;
            self.written = 0;
        }
    }

    pub fn play(&mut self) -> Result<()> {
        self.shared.playing.store(true, Ordering::Release);
        self.shared.silent.store(false, Ordering::Release);
        if !self.running {
            self.stream.play().map_err(audio_error)?;
            self.running = true;
        }
        Ok(())
    }

    /// Starts the fade-out; call [`Self::suspend_if_silent`] a little later.
    pub fn pause(&mut self) {
        self.shared.playing.store(false, Ordering::Release);
    }

    /// Stops the device once the fade is over, which brings CPU use to zero.
    /// Returns true when there is nothing left to do.
    pub fn suspend_if_silent(&mut self) -> bool {
        if self.running && self.shared.silent.load(Ordering::Acquire) {
            if let Err(e) = self.stream.pause() {
                tracing::debug!("could not suspend the device: {e}");
            }
            self.running = false;
        }
        !self.running
    }

    pub fn is_suspended(&self) -> bool {
        !self.running
    }

    pub fn set_volume(&self, gain: f32) {
        self.shared.volume.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// Returns false when the queue is full, which happens while the device
    /// is suspended. The caller must try again later.
    pub fn set_equalizer(&mut self, settings: &EqualizerSettings) -> bool {
        self.equalizer.push(*settings).is_ok()
    }

    pub fn set_tap(&self, on: bool) {
        self.shared.tap.store(on, Ordering::Relaxed);
    }

    pub fn take_underruns(&self) -> u32 {
        self.shared.underruns.swap(0, Ordering::Relaxed)
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut renderer: Renderer,
    on_problem: impl Fn(StreamProblem) + Send + 'static,
) -> std::result::Result<cpal::Stream, cpal::Error> {
    let channels = config.channels as usize;
    device.build_output_stream::<T, _, _>(
        config,
        move |out, _| renderer.fill(out, channels),
        move |e| match e.kind() {
            // Informational; the stream carries on by itself.
            ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {
                tracing::debug!("audio stream: {e}");
            }
            _ => on_problem(StreamProblem::Lost(e.to_string())),
        },
        None,
    )
}

/// Everything the audio callback owns.
struct Renderer {
    shared: Arc<Shared>,
    feed: Feed,
    new_feeds: Consumer<Feed>,
    retired: Producer<Feed>,
    eq_updates: Consumer<EqualizerSettings>,
    tap: Producer<f32>,
    equalizer: Equalizer,
    limiter: Limiter,
    /// 0 is silent and 1 is full level.
    fade: f32,
    fade_step: f32,
    volume: f32,
    block: [f32; BLOCK * 2],
}

impl Renderer {
    fn fill<T: SizedSample + FromSample<f32>>(&mut self, out: &mut [T], channels: usize) {
        while let Ok(settings) = self.eq_updates.pop() {
            self.equalizer.set(&settings);
        }
        for chunk in out.chunks_mut(BLOCK * channels) {
            let frames = chunk.len() / channels;
            self.render(frames);
            let stereo = &self.block[..frames * 2];
            match channels {
                1 => {
                    for (out, s) in chunk.iter_mut().zip(stereo.chunks_exact(2)) {
                        *out = T::from_sample((s[0] + s[1]) * 0.5);
                    }
                }
                2 => {
                    for (out, s) in chunk.iter_mut().zip(stereo) {
                        *out = T::from_sample(*s);
                    }
                }
                _ => {
                    for (out, s) in chunk.chunks_exact_mut(channels).zip(stereo.chunks_exact(2)) {
                        out.fill(T::EQUILIBRIUM);
                        out[0] = T::from_sample(s[0]);
                        out[1] = T::from_sample(s[1]);
                    }
                }
            }
        }
    }

    /// Fills `block` with `frames` finished stereo frames.
    fn render(&mut self, frames: usize) {
        let playing = self.shared.playing.load(Ordering::Acquire);
        let mut switching = !self.new_feeds.is_empty();
        if self.fade <= 0.0 {
            // Silent, so this is the moment to change feeds.
            while let Ok(next) = self.new_feeds.pop() {
                let old = std::mem::replace(&mut self.feed, next);
                // The engine frees it. If it is not keeping up, leak rather
                // than free memory on this thread.
                if let Err(rtrb::PushError::Full(old)) = self.retired.push(old) {
                    std::mem::forget(old);
                }
            }
            switching = false;
            if !playing {
                self.block[..frames * 2].fill(0.0);
                self.shared.silent.store(true, Ordering::Release);
                return;
            }
        }

        let block = &mut self.block[..frames * 2];
        let got = {
            let (_, rest) = self.feed.audio.pop_partial_slice(block);
            let missing = rest.len();
            rest.fill(0.0);
            (frames * 2 - missing) / 2
        };
        self.feed.played.fetch_add(got as u64, Ordering::AcqRel);
        if got < frames && playing && !switching {
            self.shared.underruns.fetch_add(1, Ordering::Relaxed);
        }

        self.equalizer.process(block);
        if self.shared.tap.load(Ordering::Relaxed) {
            // Whatever does not fit is dropped; the picture just skips.
            let _ = self.tap.push_partial_slice(block);
        }

        let volume = f32::from_bits(self.shared.volume.load(Ordering::Relaxed));
        let target = if playing && !switching { 1.0 } else { 0.0 };
        if self.volume == volume && self.fade == 1.0 && target == 1.0 {
            if volume != 1.0 {
                block.iter_mut().for_each(|s| *s *= volume);
            }
        } else {
            for frame in block.chunks_exact_mut(2) {
                self.volume += (volume - self.volume) * 0.004;
                self.fade += (target - self.fade).clamp(-self.fade_step, self.fade_step);
                let gain = self.volume * self.fade;
                frame[0] *= gain;
                frame[1] *= gain;
            }
            if (self.volume - volume).abs() < 1e-4 {
                self.volume = volume;
            }
        }
        self.limiter.process(block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rig {
        renderer: Renderer,
        shared: Arc<Shared>,
        writer: Producer<f32>,
        feeds: Producer<Feed>,
        _retired: Consumer<Feed>,
    }

    fn rig() -> Rig {
        let shared = Arc::new(Shared {
            playing: AtomicBool::new(true),
            volume: AtomicU32::new(1f32.to_bits()),
            silent: AtomicBool::new(false),
            underruns: AtomicU32::new(0),
            tap: AtomicBool::new(false),
        });
        let (writer, audio) = RingBuffer::new(96_000);
        let (feeds, new_feeds) = RingBuffer::new(8);
        let (retired, _retired) = RingBuffer::new(8);
        let renderer = Renderer {
            shared: shared.clone(),
            feed: Feed { audio, played: Arc::default() },
            new_feeds,
            retired,
            eq_updates: RingBuffer::new(1).1,
            tap: RingBuffer::new(1).0,
            equalizer: Equalizer::new(48_000),
            limiter: Limiter::new(48_000),
            fade: 0.0,
            fade_step: 1.0 / (FADE_SECS * 48_000.0),
            volume: 1.0,
            block: [0.0; BLOCK * 2],
        };
        Rig { renderer, shared, writer, feeds, _retired }
    }

    fn render(r: &mut Renderer, frames: usize) -> Vec<f32> {
        let mut out = vec![0f32; frames * 2];
        r.fill(&mut out, 2);
        out
    }

    fn largest_step(s: &[f32]) -> f32 {
        s.chunks_exact(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn plays_bit_perfect_after_the_fade_in() {
        let mut rig = rig();
        let audio: Vec<f32> = (0..9600).map(|i| ((i * 31) % 199) as f32 / 199.0 - 0.5).collect();
        rig.writer.push_entire_slice(&audio).unwrap();
        let out = render(&mut rig.renderer, 4800);
        assert_eq!(out[2048..], audio[2048..]);
        assert_eq!(rig.renderer.feed.played.load(Ordering::SeqCst), 4800);
        assert_eq!(rig.shared.underruns.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn pausing_fades_and_keeps_the_rest_of_the_audio() {
        let mut rig = rig();
        rig.writer.push_entire_slice(&vec![0.8; 40_000]).unwrap();
        let mut out = render(&mut rig.renderer, 2048);
        rig.shared.playing.store(false, Ordering::SeqCst);
        out.extend(render(&mut rig.renderer, 2048));
        assert!(largest_step(&out) < 0.01, "clicked: {}", largest_step(&out));
        assert!(rig.shared.silent.load(Ordering::SeqCst));
        let at_pause = rig.renderer.feed.played.load(Ordering::SeqCst);
        render(&mut rig.renderer, 4096);
        assert_eq!(rig.renderer.feed.played.load(Ordering::SeqCst), at_pause);
    }

    #[test]
    fn switching_feeds_is_smooth_and_drops_old_audio() {
        let mut rig = rig();
        rig.writer.push_entire_slice(&vec![0.8; 40_000]).unwrap();
        let mut out = render(&mut rig.renderer, 2048);
        let (mut writer, audio) = RingBuffer::new(40_000);
        writer.push_entire_slice(&vec![-0.8; 40_000]).unwrap();
        assert!(rig.feeds.push(Feed { audio, played: Arc::default() }).is_ok());
        out.extend(render(&mut rig.renderer, 4096));
        assert!(largest_step(&out) < 0.01, "clicked: {}", largest_step(&out));
        assert_eq!(*out.last().unwrap(), -0.8);
    }

    #[test]
    fn a_paused_player_switches_at_once() {
        let mut rig = rig();
        rig.shared.playing.store(false, Ordering::SeqCst);
        let (_writer, audio) = RingBuffer::new(16);
        assert!(rig.feeds.push(Feed { audio, played: Arc::default() }).is_ok());
        assert!(render(&mut rig.renderer, 256).iter().all(|s| *s == 0.0));
        assert!(rig.renderer.new_feeds.is_empty());
    }

    #[test]
    fn running_dry_is_silent_and_counted() {
        let mut rig = rig();
        assert!(render(&mut rig.renderer, 256).iter().all(|s| *s == 0.0));
        assert_eq!(rig.shared.underruns.load(Ordering::SeqCst), 1);
    }
}
