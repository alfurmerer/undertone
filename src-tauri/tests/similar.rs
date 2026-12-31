//! A song played from search is followed by similar ones. Uses the real
//! player on the real output device, muted, with made-up sources.

use async_trait::async_trait;
use parking_lot::Mutex;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use undertone_lib::audio::engine::PlayState;
use undertone_lib::audio::queue::Repeat;
use undertone_lib::audio::source::Locator;
use undertone_lib::audio::stream::DefaultOpener;
use undertone_lib::error::Result;
use undertone_lib::library::{Database, tracks};
use undertone_lib::model::Track;
use undertone_lib::net::Net;
use undertone_lib::player::{Notice, Player, Snapshot, StreamResolver, Suggester};
use undertone_lib::settings::SettingsStore;

struct Files(std::path::PathBuf);

#[async_trait]
impl StreamResolver for Files {
    async fn resolve(&self, _: &Track) -> Result<Locator> {
        Ok(Locator::File(self.0.clone()))
    }
}

/// Hands out songs in order once allowed to, and remembers the seeds.
struct Advice {
    songs: Vec<i64>,
    allowed: Semaphore,
    seeds: Mutex<Vec<Vec<i64>>>,
}

#[async_trait]
impl Suggester for Advice {
    async fn similar(&self, seeds: Vec<i64>, known: Vec<i64>, limit: usize) -> Result<(i64, Vec<i64>)> {
        self.seeds.lock().push(seeds.clone());
        self.allowed.acquire().await.unwrap().forget();
        let found: Vec<i64> = self.songs.iter().copied().filter(|id| !known.contains(id)).take(limit).collect();
        // The first seed leads to a full batch, the last to what remains.
        let leader = if found.len() == limit { seeds[0] } else { *seeds.last().unwrap() };
        Ok((leader, found))
    }
}

struct Rig {
    player: Arc<Player>,
    advice: Arc<Advice>,
    ids: Vec<i64>,
    empty_handed: Arc<Mutex<usize>>,
    _dir: tempfile::TempDir,
    _runtime: tokio::runtime::Runtime,
}

