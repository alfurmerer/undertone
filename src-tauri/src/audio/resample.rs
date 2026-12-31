//! Sample-rate conversion, used only when the file and the output device
//! disagree.

use crate::error::{Error, Result};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

const CHUNK: usize = 1024;

pub struct StereoResampler {
    inner: Fft<f32>,
    ratio: f64,
    pending: Vec<f32>,
    output: Vec<f32>,
    /// Silence the filter adds at the start, still to be dropped.
    delay: usize,
    frames_in: u64,
    frames_out: u64,
}

fn failed(e: impl std::fmt::Display) -> Error {
    Error::Audio(format!("sample rate conversion failed: {e}"))
}

impl StereoResampler {
    pub fn new(from: u32, to: u32) -> Result<Self> {
        let inner =
            Fft::new(from as usize, to as usize, CHUNK, 2, FixedSync::Input).map_err(failed)?;
        Ok(Self {
            delay: inner.output_delay(),
            output: vec![0.0; inner.output_frames_max() * 2],
            inner,
            ratio: to as f64 / from as f64,
            pending: Vec::with_capacity(CHUNK * 4),
            frames_in: 0,
            frames_out: 0,
        })
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        self.frames_in += input.len() as u64 / 2;
        self.pending.extend_from_slice(input);
        self.run(out)
    }

    fn run(&mut self, out: &mut Vec<f32>) -> Result<()> {
        let mut used = 0;
        loop {
            let need = self.inner.input_frames_next();
            if (self.pending.len() - used) / 2 < need {
                break;
            }
            let capacity = self.output.len() / 2;
            let source = InterleavedSlice::new(&self.pending[used..used + need * 2], 2, need).map_err(failed)?;
            let mut target = InterleavedSlice::new_mut(&mut self.output, 2, capacity).map_err(failed)?;
            let (read, written) =
                self.inner.process_into_buffer(&source, &mut target, None).map_err(failed)?;
            used += read * 2;
            let skip = self.delay.min(written);
            self.delay -= skip;
            out.extend_from_slice(&self.output[skip * 2..written * 2]);
            self.frames_out += (written - skip) as u64;
        }
        self.pending.drain(..used);
        Ok(())
    }

    /// Pushes the last samples through the filter. The output is exactly as
    /// long as the input, so gapless albums stay gapless after conversion.
    pub fn flush(&mut self, out: &mut Vec<f32>) -> Result<()> {
        let expected = (self.frames_in as f64 * self.ratio).round() as u64;
        while self.frames_out < expected {
            let silence = self.inner.input_frames_next() * 2;
            self.pending.resize(self.pending.len() + silence, 0.0);
            self.run(out)?;
        }
        let excess = (self.frames_out - expected) as usize * 2;
        out.truncate(out.len().saturating_sub(excess));
        self.reset();
        Ok(())
    }

    pub fn reset(&mut self) {
        self.inner.reset();
        self.pending.clear();
        self.delay = self.inner.output_delay();
        self.frames_in = 0;
        self.frames_out = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_and_waveform_are_preserved() {
        for (from, to) in [(44_100u32, 48_000u32), (96_000, 48_000), (48_000, 44_100), (22_050, 48_000)] {
            let hz = 1000.0f64;
            let tone = |n: usize, rate: u32| (n as f64 * hz / rate as f64 * std::f64::consts::TAU).sin() as f32 * 0.5;
            let input: Vec<f32> =
                (0..from as usize).flat_map(|n| [tone(n, from), tone(n, from)]).collect();
            let mut r = StereoResampler::new(from, to).unwrap();
            let mut out = Vec::new();
            input.chunks(3001 * 2).for_each(|c| r.process(c, &mut out).unwrap());
            r.flush(&mut out).unwrap();
            assert_eq!(out.len() / 2, to as usize, "{from} to {to}");
            // Compare against the ideal tone away from the edges.
            let worst = (2000..to as usize - 2000)
                .map(|n| (out[n * 2] - tone(n, to)).abs())
                .fold(0.0, f32::max);
            assert!(worst < 1e-3, "{from} to {to}: off by {worst}");
        }
    }
}
