//! Turns the audio being played into numbers for the visualisers.
//!
//! The thread sleeps unless a visualiser is on screen and music is playing.
//! It works on a copy of the audio, so it can never disturb playback.

use super::output::Tap;
use parking_lot::{Condvar, Mutex};
use realfft::RealFftPlanner;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const BANDS: usize = 48;
pub const WAVE_POINTS: usize = 96;
/// Bytes per frame sent to the UI: level, bass, mid, treble, beat, then the
/// bands, then the waveform (128 is the centre line).
pub const FRAME_BYTES: usize = 5 + BANDS + WAVE_POINTS;

const FFT_SIZE: usize = 2048;

/// Receives frames. Returning false unsubscribes.
pub type Sink = Box<dyn Fn(&[u8]) -> bool + Send>;

#[derive(Default)]
struct State {
    sinks: Vec<(u32, Sink)>,
    next_id: u32,
    tap: Option<Tap>,
    playing: bool,
    interval: Duration,
}

pub struct Analyzer {
    state: Arc<(Mutex<State>, Condvar)>,
    /// Called with true when the first visualiser appears and false when the
    /// last one goes away.
    on_active: Box<dyn Fn(bool) + Send + Sync>,
}

impl Analyzer {
    pub fn start(on_active: impl Fn(bool) + Send + Sync + 'static) -> std::io::Result<Self> {
        let state = Arc::new((
            Mutex::new(State { interval: Duration::from_millis(16), ..Default::default() }),
            Condvar::new(),
        ));
        let shared = state.clone();
        std::thread::Builder::new().name("visualizer".into()).spawn(move || run(&shared))?;
        Ok(Self { state, on_active: Box::new(on_active) })
    }

    pub fn subscribe(&self, sink: Sink) -> u32 {
        let (lock, wake) = &*self.state;
        let mut s = lock.lock();
        s.next_id += 1;
        let id = s.next_id;
        s.sinks.push((id, sink));
        drop(s);
        (self.on_active)(true);
        wake.notify_one();
        id
    }

    pub fn unsubscribe(&self, id: u32) {
        let mut s = self.state.0.lock();
        s.sinks.retain(|(i, _)| *i != id);
        let idle = s.sinks.is_empty();
        drop(s);
        if idle {
            (self.on_active)(false);
        }
    }

    pub fn attach(&self, tap: Tap) {
        self.state.0.lock().tap = Some(tap);
    }

    pub fn set_playing(&self, playing: bool) {
        let (lock, wake) = &*self.state;
        lock.lock().playing = playing;
        wake.notify_one();
    }

    pub fn set_fps(&self, fps: u32) {
        self.state.0.lock().interval = Duration::from_secs_f64(1.0 / fps.clamp(10, 120) as f64);
    }
}

fn run(shared: &(Mutex<State>, Condvar)) {
    let (lock, wake) = shared;
    let mut spectrum = Spectrum::new();
    let mut audio = Vec::with_capacity(16_384);
    let mut resting = 0;
    loop {
        let started = Instant::now();
        let mut s = lock.lock();
        // After music stops, send a few more frames so the bars can fall.
        while s.sinks.is_empty() || (!s.playing && resting > 45) {
            wake.wait(&mut s);
            if s.playing {
                resting = 0;
            }
        }
        resting = if s.playing { 0 } else { resting + 1 };

        audio.clear();
        let mut rate = 48_000;
        if let Some(tap) = &mut s.tap {
            rate = tap.sample_rate;
            let n = tap.audio.slots() & !1;
            if let Ok(chunk) = tap.audio.read_chunk(n) {
                let (a, b) = chunk.as_slices();
                audio.extend_from_slice(a);
                audio.extend_from_slice(b);
                chunk.commit_all();
            }
        }
        let frame = spectrum.analyse(&audio, rate, s.interval.as_secs_f32());
        s.sinks.retain(|(_, sink)| sink(&frame));
        let interval = s.interval;
        drop(s);
        std::thread::sleep(interval.saturating_sub(started.elapsed()));
    }
}

struct Spectrum {
    fft: Arc<dyn realfft::RealToComplex<f32>>,
    window: Vec<f32>,
    history: Vec<f32>,
    input: Vec<f32>,
    output: Vec<realfft::num_complex::Complex<f32>>,
    bands: [f32; BANDS],
    /// Slow average of the loudest band, which evens out quiet and loud music.
    reference: f32,
    bass_average: f32,
    beat: f32,
}