fn wav(path: &Path, secs: f32) {
    let spec =
        hound::WavSpec { channels: 2, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for _ in 0..(secs * 44_100.0) as i32 * 2 {
        w.write_sample(0i16).unwrap();
    }
    w.finalize().unwrap();
}

/// `songs` tracks, of which the first `similar` after the seed can be
/// suggested. `answers` says how many questions are answered right away.
fn rig(secs: f32, songs: usize, similar: usize, answers: usize) -> Option<Rig> {
    if undertone_lib::audio::output::devices().is_empty() {
        eprintln!("skipped: no sound device");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let file = dir.path().join("a.wav");
    wav(&file, secs);
    let db = Arc::new(Database::open(&dir.path().join("t.db")).unwrap());
    let all: Vec<Track> = (0..songs)
        .map(|n| Track { provider: "test".into(), provider_ref: n.to_string(), title: format!("Song {n}"), ..Default::default() })
        .collect();
    let ids = tracks::ensure_ids(&db, &all).unwrap();
    let advice = Arc::new(Advice {
        songs: ids[1..=similar].to_vec(),
        allowed: Semaphore::new(answers),
        seeds: Mutex::default(),
    });
    let empty_handed = Arc::new(Mutex::new(0));
    let count = empty_handed.clone();
    let opener = DefaultOpener::new(Arc::new(Net::default()), runtime.handle().clone(), dir.path().into());
    let player = Player::new(
        Arc::new(opener),
        Arc::new(Files(file)),
        advice.clone(),
        db,
        Arc::new(SettingsStore::load(dir.path().join("s.toml"))),
        runtime.handle().clone(),
        move |notice| {
            if matches!(notice, Notice::NothingSimilar) {
                *count.lock() += 1;
            }
        },
        |_| {},
    )
    .unwrap();
    player.set_muted(true);
    Some(Rig { player, advice, ids, empty_handed, _dir: dir, _runtime: runtime })
}

impl Rig {
    fn wait(&self, what: &str, until: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let start = Instant::now();
        loop {
            let s = self.player.snapshot();
            if until(&s) {
                return s;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "{what}: {s:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn queue(&self) -> Vec<i64> {
        self.player.queue_page(0, 100).unwrap().iter().filter_map(|(_, t)| t.id).collect()
    }
}

fn playing(id: i64) -> impl Fn(&Snapshot) -> bool {
    move |s| s.moving && s.track.as_ref().is_some_and(|t| t.id == Some(id))
}

#[test]
fn similar_songs_follow_and_keep_coming() {
    let Some(r) = rig(30.0, 20, 14, 100) else { return };
    r.player.play_similar(r.ids[0], "Song 0".into());
    let s = r.wait("the first batch", |s| s.queue_length == 11);
    assert_eq!(s.similar_to.as_deref(), Some("Song 0"));
    assert_eq!(r.queue(), r.ids[..11]);
    r.wait("the chosen song plays", playing(r.ids[0]));

    // What the user adds comes first.
    r.player.enqueue(&[r.ids[19]], false);
    assert_eq!(r.queue()[..3], [r.ids[0], r.ids[19], r.ids[1]]);

    // More arrive before the last few are reached.
    let uid = r.player.queue_page(9, 1).unwrap()[0].0;
    r.player.play_entry(uid);
    // The second batch came from the song playing now, so that one leads.
    let s = r.wait("the second batch", |s| s.queue_length == 16);
    let current = s.track.unwrap();
    assert_eq!(s.similar_to, Some(current.title));
    assert_eq!(*r.advice.seeds.lock(), [vec![r.ids[0]], vec![r.ids[0], current.id.unwrap()]]);

    // A list chosen by the user has no similar songs after it.
    r.player.play_tracks(&r.ids[..2], 0, None);
    let s = r.wait("the list", playing(r.ids[0]));
    assert_eq!((s.queue_length, s.similar_to), (2, None));
    r.player.shutdown();
}

#[test]
fn next_waits_for_songs_that_are_on_their_way() {
    let Some(r) = rig(30.0, 5, 3, 0) else { return };
    r.player.play_similar(r.ids[0], "Song 0".into());
    r.wait("the chosen song plays", playing(r.ids[0]));
    r.player.next();
    // It reacts at once, and does not claim to have stopped.
    let s = r.player.snapshot();
    assert_eq!((s.moving, s.state), (false, PlayState::Loading));
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(r.player.snapshot().state, PlayState::Loading);
    r.advice.allowed.add_permits(100);
    r.wait("the next song", playing(r.ids[1]));

    // Clearing the queue is the end of it.
    r.player.clear_upcoming();
    let s = r.player.snapshot();
    assert_eq!((s.queue_length, s.similar_to), (2, None));
    r.player.shutdown();
}

#[test]
fn a_song_that_ends_first_waits_too() {
    let Some(r) = rig(0.4, 5, 3, 0) else { return };
    r.player.play_similar(r.ids[0], "Song 0".into());
    r.wait("the chosen song plays", |s| s.finding_similar && s.state == PlayState::Playing);
    std::thread::sleep(Duration::from_millis(900));
    let s = r.player.snapshot();
    assert_eq!((s.moving, s.state), (false, PlayState::Loading));
    r.advice.allowed.add_permits(100);
    r.wait("the next song", |s| s.track.as_ref().is_some_and(|t| t.id != Some(r.ids[0])));
    r.player.shutdown();
}

#[test]
fn finding_nothing_is_said_only_when_a_song_is_due() {
    let Some(r) = rig(30.0, 2, 0, 100) else { return };
    r.player.play_similar(r.ids[0], "Song 0".into());
    r.wait("the search ends", |s| !s.finding_similar && s.moving);
    assert_eq!(*r.empty_handed.lock(), 0);
    let asked = r.advice.seeds.lock().len();
    // Changes to the queue do not make it ask again during the same song.
    r.player.set_repeat(Repeat::One);
    r.player.set_repeat(Repeat::Off);
    assert_eq!(r.advice.seeds.lock().len(), asked);
    r.player.shutdown();

    let Some(r) = rig(30.0, 2, 0, 0) else { return };
    r.player.play_similar(r.ids[0], "Song 0".into());
    r.wait("the chosen song plays", playing(r.ids[0]));
    r.player.next();
    r.advice.allowed.add_permits(100);
    let s = r.wait("the search ends", |s| !s.finding_similar);
    assert_eq!((*r.empty_handed.lock(), s.state), (1, PlayState::Stopped));
    // Play starts the song again.
    r.player.play();
    r.wait("the same song", playing(r.ids[0]));
    r.player.shutdown();
}
