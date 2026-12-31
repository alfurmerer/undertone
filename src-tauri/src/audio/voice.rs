//! One playing track.
//!
//! Each voice has its own thread that opens, decodes, converts and stretches
//! audio. The engine only takes finished blocks and never waits for a disk or
//! a server.

use super::decoder::{Decoder, StreamInfo};
use super::dsp::timestretch::TimeStretch;
use super::resample::StereoResampler;
use super::source::{Cancel, Locator, SourceOpener};
use crate::error::Result;
use crossbeam_channel::{Receiver, Sender, TryRecvError, bounded, unbounded};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const BLOCK_FRAMES: usize = 4096;
/// Finished blocks kept ready, about 700 ms at 48 kHz.
const BLOCKS_AHEAD: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct VoiceConfig {
    pub output_rate: u32,
    pub speed: f32,
    pub gain: f32,
    pub start_secs: f64,
}

enum Message {
    Opened(StreamInfo),
    Block { seek: u32, samples: Vec<f32> },
    End { seek: u32 },
    Failed(String),
}

enum Control {
    Seek { seek: u32, secs: f64, speed: f32 },
}

/// What [`Voice::pull`] found.
#[derive(Debug, PartialEq)]
pub enum Pull {
    /// Samples were appended.
    Samples,
    /// Nothing ready yet.
    Pending,
    End,
    Failed(String),
}

pub struct Voice {
    messages: Receiver<Message>,
    control: Sender<Control>,
    stop: Arc<AtomicBool>,
    cancel: Arc<Mutex<Option<Cancel>>>,
    /// Blocks tagged with an older number belong before the last seek.
    seek: u32,
    block: Vec<f32>,
    taken: usize,
    pub info: Option<StreamInfo>,
    /// Output frames handed to the engine since the start or last seek.
    pub frames_out: u64,
    ended: Option<Pull>,
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(cancel) = self.cancel.lock().take() {
            cancel();
        }
    }
}

impl Voice {
    pub fn spawn(opener: Arc<dyn SourceOpener>, locator: Locator, config: VoiceConfig) -> Self {
        let (tx, messages) = bounded(BLOCKS_AHEAD);
        let (control, control_rx) = unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(Mutex::new(None));
        let worker = Worker {
            tx,
            control: control_rx,
            stop: stop.clone(),
            seek: 0,
            speed: config.speed,
            output_rate: config.output_rate,
            gain: config.gain,
        };
        let shared_cancel = cancel.clone();
        let spawned = std::thread::Builder::new().name("voice".into()).spawn(move || {
            if let Err(e) = worker.run(&*opener, &locator, config.start_secs, &shared_cancel) {
                // Fails when the voice was dropped, and then nobody cares.
                let _ = worker.tx.send(Message::Failed(e.to_string()));
            }
        });
        let ended = spawned.err().map(|e| Pull::Failed(e.to_string()));
        Self {
            messages,
            control,
            stop,
            cancel,
            seek: 0,
            block: Vec::new(),
            taken: 0,
            info: None,
            frames_out: 0,
            ended,
        }
    }

    /// Appends up to `frames` stereo frames to `out` without blocking.
    pub fn pull(&mut self, frames: usize, out: &mut Vec<f32>) -> Pull {
        let mut wanted = frames * 2;
        let before = out.len();
        while wanted > 0 {
            if self.taken < self.block.len() {
                let n = wanted.min(self.block.len() - self.taken);
                out.extend_from_slice(&self.block[self.taken..self.taken + n]);
                self.taken += n;
                wanted -= n;
                continue;
            }
            match self.poll() {
                None => {}
                Some(state) if out.len() == before => return state,
                Some(_) => break,
            }
        }
        self.frames_out += (out.len() - before) as u64 / 2;
        Pull::Samples
    }

    /// Takes one message; `None` means there may be more to do.
    fn poll(&mut self) -> Option<Pull> {
        if let Some(Pull::Failed(e)) = &self.ended {
            return Some(Pull::Failed(e.clone()));
        }
        if self.ended.is_some() {
            return Some(Pull::End);
        }
        match self.messages.try_recv() {
            Ok(Message::Opened(info)) => self.info = Some(info),
            Ok(Message::Block { seek, samples }) if seek == self.seek => {
                self.block = samples;
                self.taken = 0;
            }
            Ok(Message::End { seek }) if seek == self.seek => self.ended = Some(Pull::End),
            Ok(Message::Block { .. } | Message::End { .. }) => {}
            Ok(Message::Failed(e)) => self.ended = Some(Pull::Failed(e)),
            Err(TryRecvError::Empty) => return Some(Pull::Pending),
            Err(TryRecvError::Disconnected) => {
                self.ended = Some(Pull::Failed("the decoder stopped unexpectedly".into()));
            }
        }
        None
    }

    /// Fetches the stream facts early, without taking any audio.
    pub fn peek(&mut self) {
        while self.info.is_none() && self.block.is_empty() && self.poll().is_none() {}
    }

    pub fn is_ready(&self) -> bool {
        self.info.is_some()
    }

    pub fn failure(&self) -> Option<&str> {
        match &self.ended {
            Some(Pull::Failed(e)) => Some(e),
            _ => None,
        }
    }

    pub fn seek(&mut self, secs: f64, speed: f32) {
        self.seek += 1;
        self.block.clear();
        self.taken = 0;
        self.frames_out = 0;
        if !matches!(self.ended, Some(Pull::Failed(_))) {
            self.ended = None;
        }
        let _ = self.control.send(Control::Seek { seek: self.seek, secs, speed });
        // Make room so the worker, possibly blocked on a full queue, notices.
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Opened(info) => self.info = Some(info),
                Message::Failed(e) => self.ended = Some(Pull::Failed(e)),
                _ => {}
            }
        }
    }

    /// Lets the engine sleep until this voice has something new.
    pub fn wait_handle(&self) -> VoiceWait<'_> {
        VoiceWait(&self.messages)
    }
}