impl Spectrum {
    fn new() -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(FFT_SIZE);
        let window = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        Self {
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            fft,
            window,
            history: vec![0.0; FFT_SIZE],
            bands: [0.0; BANDS],
            reference: 0.05,
            bass_average: 0.0,
            beat: 0.0,
        }
    }

    fn analyse(&mut self, stereo: &[f32], rate: u32, dt: f32) -> [u8; FRAME_BYTES] {
        let frames = stereo.len() / 2;
        let keep = frames.min(FFT_SIZE);
        if frames > 0 {
            self.history.drain(..keep);
            let recent = &stereo[(frames - keep) * 2..];
            self.history.extend(recent.chunks_exact(2).map(|f| (f[0] + f[1]) * 0.5));
        } else {
            self.history.iter_mut().for_each(|s| *s *= 0.6);
        }

        for ((slot, sample), w) in self.input.iter_mut().zip(&self.history).zip(&self.window) {
            *slot = sample * w;
        }
        // Fails only for buffers of the wrong length, and these are fixed.
        let _ = self.fft.process(&mut self.input, &mut self.output);

        // Logarithmic bands from 40 Hz to 16 kHz, each showing its peak bin.
        let bin_hz = rate as f32 / FFT_SIZE as f32;
        let edge = |i: usize| 40.0 * (16_000.0f32 / 40.0).powf(i as f32 / BANDS as f32) / bin_hz;
        let mut fresh = [0.0f32; BANDS];
        for (i, value) in fresh.iter_mut().enumerate() {
            let (lo, hi) = (edge(i), edge(i + 1));
            let first = (lo as usize).clamp(1, self.output.len() - 1);
            let last = (hi.ceil() as usize).clamp(first + 1, self.output.len());
            let peak = self.output[first..last].iter().map(|c| c.norm()).fold(0.0, f32::max);
            // Music has less energy higher up; tilt it back towards level.
            let tilt = 1.0 + 3.5 * i as f32 / BANDS as f32;
            *value = peak * 4.0 / FFT_SIZE as f32 * tilt;
        }
        let loudest = fresh.iter().copied().fold(0.0, f32::max);
        let speed = if loudest > self.reference { 0.35 } else { 0.004 };
        self.reference = (self.reference + (loudest - self.reference) * speed).max(0.02);

        let fall = (-dt * 7.0).exp();
        for (band, value) in self.bands.iter_mut().zip(fresh) {
            let v = (value / self.reference).min(1.0).powf(0.62);
            // Rise at once, fall smoothly.
            *band = if v > *band { *band + (v - *band) * 0.7 } else { *band * fall + v * (1.0 - fall) };
        }

        let mean = |b: &[f32]| b.iter().sum::<f32>() / b.len() as f32;
        let bass = mean(&self.bands[..10]);
        let mid = mean(&self.bands[10..30]);
        let treble = mean(&self.bands[30..]);
        if bass > self.bass_average * 1.25 + 0.06 {
            self.beat = 1.0;
        } else {
            self.beat *= (-dt * 5.0).exp();
        }
        self.bass_average += (bass - self.bass_average) * (dt * 2.5).min(1.0);
        let rms = (self.history.iter().map(|s| s * s).sum::<f32>() / FFT_SIZE as f32).sqrt();

        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
        let mut frame = [0u8; FRAME_BYTES];
        frame[..5].copy_from_slice(&[byte(rms * 2.2), byte(bass), byte(mid), byte(treble), byte(self.beat)]);
        for (out, band) in frame[5..].iter_mut().zip(&self.bands) {
            *out = byte(*band);
        }
        // Starting at a rising zero crossing keeps the wave steady.
        let half = FFT_SIZE / 2;
        let start = (0..half - 1)
            .find(|&i| self.history[i] <= 0.0 && self.history[i + 1] > 0.0)
            .unwrap_or(0);
        for (i, out) in frame[5 + BANDS..].iter_mut().enumerate() {
            let s = self.history[start + i * half / WAVE_POINTS];
            *out = (128.0 + s.clamp(-1.0, 1.0) * 127.0) as u8;
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32) -> Vec<f32> {
        (0..4096)
            .flat_map(|i| {
                let s = (i as f32 * hz / 48_000.0 * std::f32::consts::TAU).sin() * 0.5;
                [s, s]
            })
            .collect()
    }

    fn loudest_band(hz: f32) -> usize {
        let mut s = Spectrum::new();
        let mut frame = [0; FRAME_BYTES];
        for _ in 0..12 {
            frame = s.analyse(&tone(hz), 48_000, 1.0 / 60.0);
        }
        (0..BANDS).max_by_key(|&i| frame[5 + i]).unwrap()
    }

    #[test]
    fn tones_light_up_the_matching_band() {
        for hz in [100.0, 440.0, 1000.0, 5000.0, 12_000.0] {
            let expected = (BANDS as f32 * (hz / 40.0f32).ln() / 400f32.ln()) as i32;
            assert!((loudest_band(hz) as i32 - expected).abs() <= 1, "{hz} Hz");
        }
    }

    #[test]
    fn silence_settles_to_nothing() {
        let mut s = Spectrum::new();
        s.analyse(&tone(200.0), 48_000, 1.0 / 60.0);
        let mut frame = [0; FRAME_BYTES];
        for _ in 0..90 {
            frame = s.analyse(&[], 48_000, 1.0 / 60.0);
        }
        assert!(frame[..5 + BANDS].iter().all(|&b| b < 6));
        assert!(frame[5 + BANDS..].iter().all(|&b| (127..=129).contains(&b)));
    }
}
