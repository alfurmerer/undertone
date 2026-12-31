//! Keeps equaliser boosts from clipping. Audio that never exceeds full scale
//! passes through untouched.

use super::Effect;

const CEILING: f32 = 0.985;

pub struct Limiter {
    gain: f32,
    release: f32,
}

impl Limiter {
    pub fn new(sample_rate: u32) -> Self {
        // Recovers in roughly 150 ms.
        Self { gain: 1.0, release: 1.0 - (-1.0 / (0.15 * sample_rate as f32)).exp() }
    }
}

impl Effect for Limiter {
    fn process(&mut self, stereo: &mut [f32]) {
        for frame in stereo.chunks_exact_mut(2) {
            let peak = frame[0].abs().max(frame[1].abs());
            let needed = if peak > 1.0 { CEILING / peak } else { 1.0 };
            if needed < self.gain {
                self.gain = needed;
            } else if self.gain < 1.0 {
                self.gain += (1.0 - self.gain) * self.release;
                // The last step is under 0.01 dB, far too small to hear.
                if self.gain > 0.999 {
                    self.gain = 1.0;
                }
                self.gain = self.gain.min(needed);
            }
            if self.gain != 1.0 {
                frame[0] *= self.gain;
                frame[1] *= self.gain;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_audio_is_untouched_and_loud_audio_is_contained() {
        let mut limiter = Limiter::new(48_000);
        let quiet: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.1).sin()).collect();
        let mut out = quiet.clone();
        limiter.process(&mut out);
        assert_eq!(quiet, out);

        let mut loud: Vec<f32> = (0..9600).map(|i| (i as f32 * 0.05).sin() * 3.0).collect();
        limiter.process(&mut loud);
        assert!(loud.iter().all(|s| s.abs() <= 1.0));

        let mut after = vec![0.5; 96_000];
        limiter.process(&mut after);
        assert_eq!(after[95_999], 0.5);
    }
}
