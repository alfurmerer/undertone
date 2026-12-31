//! Decoding any supported file into interleaved stereo `f32`.

use super::source::OpenSource;
use crate::error::{Error, Result};
use serde::Serialize;
use std::sync::OnceLock;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

/// The technical facts shown in the quality badge. All of them describe the
/// source as delivered, before any conversion for the output device.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo {
    pub codec: String,
    pub lossless: bool,
    pub sample_rate: u32,
    pub channels: u32,
    /// Only for lossless audio; lossy formats have no fixed bit depth.
    pub bit_depth: Option<u32>,
    pub bitrate_kbps: Option<u32>,
    pub duration_secs: Option<f64>,
    pub seekable: bool,
}

pub struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    start: Timestamp,
    /// After a seek, frames before this timestamp are dropped so playback
    /// starts exactly where asked.
    resume_at: Option<Timestamp>,
    interleaved: Vec<f32>,
    pub info: StreamInfo,
}

fn codecs() -> &'static CodecRegistry {
    static REGISTRY: OnceLock<CodecRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
        registry
    })
}

fn describe(e: SymphoniaError) -> Error {
    match e {
        SymphoniaError::IoError(e) => Error::Audio(e.to_string()),
        SymphoniaError::Unsupported(what) => Error::Audio(format!("this file format is not supported ({what})")),
        other => Error::Audio(other.to_string()),
    }
}

impl Decoder {
    pub fn open(source: OpenSource) -> Result<Self> {
        let byte_len = source.media.byte_len();
        let seekable = source.media.is_seekable();
        let mut hint = Hint::new();
        if let Some(ext) = &source.hint {
            hint.with_extension(ext);
        }
        let stream = MediaSourceStream::new(source.media, Default::default());
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(describe)?;

        let track = format
            .default_track(TrackType::Audio)
            .or_else(|| format.first_track_known_codec(TrackType::Audio))
            .ok_or_else(|| Error::Audio("no audio was found in this file".into()))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| Error::Audio("the audio format could not be identified".into()))?;
        let decoder =
            codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(describe)?;

        let sample_rate = params.sample_rate.unwrap_or(44_100);
        let duration_secs = track
            .num_frames
            .map(|n| n as f64 / sample_rate as f64)
            .or_else(|| {
                let base = track.time_base?;
                Some(base.calc_duration(track.duration?)?.as_secs_f64())
            })
            .filter(|d| *d > 0.0);
        let name = decoder.codec_info().short_name;
        let (codec, lossless) = codec_label(name);
        let bit_depth =
            if lossless { params.bits_per_sample.or(params.bits_per_coded_sample) } else { None };
        // Average over the whole file, which is what people expect to see.
        let bitrate_kbps = byte_len
            .zip(duration_secs)
            .map(|(bytes, secs)| (bytes as f64 * 8.0 / secs / 1000.0) as u32);

        let info = StreamInfo {
            codec,
            lossless,
            sample_rate,
            channels: params.channels.as_ref().map_or(2, |c| c.count() as u32),
            bit_depth,
            bitrate_kbps,
            duration_secs,
            seekable,
        };
        let (track_id, time_base, start) = (track.id, track.time_base, track.start_ts);
        Ok(Self {
            format,
            decoder,
            track_id,
            time_base,
            start,
            resume_at: None,
            interleaved: Vec::new(),
            info,
        })
    }

    /// Appends the next block to `out` as stereo. Returns the block's sample
    /// rate, or `None` at the end.
    pub fn next_block(&mut self, out: &mut Vec<f32>) -> Result<Option<u32>> {
        let mut damaged = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(None),
                Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(None);
                }
                // Chained Ogg streams (internet radio) restart per song.
                Err(SymphoniaError::ResetRequired) => {
                    self.restart_track()?;
                    continue;
                }
                Err(e) => return Err(describe(e)),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let buffer = match self.decoder.decode(&packet) {
                Ok(b) => b,
                // A damaged frame is skipped; giving up is for files that are
                // nothing but damage.
                Err(SymphoniaError::DecodeError(e)) => {
                    damaged += 1;
                    if damaged > 200 {
                        return Err(Error::Audio(format!("this file is damaged ({e})")));
                    }
                    continue;
                }
                Err(e) => return Err(describe(e)),
            };
            let frames = buffer.frames();
            if frames == 0 {
                continue;
            }
            let rate = buffer.spec().rate();
            let channels = buffer.spec().channels().count();
            buffer.copy_to_vec_interleaved(&mut self.interleaved);

            let mut skip = 0;
            if let (Some(target), Some(base)) = (self.resume_at, self.time_base) {
                let secs = base.calc_time_saturating(target).as_secs_f64()
                    - base.calc_time_saturating(packet.pts).as_secs_f64();
                skip = (secs * rate as f64).round().max(0.0) as usize;
                if skip >= frames {
                    continue;
                }
                self.resume_at = None;
            }
            to_stereo(&self.interleaved[skip * channels..], channels, out);
            return Ok(Some(rate));
        }
    }

    fn restart_track(&mut self) -> Result<()> {
        let track = self
            .format
            .default_track(TrackType::Audio)
            .ok_or_else(|| Error::Audio("the stream ended unexpectedly".into()))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| Error::Audio("the stream changed to an unknown format".into()))?;
        self.decoder =
            codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(describe)?;
        self.track_id = track.id;
        self.time_base = track.time_base;
        Ok(())
    }

    pub fn seek(&mut self, secs: f64) -> Result<()> {
        let mut secs = secs.max(0.0);
        if let Some(duration) = self.info.duration_secs {
            // Landing exactly on the end is an error in some containers.
            secs = secs.min((duration - 0.05).max(0.0));
        }
        let offset = self.time_base.map_or(0.0, |b| b.calc_time_saturating(self.start).as_secs_f64());
        let time = Time::try_from_secs_f64(secs + offset.max(0.0))
            .ok_or_else(|| Error::Invalid("That position is not in the track.".into()))?;
        let to = SeekTo::Time { time, track_id: Some(self.track_id) };
        let landed = self.format.seek(SeekMode::Accurate, to).map_err(describe)?;
        self.decoder.reset();
        self.resume_at = Some(landed.required_ts);
        Ok(())
    }
}

