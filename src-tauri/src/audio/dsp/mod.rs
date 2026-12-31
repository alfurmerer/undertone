//! Signal processing. Everything that runs in the output callback implements
//! [`Effect`]; new effects are added to the chain in `output.rs`.

pub mod equalizer;
pub mod limiter;
pub mod timestretch;

/// Processes interleaved stereo in place. Called from the audio callback, so
/// implementations must not allocate, lock or block.
pub trait Effect: Send {
    fn process(&mut self, stereo: &mut [f32]);
}

pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}
