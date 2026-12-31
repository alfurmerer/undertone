//! Media keys, the system's volume overlay and the lock screen.
//!
//! Cover loading can block, which is why the updates run on their own thread.

use crate::audio::engine::PlayState;
use crate::model::Track;
use crossbeam_channel::{Receiver, Sender, unbounded};
use serde::Deserialize;
use std::path::PathBuf;
use tauri::AppHandle;

/// What a media key asks for.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Command {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekBy(f64),
    SeekTo(f64),
}

enum Update {
    Track(Option<Box<(Track, Option<PathBuf>)>>),
    Playback { state: PlayState, position: f64 },
}

pub struct SystemMedia {
    updates: Option<Sender<Update>>,
}

impl SystemMedia {
    /// Must be called on the main thread, whose event loop serves Windows.
    pub fn start(handle: &AppHandle, on_command: impl Fn(Command) + Send + Sync + 'static) -> Self {
        let updates = platform::start(handle, on_command);
        if updates.is_none() {
            tracing::warn!("media keys are not available");
        }
        Self { updates }
    }

    pub fn set_track(&self, track: Option<(Track, Option<PathBuf>)>) {
        self.send(Update::Track(track.map(Box::new)));
    }

    pub fn set_playback(&self, state: PlayState, position: f64) {
        self.send(Update::Playback { state, position });
    }

    fn send(&self, update: Update) {
        if let Some(updates) = &self.updates {
            let _ = updates.send(update);
        }
    }
}

#[cfg(not(target_os = "android"))]
mod platform {
    use super::*;
    use souvlaki::{
        MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection,
    };
    use std::time::Duration;

    pub fn start(_: &AppHandle, on_command: impl Fn(Command) + Send + 'static) -> Option<Sender<Update>> {
        let window = hidden_window()?;
        let (tx, rx) = unbounded();
        std::thread::Builder::new().name("media-controls".into()).spawn(move || run(window, rx, on_command)).ok()?;
        Some(tx)
    }

    fn translate(event: MediaControlEvent) -> Option<Command> {
        let signed = |d: SeekDirection, secs: f64| if d == SeekDirection::Forward { secs } else { -secs };
        Some(match event {
            MediaControlEvent::Play => Command::Play,
            MediaControlEvent::Pause => Command::Pause,
            MediaControlEvent::Toggle => Command::Toggle,
            MediaControlEvent::Next => Command::Next,
            MediaControlEvent::Previous => Command::Previous,
            MediaControlEvent::Stop => Command::Stop,
            MediaControlEvent::Seek(d) => Command::SeekBy(signed(d, 10.0)),
            MediaControlEvent::SeekBy(d, by) => Command::SeekBy(signed(d, by.as_secs_f64())),
            MediaControlEvent::SetPosition(MediaPosition(at)) => Command::SeekTo(at.as_secs_f64()),
            _ => return None,
        })
    }

    fn run(window: isize, rx: Receiver<Update>, on_command: impl Fn(Command) + Send + 'static) {
        let config = PlatformConfig {
            display_name: "Undertone",
            dbus_name: "undertone",
            hwnd: Some(window as *mut std::ffi::c_void),
        };
        let mut controls = match MediaControls::new(config) {
            Ok(controls) => controls,
            Err(e) => return tracing::warn!("media controls: {e:?}"),
        };
        if let Err(e) = controls.attach(move |event| {
            if let Some(command) = translate(event) {
                on_command(command);
            }
        }) {
            return tracing::warn!("media controls: {e:?}");
        }
        while let Ok(update) = rx.recv() {
            let result = match update {
                Update::Track(Some(update)) => {
                    let (track, cover) = *update;
                    // Windows only takes paths written with its own separators.
                    let cover = cover.map(|p| format!("file://{}", p.components().collect::<PathBuf>().display()));
                    let metadata = |cover_url| MediaMetadata {
                        title: Some(&track.title),
                        artist: Some(&track.artist),
                        album: Some(&track.album),
                        cover_url,
                        duration: track.duration_ms.map(|ms| Duration::from_millis(ms.max(0) as u64)),
                    };
                    let shown = controls.set_metadata(metadata(cover.as_deref()));
                    if shown.is_err() && cover.is_some() {
                        // One bad picture must not cost the title.
                        controls.set_metadata(metadata(None))
                    } else {
                        shown
                    }
                }
                Update::Track(None) => controls.set_playback(MediaPlayback::Stopped),
                Update::Playback { state, position } => {
                    let progress = Some(MediaPosition(Duration::from_secs_f64(position.max(0.0))));
                    controls.set_playback(match state {
                        PlayState::Playing | PlayState::Loading => MediaPlayback::Playing { progress },
                        PlayState::Paused => MediaPlayback::Paused { progress },
                        PlayState::Stopped => MediaPlayback::Stopped,
                    })
                }
            };
            if let Err(e) = result {
                tracing::debug!("media controls: {e:?}");
            }
        }
    }