pub struct VoiceWait<'a>(&'a Receiver<Message>);

impl VoiceWait<'_> {
    pub fn register<'a>(&'a self, select: &mut crossbeam_channel::Select<'a>) -> usize {
        select.recv(self.0)
    }
}

struct Worker {
    tx: Sender<Message>,
    control: Receiver<Control>,
    stop: Arc<AtomicBool>,
    seek: u32,
    speed: f32,
    output_rate: u32,
    gain: f32,
}

/// The conversion steps a block passes through on its way out.
struct Pipeline {
    resampler: Option<(u32, StereoResampler)>,
    stretch: Option<TimeStretch>,
    resampled: Vec<f32>,
    ready: Vec<f32>,
}

impl Worker {
    fn run(
        &self,
        opener: &dyn SourceOpener,
        locator: &Locator,
        start_secs: f64,
        cancel: &Mutex<Option<Cancel>>,
    ) -> Result<()> {
        let source = opener.open(locator)?;
        *cancel.lock() = Some(source.cancel.clone());
        if self.stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        let mut decoder = Decoder::open(source)?;
        if start_secs > 0.0 && decoder.info.seekable {
            decoder.seek(start_secs)?;
        }
        if self.tx.send(Message::Opened(decoder.info.clone())).is_err() {
            return Ok(());
        }

        let mut state = (self.seek, self.speed);
        let mut pipeline = self.pipeline(state.1);
        let mut decoded = Vec::new();
        loop {
            // At the end, wait here: the user may still seek back.
            let mut finished = false;
            while !finished {
                if self.stop.load(Ordering::SeqCst) {
                    return Ok(());
                }
                if let Some(next) = self.control.try_iter().last() {
                    (state, pipeline) = self.apply(next, &mut decoder)?;
                }
                decoded.clear();
                match decoder.next_block(&mut decoded)? {
                    Some(rate) => self.convert(&mut pipeline, &decoded, rate)?,
                    None => {
                        finished = true;
                        self.finish(&mut pipeline)?;
                    }
                }
                if !self.send(&mut pipeline, state.0, finished) {
                    return Ok(());
                }
            }
            if self.tx.send(Message::End { seek: state.0 }).is_err() {
                return Ok(());
            }
            let Ok(first) = self.control.recv() else { return Ok(()) };
            let latest = self.control.try_iter().last().unwrap_or(first);
            (state, pipeline) = self.apply(latest, &mut decoder)?;
        }
    }

    fn pipeline(&self, speed: f32) -> Pipeline {
        Pipeline {
            resampler: None,
            stretch: ((speed - 1.0).abs() > 0.001).then(|| TimeStretch::new(self.output_rate, speed)),
            resampled: Vec::new(),
            ready: Vec::with_capacity(BLOCK_FRAMES * 4),
        }
    }

    fn apply(&self, control: Control, decoder: &mut Decoder) -> Result<((u32, f32), Pipeline)> {
        let Control::Seek { seek, secs, speed } = control;
        if decoder.info.seekable
            && let Err(e) = decoder.seek(secs)
        {
            // Some damaged files cannot seek; carrying on beats stopping.
            tracing::warn!("seek to {secs:.1}s failed: {e}");
        }
        Ok(((seek, speed), self.pipeline(speed)))
    }

    fn convert(&self, p: &mut Pipeline, decoded: &[f32], rate: u32) -> Result<()> {
        // Files and radio streams can change rate part-way.
        if rate != self.output_rate && p.resampler.as_ref().is_none_or(|(r, _)| *r != rate) {
            p.resampler = Some((rate, StereoResampler::new(rate, self.output_rate)?));
        } else if rate == self.output_rate {
            p.resampler = None;
        }
        let audio = match &mut p.resampler {
            Some((_, r)) => {
                p.resampled.clear();
                r.process(decoded, &mut p.resampled)?;
                &p.resampled[..]
            }
            None => decoded,
        };
        self.stretch_and_gain(&mut p.stretch, &mut p.ready, audio);
        Ok(())
    }

    fn stretch_and_gain(&self, stretch: &mut Option<TimeStretch>, ready: &mut Vec<f32>, audio: &[f32]) {
        let from = ready.len();
        match stretch {
            Some(s) => s.process(audio, ready),
            None => ready.extend_from_slice(audio),
        }
        if self.gain != 1.0 {
            ready[from..].iter_mut().for_each(|s| *s *= self.gain);
        }
    }

    fn finish(&self, p: &mut Pipeline) -> Result<()> {
        if let Some((_, r)) = &mut p.resampler {
            p.resampled.clear();
            r.flush(&mut p.resampled)?;
            self.stretch_and_gain(&mut p.stretch, &mut p.ready, &p.resampled);
        }
        if let Some(s) = &mut p.stretch {
            let from = p.ready.len();
            s.flush(&mut p.ready);
            p.ready[from..].iter_mut().for_each(|s| *s *= self.gain);
        }
        Ok(())
    }

    /// Sends whole blocks, and at the end the remainder too. Returns false
    /// once the voice is gone.
    fn send(&self, p: &mut Pipeline, seek: u32, everything: bool) -> bool {
        while p.ready.len() >= BLOCK_FRAMES * 2 || (everything && !p.ready.is_empty()) {
            let n = p.ready.len().min(BLOCK_FRAMES * 2);
            let samples = p.ready.drain(..n).collect();
            if self.tx.send(Message::Block { seek, samples }).is_err() {
                return false;
            }
        }
        true
    }
}
