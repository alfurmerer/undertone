//! Changes playback speed without changing pitch (WSOLA).
//!
//! Audio is cut into short segments that are laid down closer together or
//! further apart. Each cut is placed where the waveforms line up best, which
//! hides the joins.

use std::collections::VecDeque;

pub struct TimeStretch {
    speed: f64,
    segment: usize,
    overlap: usize,
    search: usize,
    input: VecDeque<f32>,
    /// Tail of the previous segment, waiting to be blended into the next.
    tail: Vec<f32>,
    has_tail: bool,
    carry: f64,
    scratch: Vec<f32>,
    frames_in: u64,
    frames_out: u64,
}

impl TimeStretch {
    pub fn new(sample_rate: u32, speed: f32) -> Self {
        let ms = |ms: usize| sample_rate as usize * ms / 1000;
        // Slower speech and music need longer segments to avoid a flutter.
        let segment = ms(if speed < 1.0 { 90 } else { 60 });
        let overlap = ms(10);
        Self {
            speed: speed as f64,
            segment,
            overlap,
            search: ms(18),
            input: VecDeque::new(),
            tail: vec![0.0; overlap * 2],
            has_tail: false,
            carry: 0.0,
            scratch: Vec::new(),
            frames_in: 0,
            frames_out: 0,
        }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.frames_in += input.len() as u64 / 2;
        self.input.extend(input);
        self.run(out);
    }

    fn run(&mut self, out: &mut Vec<f32>) {
        let before = out.len();
        let needed = (self.segment + self.search) * 2;
        while self.input.len() >= needed {
            let window = &self.input.make_contiguous()[..needed];
            self.scratch.clear();
            self.scratch.extend_from_slice(window);
            let offset = if self.has_tail { self.best_offset() } else { 0 };
            let seg = &self.scratch[offset * 2..];

            for i in 0..self.overlap {
                let t = i as f32 / self.overlap as f32;
                for ch in 0..2 {
                    let fresh = seg[i * 2 + ch];
                    let old = if self.has_tail { self.tail[i * 2 + ch] } else { fresh };
                    out.push(old + (fresh - old) * t);
                }
            }
            let body_end = (self.segment - self.overlap) * 2;
            out.extend_from_slice(&seg[self.overlap * 2..body_end]);
            self.tail.copy_from_slice(&seg[body_end..self.segment * 2]);
            self.has_tail = true;

            let advance = self.speed * (self.segment - self.overlap) as f64 + self.carry;
            let whole = advance.floor();
            self.carry = advance - whole;
            self.input.drain(..(whole as usize * 2).min(self.input.len()));
        }
        self.frames_out += (out.len() - before) as u64 / 2;
    }

    /// Emits what is left at the end of a track, padded with silence so the
    /// last segment is complete, then cut to the exact length.
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        let expected = (self.frames_in as f64 / self.speed).round() as u64;
        while self.frames_out < expected {
            let silence = (self.segment + self.search) * 2;
            self.input.extend(std::iter::repeat_n(0.0, silence));
            self.run(out);
        }
        let excess = (self.frames_out - expected) as usize * 2;
        out.truncate(out.len().saturating_sub(excess));
        self.reset();
    }

    pub fn reset(&mut self) {
        self.input.clear();
        self.has_tail = false;
        self.carry = 0.0;
        self.frames_in = 0;
        self.frames_out = 0;
    }

    /// Where in the search window the new segment best continues the tail,
    /// by normalised cross-correlation. A coarse pass finds the area and a
    /// fine pass the exact frame.
    fn best_offset(&self) -> usize {
        let score = |offset: usize, stride: usize| {
            let (mut dot, mut energy) = (0.0f32, 1e-9f32);
            for i in (0..self.overlap).step_by(stride) {
                let old = self.tail[i * 2] + self.tail[i * 2 + 1];
                let new = self.scratch[(offset + i) * 2] + self.scratch[(offset + i) * 2 + 1];
                dot += old * new;
                energy += new * new;
            }
            dot / energy.sqrt()
        };
        let best = |range: &mut dyn Iterator<Item = usize>, stride: usize| {
            range
                .map(|o| (o, score(o, stride)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(0, |(o, _)| o)
        };
        let coarse = best(&mut (0..self.search).step_by(6), 4);
        best(&mut (coarse.saturating_sub(5)..(coarse + 6).min(self.search)), 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stretch(speed: f32) -> Vec<f32> {
        let rate = 48_000;
        let input: Vec<f32> = (0..rate * 2)
            .flat_map(|n| {
                let s = (n as f32 * 440.0 / rate as f32 * std::f32::consts::TAU).sin() * 0.5;
                [s, s]
            })
            .collect();
        let mut out = Vec::new();
        let mut ts = TimeStretch::new(rate as u32, speed);
        input.chunks(4096).for_each(|c| ts.process(c, &mut out));
        ts.flush(&mut out);
        out
    }

    fn pitch(stereo: &[f32]) -> f32 {
        let mono: Vec<f32> = stereo.chunks_exact(2).map(|f| f[0]).collect();
        let crossings = mono.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        crossings as f32 * 48_000.0 / mono.len() as f32
    }

    #[test]
    fn length_changes_but_pitch_does_not() {
        for speed in [0.5, 0.75, 1.25, 1.5, 2.0] {
            let out = stretch(speed);
            // The last few milliseconds fade into padding, so leave them out.
            let steady = &out[..out.len() * 9 / 10];
            let seconds = out.len() as f32 / 2.0 / 48_000.0;
            assert!((seconds - 2.0 / speed).abs() < 0.001, "{speed}: {seconds} s");
            assert!((pitch(steady) - 440.0).abs() < 6.0, "{speed}: {} Hz", pitch(steady));
        }
    }

    #[test]
    fn joins_do_not_click() {
        // A 440 Hz tone at half scale moves at most 0.029 per sample.
        let worst = stretch(1.5)
            .chunks_exact(2)
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(worst < 0.05, "{worst}");
    }
}
