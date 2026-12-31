//! Runs the real engine on the real output device, at zero volume.
//! Skipped on machines without a sound device.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use undertone_lib::audio::engine::{Engine, EngineConfig, Event, PlayItem, PlayState};
use undertone_lib::audio::source::Locator;
use undertone_lib::audio::stream::DefaultOpener;
use undertone_lib::net::Net;

struct Rig {
    engine: Engine,
    events: Receiver<Event>,
    dir: tempfile::TempDir,
    _runtime: tokio::runtime::Runtime,
}

fn rig(crossfade_secs: f32) -> Option<Rig> {
    if undertone_lib::audio::output::devices().is_empty() {
        eprintln!("skipped: no sound device");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let opener =
        DefaultOpener::new(Arc::new(Net::default()), runtime.handle().clone(), dir.path().into());
    let (tx, events) = channel();
    let config = EngineConfig {
        device_id: String::new(),
        equalizer: Default::default(),
        crossfade_secs,
        volume: 0.0,
        speed: 1.0,
    };
    let engine = Engine::start(Arc::new(opener), config, move |e| drop(tx.send(e))).unwrap();
    Some(Rig { engine, events, dir, _runtime: runtime })
}

fn wav(dir: &Path, name: &str, secs: f32) -> PathBuf {
    let path = dir.join(name);
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for i in 0..(secs * 44_100.0) as i32 * 2 {
        w.write_sample((i % 100 * 50) as i16).unwrap();
    }
    w.finalize().unwrap();
    path
}

fn item(id: u64, path: PathBuf) -> PlayItem {
    PlayItem { id, locator: Locator::File(path), gain: 1.0 }
}

impl Rig {
    /// Returns the first event `pick` accepts, and how long it took.
    fn wait<T>(&self, what: &str, pick: impl Fn(&Event) -> Option<T>) -> (T, Duration) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(100))
                && let Some(value) = pick(&event)
            {
                return (value, start.elapsed());
            }
        }
        panic!("never saw: {what}");
    }

    fn wait_state(&self, wanted: PlayState) -> Duration {
        self.wait(&format!("{wanted:?}"), |e| matches!(e, Event::State(s) if *s == wanted).then_some(())).1
    }

    fn position(&self) -> f64 {
        self.wait("position", |e| match e {
            Event::Position { secs, .. } => Some(*secs),
            _ => None,
        })
        .0
    }
}

#[test]
fn tracks_follow_each_other_without_a_gap() {
    let Some(rig) = rig(0.0) else { return };
    let (a, b) = (wav(rig.dir.path(), "a.wav", 1.0), wav(rig.dir.path(), "b.wav", 1.0));
    rig.engine.load(item(1, a), 0.0, true);
    rig.engine.set_next(Some(item(2, b)));
    let latency = rig.wait_state(PlayState::Playing);
    assert!(latency < Duration::from_millis(700), "slow start: {latency:?}");
    let started = Instant::now();
    rig.wait("second track", |e| matches!(e, Event::Started { id: 2 }).then_some(()));
    rig.wait("the end", |e| matches!(e, Event::Finished { id: 2 }).then_some(()));
    // Two one-second files take two seconds: nothing added, nothing lost.
    let took = started.elapsed().as_secs_f32();
    assert!((1.8..2.35).contains(&took), "{took} s");
}

#[test]
fn seeking_pausing_and_resuming_keep_the_position() {
    let Some(rig) = rig(0.0) else { return };
    rig.engine.load(item(1, wav(rig.dir.path(), "a.wav", 20.0)), 0.0, true);
    rig.wait_state(PlayState::Playing);
    rig.engine.seek(10.0);
    rig.wait_state(PlayState::Loading);
    rig.wait_state(PlayState::Playing);
    std::thread::sleep(Duration::from_millis(500));
    rig.engine.pause();
    rig.wait_state(PlayState::Paused);
    let at = rig.position();
    assert!((10.3..10.9).contains(&at), "paused at {at}");
    // Ten seeks while paused must neither block nor lose the last one.
    (0..10).for_each(|i| rig.engine.seek(i as f64));
    rig.engine.seek(15.0);
    std::thread::sleep(Duration::from_millis(200));
    while rig.events.try_recv().is_ok() {}
    rig.engine.play();
    rig.wait_state(PlayState::Playing);
    let at = rig.position();
    assert!((14.9..15.3).contains(&at), "resumed at {at}");
}

#[test]
fn crossfade_starts_the_next_track_early() {
    let Some(rig) = rig(1.0) else { return };
    let (a, b) = (wav(rig.dir.path(), "a.wav", 3.0), wav(rig.dir.path(), "b.wav", 3.0));
    rig.engine.load(item(1, a), 0.0, true);
    rig.engine.set_next(Some(item(2, b)));
    rig.wait_state(PlayState::Playing);
    let (_, took) = rig.wait("second track", |e| matches!(e, Event::Started { id: 2 }).then_some(()));
    assert!((1.8..2.3).contains(&took.as_secs_f32()), "{took:?}");
}

#[test]
fn speed_shortens_playback() {
    let Some(rig) = rig(0.0) else { return };
    rig.engine.set_speed(2.0);
    rig.engine.load(item(1, wav(rig.dir.path(), "a.wav", 3.0)), 0.0, true);
    rig.wait_state(PlayState::Playing);
    let (_, took) = rig.wait("the end", |e| matches!(e, Event::Finished { .. }).then_some(()));
    assert!((1.3..1.8).contains(&took.as_secs_f32()), "{took:?}");
}

#[test]
fn a_broken_file_is_reported_and_the_engine_survives() {
    let Some(rig) = rig(0.0) else { return };
    let bad = rig.dir.path().join("bad.flac");
    std::fs::write(&bad, b"this is not music").unwrap();
    rig.engine.load(item(1, bad), 0.0, true);
    rig.wait("failure", |e| matches!(e, Event::Failed { id: 1, .. }).then_some(()));
    rig.engine.load(item(2, rig.dir.path().join("missing.flac")), 0.0, true);
    rig.wait("failure", |e| matches!(e, Event::Failed { id: 2, .. }).then_some(()));
    rig.engine.load(item(3, wav(rig.dir.path(), "a.wav", 0.5)), 0.0, true);
    rig.wait("the end", |e| matches!(e, Event::Finished { id: 3 }).then_some(()));
}
