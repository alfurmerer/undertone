//! The settings model. Every field has a default, so an old or partial
//! `settings.toml` always loads.

use crate::audio::dsp::equalizer::EqualizerSettings;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub general: General,
    pub audio: Audio,
    pub downloads: Downloads,
    pub privacy: Privacy,
    /// Themes, layout and visual effects. The UI owns this shape and its
    /// defaults; the backend only persists it and shares it between windows.
    pub appearance: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct General {
    pub start_with_windows: bool,
    pub start_in_tray: bool,
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    pub restore_session: bool,
    pub library_dirs: Vec<PathBuf>,
    pub watch_library: bool,
    pub language: String,
}

impl Default for General {
    fn default() -> Self {
        Self {
            start_with_windows: false,
            start_in_tray: false,
            minimize_to_tray: false,
            close_to_tray: true,
            restore_session: true,
            library_dirs: Vec::new(),
            watch_library: true,
            language: "en".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGainMode {
    Off,
    #[default]
    Track,
    Album,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Audio {
    /// Empty means "follow the Windows default device".
    pub output_device: String,
    pub crossfade_secs: f32,
    pub replay_gain: ReplayGainMode,
    pub replay_gain_preamp_db: f32,
    pub equalizer: EqualizerSettings,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            output_device: String::new(),
            crossfade_secs: 0.0,
            replay_gain: ReplayGainMode::Track,
            replay_gain_preamp_db: 0.0,
            equalizer: EqualizerSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PreferredFormat {
    /// FLAC, ALAC or WAV when the source has it, otherwise the best lossy file.
    #[default]
    Lossless,
    Mp3,
    Ogg,
    /// The smallest file on offer.
    Smallest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Downloads {
    pub directory: PathBuf,
    pub template: String,
    pub preferred_format: PreferredFormat,
    pub max_concurrent: usize,
    pub fetch_metadata: bool,
    pub embed_artwork: bool,
}

impl Default for Downloads {
    fn default() -> Self {
        Self {
            directory: PathBuf::new(),
            template: crate::system::filesystem::DEFAULT_TEMPLATE.into(),
            preferred_format: PreferredFormat::default(),
            max_concurrent: 3,
            fetch_metadata: true,
            embed_artwork: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Privacy {
    /// Blocks every network request the app would make.
    pub local_only: bool,
    pub save_play_history: bool,
    pub save_search_history: bool,
    /// Lets ListenBrainz say which songs go with the one being played.
    pub ask_listeners: bool,
}

impl Default for Privacy {
    fn default() -> Self {
        Self { local_only: false, save_play_history: true, save_search_history: true, ask_listeners: true }
    }
}

impl Settings {
    /// Forces every value into the range the rest of the app relies on.
    pub fn normalised(mut self) -> Self {
        let finite = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
        self.audio.crossfade_secs = finite(self.audio.crossfade_secs, 0.0).clamp(0.0, 12.0);
        self.audio.replay_gain_preamp_db =
            finite(self.audio.replay_gain_preamp_db, 0.0).clamp(-12.0, 12.0);
        self.audio.equalizer = self.audio.equalizer.normalised();
        self.downloads.max_concurrent = self.downloads.max_concurrent.clamp(1, 8);
        if self.downloads.template.trim().is_empty() {
            self.downloads.template = crate::system::filesystem::DEFAULT_TEMPLATE.into();
        }
        self.general.library_dirs.dedup();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_fills_in_defaults() {
        let s: Settings = toml::from_str("[audio]\ncrossfadeSecs = 4.0\n").unwrap();
        assert_eq!(s.audio.crossfade_secs, 4.0);
        assert!(s.general.close_to_tray);
        assert_eq!(s.downloads.max_concurrent, 3);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let mut s = Settings::default();
        s.audio.crossfade_secs = f32::NAN;
        s.downloads.max_concurrent = 900;
        let s = s.normalised();
        assert_eq!(s.audio.crossfade_secs, 0.0);
        assert_eq!(s.downloads.max_concurrent, 8);
    }

    #[test]
    fn settings_round_trip_through_toml() {
        let mut s = Settings::default();
        s.appearance.insert("accent".into(), serde_json::json!("#ff8800"));
        s.appearance.insert("nested".into(), serde_json::json!({ "a": [1, 2], "b": 0.5 }));
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), s);
    }
}