fn codec_label(short_name: &str) -> (String, bool) {
    let label = match short_name {
        "flac" => "FLAC",
        "alac" => "ALAC",
        "mp3" => "MP3",
        "mp2" => "MP2",
        "mp1" => "MP1",
        "aac" => "AAC",
        "vorbis" => "Vorbis",
        "opus" => "Opus",
        s if s.starts_with("pcm") => "PCM",
        s if s.starts_with("adpcm") => "ADPCM",
        other => return (other.to_ascii_uppercase(), false),
    };
    (label.into(), matches!(label, "FLAC" | "ALAC" | "PCM"))
}

/// Mono is doubled; surround is folded down with the usual -3 dB for the
/// centre and rear channels.
fn to_stereo(input: &[f32], channels: usize, out: &mut Vec<f32>) {
    const M3DB: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match channels {
        0 => {}
        1 => out.extend(input.iter().flat_map(|&s| [s, s])),
        2 => out.extend_from_slice(input),
        _ => {
            // FL FR FC LFE then pairs of rear and side channels.
            let has_lfe = channels >= 6;
            let gain = 1.0 / (1.0 + M3DB + if channels > 3 { M3DB } else { 0.0 });
            out.extend(input.chunks_exact(channels).flat_map(|f| {
                let (mut l, mut r) = (f[0], f[1]);
                if channels == 4 {
                    l += f[2] * M3DB;
                    r += f[3] * M3DB;
                } else {
                    l += f[2] * M3DB;
                    r += f[2] * M3DB;
                    let rear = &f[if has_lfe { 4 } else { 3 }..];
                    for (i, &s) in rear.iter().enumerate() {
                        *(if i % 2 == 0 { &mut l } else { &mut r }) += s * M3DB;
                    }
                }
                [l * gain, r * gain]
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::source::{Locator, SourceOpener};
    use crate::library::tags::test_support::sine_wav;

    /// Opens local files without needing a runtime or network.
    pub struct FileOpener;
    impl SourceOpener for FileOpener {
        fn open(&self, locator: &Locator) -> Result<OpenSource> {
            let Locator::File(path) = locator else { return Err(Error::Invalid("files only".into())) };
            Ok(OpenSource {
                media: Box::new(std::fs::File::open(path)?),
                hint: path.extension().and_then(|e| e.to_str()).map(str::to_owned),
                cancel: std::sync::Arc::new(|| {}),
            })
        }
    }

    fn open(path: &std::path::Path) -> Decoder {
        Decoder::open(FileOpener.open(&Locator::File(path.into())).unwrap()).unwrap()
    }

    fn drain(d: &mut Decoder) -> Vec<f32> {
        let mut out = Vec::new();
        while d.next_block(&mut out).unwrap().is_some() {}
        out
    }

    #[test]
    fn decodes_every_frame_and_reports_the_source_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        sine_wav(&path, 1.0, 44_100, 440.0);
        let mut d = open(&path);
        assert_eq!((d.info.codec.as_str(), d.info.lossless), ("PCM", true));
        assert_eq!((d.info.sample_rate, d.info.bit_depth, d.info.channels), (44_100, Some(16), 2));
        assert_eq!(d.info.bitrate_kbps, Some(1411));
        assert_eq!(drain(&mut d).len(), 44_100 * 2);
    }

    #[test]
    fn seeking_is_sample_accurate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        sine_wav(&path, 2.0, 44_100, 441.0);
        let whole = drain(&mut open(&path));
        let mut d = open(&path);
        d.seek(1.2345).unwrap();
        let tail = drain(&mut d);
        let from = (1.2345f64 * 44_100.0).round() as usize * 2;
        assert!((tail.len() as i64 - (whole.len() - from) as i64).abs() <= 2);
        assert!(tail.iter().zip(&whole[whole.len() - tail.len()..]).all(|(a, b)| a == b));
    }

    #[test]
    fn rubbish_is_an_error_not_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        std::fs::write(&path, vec![0x55u8; 50_000]).unwrap();
        let source = FileOpener.open(&Locator::File(path)).unwrap();
        assert!(Decoder::open(source).is_err());
    }

    #[test]
    fn channel_layouts_fold_to_stereo() {
        let mut out = Vec::new();
        to_stereo(&[0.5, -0.5], 1, &mut out);
        assert_eq!(out, [0.5, 0.5, -0.5, -0.5]);
        for channels in 3..=8 {
            out.clear();
            to_stereo(&vec![1.0; channels * 4], channels, &mut out);
            assert_eq!(out.len(), 8);
            assert!(out.iter().all(|s| *s > 0.5 && *s <= 1.3), "{channels}: {out:?}");
        }
    }
}
