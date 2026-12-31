//! Ten adjustable peaking bands plus bass and treble shelves.

use super::{Effect, db_to_gain};
use serde::{Deserialize, Serialize};

pub const BANDS: usize = 10;
const SECTIONS: usize = BANDS + 2;
const DEFAULT_FREQUENCIES: [f32; BANDS] =
    [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
const MAX_GAIN_DB: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Band {
    pub freq: f32,
    pub gain_db: f32,
    /// Higher is narrower. 1.41 spaces ten bands an octave apart.
    #[serde(default = "default_q")]
    pub q: f32,
}

fn default_q() -> f32 {
    1.41
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EqualizerSettings {
    pub enabled: bool,
    pub preamp_db: f32,
    pub bass_db: f32,
    pub treble_db: f32,
    pub bands: [Band; BANDS],
}

impl Default for EqualizerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bass_db: 0.0,
            treble_db: 0.0,
            bands: DEFAULT_FREQUENCIES.map(|freq| Band { freq, gain_db: 0.0, q: default_q() }),
        }
    }
}

impl EqualizerSettings {
    pub fn normalised(mut self) -> Self {
        let clean = |v: f32, fallback: f32, lo: f32, hi: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { fallback }
        };
        self.preamp_db = clean(self.preamp_db, 0.0, -MAX_GAIN_DB, MAX_GAIN_DB);
        self.bass_db = clean(self.bass_db, 0.0, -MAX_GAIN_DB, MAX_GAIN_DB);
        self.treble_db = clean(self.treble_db, 0.0, -MAX_GAIN_DB, MAX_GAIN_DB);
        for (band, default) in self.bands.iter_mut().zip(DEFAULT_FREQUENCIES) {
            band.freq = clean(band.freq, default, 20.0, 20_000.0);
            band.gain_db = clean(band.gain_db, 0.0, -MAX_GAIN_DB, MAX_GAIN_DB);
            band.q = clean(band.q, default_q(), 0.3, 8.0);
        }
        self
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Peak,
    LowShelf,
    HighShelf,
}

/// A biquad filter in transposed direct form II, one state per channel.
/// The state is 64-bit because low bands lose precision in 32-bit.
#[derive(Clone, Copy)]
struct Section {
    shape: Shape,
    freq: f32,
    q: f32,
    gain_db: f32,
    target: (f32, f32, f32),
    coef: [f64; 5],
    state: [[f64; 2]; 2],
}

impl Section {
    fn new(shape: Shape, freq: f32) -> Self {
        Self {
            shape,
            freq,
            q: 0.707,
            gain_db: 0.0,
            target: (freq, 0.0, 0.707),
            coef: [1.0, 0.0, 0.0, 0.0, 0.0],
            state: [[0.0; 2]; 2],
        }
    }

    fn is_flat(&self) -> bool {
        self.gain_db.abs() < 0.01
    }

    /// Moves part of the way to the target, so dragging a slider is silent.
    fn glide(&mut self, sample_rate: f32) {
        let (freq, gain, q) = self.target;
        if (self.gain_db - gain).abs() < 1e-3 && self.freq == freq && self.q == q {
            return;
        }
        if self.is_flat() {
            // Nothing is audible yet, so frequency can jump.
            (self.freq, self.q) = (freq, q);
        }
        let ease = |from: f32, to: f32, close: f32| {
            if (from - to).abs() < close { to } else { from + (to - from) * 0.25 }
        };
        self.gain_db = ease(self.gain_db, gain, 0.02);
        self.freq = ease(self.freq, freq, freq * 0.002);
        self.q = ease(self.q, q, 0.01);
        self.compute(sample_rate);
    }

    /// Coefficients from the Audio EQ Cookbook by Robert Bristow-Johnson.
    fn compute(&mut self, sample_rate: f32) {
        // Keep clear of the Nyquist frequency on low-rate devices.
        let freq = self.freq.min(sample_rate * 0.45) as f64;
        let w = std::f64::consts::TAU * freq / sample_rate as f64;
        let (sin, cos) = w.sin_cos();
        let a = 10f64.powf(self.gain_db as f64 / 40.0);
        let alpha = sin / (2.0 * self.q as f64);
        let (b0, b1, b2, a0, a1, a2) = match self.shape {
            Shape::Peak => {
                (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a)
            }
            Shape::LowShelf | Shape::HighShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                let sign = if self.shape == Shape::LowShelf { 1.0 } else { -1.0 };
                let (up, down) = (a + 1.0, a - 1.0);
                (
                    a * (up - sign * down * cos + s),
                    sign * 2.0 * a * (down - sign * up * cos),
                    a * (up - sign * down * cos - s),
                    up + sign * down * cos + s,
                    sign * -2.0 * (down + sign * up * cos),
                    up + sign * down * cos - s,
                )
            }
        };
        self.coef = [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
    }