    /// Windows ties media keys to a window, but Undertone's own come and go.
    #[cfg(windows)]
    fn hidden_window() -> Option<isize> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WS_EX_TOOLWINDOW, WS_POPUP};
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (class, title) = (wide("STATIC"), wide("Undertone"));
        // SAFETY: both strings end in a zero and outlive the call; every other
        // argument may be null.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        (!window.is_null()).then_some(window as isize)
    }

    /// Only Windows needs one.
    #[cfg(not(windows))]
    fn hidden_window() -> Option<isize> {
        Some(0)
    }
}

#[cfg(target_os = "android")]
mod platform {
    use super::*;
    use crate::system::phone::Phone;
    use serde_json::json;
    use std::time::Instant;
    use tauri::Manager;
    use tauri::ipc::{Channel, InvokeResponseBody};

    /// Starts the Kotlin service that owns the notification, the lock screen
    /// controls and the right to keep playing in the background.
    pub fn start(handle: &AppHandle, on_command: impl Fn(Command) + Send + Sync + 'static) -> Option<Sender<Update>> {
        let (tx, rx) = unbounded();
        let handle = handle.clone();
        std::thread::Builder::new().name("media-controls".into()).spawn(move || run(handle, rx, on_command)).ok()?;
        Some(tx)
    }

    fn run(handle: AppHandle, rx: Receiver<Update>, on_command: impl Fn(Command) + Send + Sync + 'static) {
        let phone = &handle.state::<Phone>().0;
        let channel = Channel::<serde_json::Value>::new(move |body: InvokeResponseBody| {
            #[derive(Deserialize)]
            struct Event {
                command: Command,
            }
            if let Ok(event) = body.deserialize::<Event>() {
                on_command(event.command);
            }
            Ok(())
        });
        if let Err(e) = phone.run_mobile_plugin::<()>("listen", json!({ "channel": channel })) {
            return tracing::warn!("media controls: {e}");
        }

        let mut track = json!({});
        let mut shown: Option<(PlayState, f64, Instant)> = None;
        while let Ok(update) = rx.recv() {
            match update {
                Update::Track(Some(update)) => {
                    let (t, cover) = *update;
                    track = json!({
                        "title": t.title, "artist": t.artist, "album": t.album,
                        "cover": cover, "durationMs": t.duration_ms.unwrap_or(0),
                    });
                }
                Update::Track(None) => track = json!({}),
                Update::Playback { state, position } => {
                    // The phone counts along by itself; only jumps are news.
                    let expected = shown.map(|(s, at, when)| {
                        (s, if s == PlayState::Playing { at + when.elapsed().as_secs_f64() } else { at })
                    });
                    if expected.is_some_and(|(s, at)| s == state && (at - position).abs() < 1.5) {
                        continue;
                    }
                    shown = Some((state, position, Instant::now()));
                }
            }
            let (state, position) = shown.map_or((PlayState::Stopped, 0.0), |(s, at, when)| {
                (s, if s == PlayState::Playing { at + when.elapsed().as_secs_f64() } else { at })
            });
            let mut message = track.clone();
            message["active"] = json!(track.get("title").is_some() && state != PlayState::Stopped);
            message["playing"] = json!(matches!(state, PlayState::Playing | PlayState::Loading));
            message["positionMs"] = json!((position * 1000.0) as i64);
            if let Err(e) = phone.run_mobile_plugin::<()>("media", message) {
                tracing::debug!("media controls: {e}");
            }
        }
    }
}