    #[inline]
    fn run(&mut self, stereo: &mut [f32]) {
        let [b0, b1, b2, a1, a2] = self.coef;
        for frame in stereo.chunks_exact_mut(2) {
            for (sample, s) in frame.iter_mut().zip(&mut self.state) {
                let x = *sample as f64;
                let y = b0 * x + s[0];
                s[0] = b1 * x - a1 * y + s[1];
                s[1] = b2 * x - a2 * y;
                *sample = y as f32;
            }
        }
    }
}

pub struct Equalizer {
    sample_rate: f32,
    sections: [Section; SECTIONS],
    preamp: f32,
    preamp_target: f32,
}

impl Equalizer {
    pub fn new(sample_rate: u32) -> Self {
        let mut sections = [Section::new(Shape::Peak, 1000.0); SECTIONS];
        sections[BANDS] = Section::new(Shape::LowShelf, 105.0);
        sections[BANDS + 1] = Section::new(Shape::HighShelf, 9_000.0);
        Self { sample_rate: sample_rate as f32, sections, preamp: 1.0, preamp_target: 1.0 }
    }

    /// Takes effect gradually over the next few milliseconds.
    pub fn set(&mut self, s: &EqualizerSettings) {
        let on = |db: f32| if s.enabled { db } else { 0.0 };
        for (section, band) in self.sections.iter_mut().zip(&s.bands) {
            section.target = (band.freq, on(band.gain_db), band.q);
        }
        self.sections[BANDS].target.1 = on(s.bass_db);
        self.sections[BANDS + 1].target.1 = on(s.treble_db);
        self.preamp_target = db_to_gain(on(s.preamp_db));
    }
}

impl Effect for Equalizer {
    fn process(&mut self, stereo: &mut [f32]) {
        for block in stereo.chunks_mut(128) {
            if (self.preamp - self.preamp_target).abs() > 1e-4 {
                self.preamp += (self.preamp_target - self.preamp) * 0.25;
            } else {
                self.preamp = self.preamp_target;
            }
            // Exactly 1.0 when unused, which leaves the audio bit for bit.
            if self.preamp != 1.0 {
                block.iter_mut().for_each(|s| *s *= self.preamp);
            }
            for section in &mut self.sections {
                section.glide(self.sample_rate);
                if section.is_flat() && section.target.1 == 0.0 {
                    section.state = [[0.0; 2]; 2];
                } else {
                    section.run(block);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gain in dB the equaliser applies to a steady tone.
    fn response(settings: &EqualizerSettings, hz: f32) -> f32 {
        let rate = 48_000;
        let mut eq = Equalizer::new(rate);
        eq.set(settings);
        let tone = |n: usize| (n as f32 * hz / rate as f32 * std::f32::consts::TAU).sin() * 0.1;
        let mut buf: Vec<f32> = (0..rate as usize).flat_map(|n| [tone(n), tone(n)]).collect();
        eq.process(&mut buf);
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        // The first half lets the filters settle.
        20.0 * (rms(&buf[rate as usize..]) / (0.1 / 2f32.sqrt())).log10()
    }

    #[test]
    fn flat_or_disabled_is_bit_perfect() {
        let mut boosted = EqualizerSettings::default();
        boosted.bands[3].gain_db = 9.0;
        boosted.enabled = false;
        for s in [EqualizerSettings { enabled: true, ..Default::default() }, boosted] {
            let mut eq = Equalizer::new(44_100);
            eq.set(&s);
            let input: Vec<f32> = (0..2000).map(|i| ((i * 37) % 200) as f32 / 100.0 - 1.0).collect();
            let mut out = input.clone();
            eq.process(&mut out);
            assert_eq!(input, out);
        }
    }

    #[test]
    fn a_band_boosts_its_own_frequency_only() {
        let mut s = EqualizerSettings { enabled: true, ..Default::default() };
        s.bands[5].gain_db = 6.0;
        assert!((response(&s, 1000.0) - 6.0).abs() < 0.2);
        assert!(response(&s, 100.0).abs() < 0.3);
        assert!(response(&s, 10_000.0).abs() < 0.4);
    }

    #[test]
    fn shelves_lift_the_right_end() {
        let bass = EqualizerSettings { enabled: true, bass_db: 8.0, ..Default::default() };
        assert!((response(&bass, 30.0) - 8.0).abs() < 0.6, "{}", response(&bass, 30.0));
        assert!(response(&bass, 5000.0).abs() < 0.2);
        let treble = EqualizerSettings { enabled: true, treble_db: -6.0, ..Default::default() };
        assert!((response(&treble, 18_000.0) + 6.0).abs() < 0.6);
        assert!(response(&treble, 200.0).abs() < 0.2);
    }

    #[test]
    fn extreme_settings_stay_stable() {
        let mut s = EqualizerSettings { enabled: true, preamp_db: 12.0, bass_db: 12.0, treble_db: 12.0, ..Default::default() };
        s.bands.iter_mut().for_each(|b| (b.freq, b.gain_db, b.q) = (20_000.0, 12.0, 8.0));
        let mut eq = Equalizer::new(8000);
        eq.set(&s.normalised());
        let mut buf = vec![0.5; 40_000];
        eq.process(&mut buf);
        assert!(buf.iter().all(|v| v.is_finite() && v.abs() < 1e4));
    }
}
