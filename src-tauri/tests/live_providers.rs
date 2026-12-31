//! Checks against the real services. They need the internet and depend on
//! servers we do not control, so they only run when asked for:
//! `cargo test --test live_providers -- --ignored`

use std::sync::Arc;
use undertone_lib::audio::decoder::Decoder;
use undertone_lib::audio::source::{Locator, SourceOpener};
use undertone_lib::audio::stream::DefaultOpener;
use undertone_lib::downloads::metadata::MetadataLookup;
use undertone_lib::library::Database;
use undertone_lib::model::{Availability, Track};
use undertone_lib::net::Net;
use undertone_lib::providers::Registry;
use undertone_lib::recommend::GENRES;
use undertone_lib::providers::traits::{SearchKind, SearchRequest, SearchResults};
use undertone_lib::settings::SettingsStore;
use undertone_lib::similar::Similar;

struct Live {
    dir: tempfile::TempDir,
    runtime: tokio::runtime::Runtime,
    net: Arc<Net>,
    registry: Arc<Registry>,
    similar: Similar,
}

fn live() -> Live {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let db = Arc::new(Database::open(&dir.path().join("t.db")).unwrap());
    let net = Arc::new(Net::default());
    let registry = Arc::new(Registry::new(db.clone(), net.clone()));
    let settings = Arc::new(SettingsStore::load(dir.path().join("s.toml")));
    let similar = Similar::new(registry.clone(), db, settings, net.clone());
    Live { dir, runtime, net, registry, similar }
}

impl Live {
    fn search(&self, provider: &str, kind: SearchKind, text: &str) -> SearchResults {
        let p = self.registry.get(provider).unwrap();
        let request = SearchRequest { text: text.into(), kind, limit: 10 };
        self.runtime.block_on(p.search(&request)).unwrap()
    }

    fn open_collection(&self, results: &SearchResults) -> Vec<Track> {
        let c = &results.collections[0];
        let p = self.registry.get(&c.provider).unwrap();
        let detail = self.runtime.block_on(p.collection(c)).unwrap();
        println!("{} / {}: {} tracks, {} related", c.provider, c.title, detail.tracks.len(), detail.related.len());
        detail.tracks
    }

    /// Resolves a track and decodes its first blocks.
    fn decode(&self, t: &Track) {
        let locator = self.runtime.block_on(self.registry.get(&t.provider).unwrap().resolve(t)).unwrap();
        self.decode_locator(&locator, &t.title);
    }

    fn decode_locator(&self, locator: &Locator, name: &str) {
        let opener =
            DefaultOpener::new(self.net.clone(), self.runtime.handle().clone(), self.dir.path().to_path_buf());
        let source = opener.open(locator).unwrap();
        let mut decoder = Decoder::open(source).unwrap();
        let info = decoder.info.clone();
        let mut samples = Vec::new();
        let mut total = 0;
        while total < 48_000 && decoder.next_block(&mut samples).unwrap().is_some() {
            total += samples.len();
        }
        println!("decoded {total} samples of {name}: {info:?}");
        assert!(total >= 48_000, "only {total} samples");
    }
}

impl Live {
    /// Checks two batches of songs that follow the first playable result.
    fn follow(&self, provider: &str, text: &str) -> Vec<Track> {
        let found = self.search(provider, SearchKind::Tracks, text);
        let seed = found.tracks.iter().find(|t| t.availability.is_playable()).unwrap();
        println!("{provider}: {} by {} ({})", seed.title, seed.artist, seed.genre);
        let mut known = Vec::new();
        let mut seeds = vec![seed.clone()];
        for _ in 0..3 {
            let started = std::time::Instant::now();
            let (leader, batch) = self.runtime.block_on(self.similar.find(&seeds, &known, 10)).unwrap();
            println!("  {:?}, led by {}", started.elapsed(), seeds[leader].title);
            seeds = vec![seeds[leader].clone(), batch.last().unwrap().clone()];
            for t in &batch {
                println!("  {} by {} ({}, {})", t.title, t.artist, t.genre, t.provider);
                assert_ne!(t.title.to_lowercase(), seed.title.to_lowercase());
                assert!(!known.iter().any(|k: &Track| k.title == t.title), "{} came twice", t.title);
                assert!(t.availability == Availability::Full || t.availability == seed.availability);
            }
            known.extend(batch);
        }
        assert!(known.len() >= 8, "only {}", known.len());
        known
    }
}

#[test]
#[ignore = "uses the internet"]
fn similar_to_a_file_in_an_empty_library() {
    let l = live();
    let seed = Track { provider: "local".into(), title: "Fade to Black".into(), artist: "Metallica".into(), genre: "Metal".into(), duration_ms: Some(417_000), ..Default::default() };
    let (_, found) = l.runtime.block_on(l.similar.find(&[seed], &[], 10)).unwrap();
    println!("{:?}", found.iter().map(|t| (&t.title, &t.artist, &t.provider)).collect::<Vec<_>>());
    assert!(found.len() >= 5 && found.iter().any(|t| t.artist == "Iron Maiden"));
}

#[test]
#[ignore = "uses the internet"]
fn similar_on_audius() {
    let l = live();
    l.decode(&l.follow("audius", "night drive")[0]);
}

#[test]
#[ignore = "uses the internet"]
fn similar_on_the_internet_archive() {
    let l = live();
    l.decode(&l.follow("archive", "ambient piano")[0]);
}

#[test]
#[ignore = "uses the internet"]
fn similar_on_itunes() {
    let l = live();
    let found = l.follow("itunes", "metallica fade to black");
    let artists: std::collections::HashSet<&str> = found.iter().map(|t| t.artist.as_str()).collect();
    assert!(artists.len() >= 5, "{artists:?}");
    l.decode(&found[0]);
    // A song listeners do not know still leads somewhere.
    l.follow("itunes", "ludwig van beethoven moonlight sonata");
}

#[test]
#[ignore = "uses the internet"]
fn audius() {
    let l = live();
    let found = l.search("audius", SearchKind::Tracks, "night drive");
    let t = found.tracks.iter().find(|t| t.availability == Availability::Full).unwrap();
    l.decode(t);
    assert!(!l.search("audius", SearchKind::Genres, "house").tracks.is_empty());
    assert!(!l.open_collection(&l.search("audius", SearchKind::Playlists, "chill")).is_empty());
    assert!(!l.open_collection(&l.search("audius", SearchKind::Albums, "night")).is_empty());
    assert!(!l.open_collection(&l.search("audius", SearchKind::Artists, "zedd")).is_empty());
    let p = l.registry.get("audius").unwrap();
    let shelves = l.runtime.block_on(p.discover()).unwrap();
    assert!(shelves.iter().all(|s| !s.tracks.is_empty() || !s.collections.is_empty()));
}

#[test]
#[ignore = "uses the internet"]
fn internet_archive() {
    let l = live();
    let albums = l.search("archive", SearchKind::Albums, "grateful dead");
    assert!(!albums.collections.is_empty());
    let p = l.registry.get("archive").unwrap();
    let shelves = l.runtime.block_on(p.discover()).unwrap();
    let detail = l.runtime.block_on(p.collection(&shelves[0].collections[0])).unwrap();
    println!("{}: {} tracks", detail.collection.title, detail.tracks.len());
    let t = detail.tracks.iter().find(|t| t.downloadable).unwrap();
    l.decode(t);
    let options = l.runtime.block_on(p.downloads(t)).unwrap();
    println!("{options:?}");
    assert!(!options.is_empty());
}

#[test]
#[ignore = "uses the internet"]
fn internet_archive_songs() {
    let l = live();
    let songs = l.search("archive", SearchKind::Tracks, "ambient piano");
    println!("{:?}", songs.tracks.iter().map(|t| (&t.title, &t.artist, &t.codec)).collect::<Vec<_>>());
    assert!(!songs.tracks.is_empty());
}

#[test]
#[ignore = "uses the internet"]
fn itunes_previews() {
    let l = live();
    let found = l.search("itunes", SearchKind::Tracks, "daft punk");
    let t = found.tracks.iter().find(|t| t.availability == Availability::Preview).unwrap();
    assert!(!t.downloadable);
    l.decode(t);
    assert!(!l.open_collection(&l.search("itunes", SearchKind::Albums, "discovery")).is_empty());
    assert!(!l.open_collection(&l.search("itunes", SearchKind::Artists, "daft punk")).is_empty());
}

#[test]
#[ignore = "uses the internet"]
fn podcasts() {
    let l = live();
    let shows = l.search("podcasts", SearchKind::Podcasts, "song exploder");
    let episodes = l.open_collection(&shows);
    l.decode(&episodes[0]);
}

#[test]
#[ignore = "uses the internet"]
fn radio() {
    let l = live();
    let stations = l.search("radio", SearchKind::Stations, "jazz");
    assert!(stations.tracks.iter().all(|t| t.availability == Availability::Live));
    // Any single station may be off the air.
    let t = stations.tracks.iter().find(|t| t.codec == "MP3").unwrap();
    l.decode(t);
}

#[test]
#[ignore = "uses the internet"]
fn segmented_streams() {
    let l = live();
    let url = "https://devstreaming-cdn.apple.com/videos/streaming/examples/img_bipbop_adv_example_fmp4/a1/prog_index.m3u8";
    let locator = Locator::Hls { url: url.into(), headers: Vec::new() };
    l.decode_locator(&locator, "Apple's HLS sample");
    // Joined segments must also be seekable.
    let opener = DefaultOpener::new(l.net.clone(), l.runtime.handle().clone(), l.dir.path().to_path_buf());
    let mut decoder = Decoder::open(opener.open(&locator).unwrap()).unwrap();
    decoder.seek(300.0).unwrap();
    let mut samples = Vec::new();
    assert!(decoder.next_block(&mut samples).unwrap().is_some());
}

#[test]
#[ignore = "uses the internet"]
fn musicbrainz() {
    let l = live();
    let lookup = MetadataLookup::new(l.net.clone());
    let m = l.runtime.block_on(lookup.confident("Around the World", "Daft Punk", Some(429_000))).unwrap();
    println!("{m:?}");
    let m = m.expect("a confident match");
    assert_eq!(m.album, "Homework");
    let cover = l.runtime.block_on(lookup.picture(&m.cover_url)).unwrap();
    assert!(cover.is_some_and(|c| c.len() > 1000));
}

#[test]
#[ignore = "uses the internet"]
fn sources_without_credentials_say_so() {
    let l = live();
    for id in ["jamendo", "soundcloud", "youtube"] {
        let p = l.registry.get(id).unwrap();
        let request = SearchRequest { text: "x".into(), kind: SearchKind::Tracks, limit: 1 };
        let e = l.runtime.block_on(p.search(&request)).unwrap_err();
        assert_eq!(e.kind(), "credentials", "{e}");
        assert!(!l.registry.active().iter().any(|p| p.info().id == id));
    }
}

#[test]
#[ignore = "uses the internet"]
fn recommended_albums() {
    let l = live();
    for id in ["itunes", "archive", "audius"] {
        let source = l.registry.get(id).unwrap();
        let found = l.runtime.block_on(source.albums(None)).unwrap();
        println!("{id}, any genre: {}", found.len());
        assert!(found.len() >= 10, "{id}");
    }
    let mut thin = Vec::new();
    for genre in GENRES {
        for id in ["itunes", "archive"] {
            let found = l.runtime.block_on(l.registry.get(id).unwrap().albums(Some(genre))).unwrap();
            println!("{id} {}: {}", genre.id, found.len());
            assert!(found.iter().all(|c| !c.title.is_empty() && c.art.is_some()));
            if found.len() < 24 {
                thin.push((id, genre.id, found.len()));
            }
        }
    }
    println!("few albums: {thin:?}");
    for genre in ["jazz", "kpop"] {
        let g = GENRES.iter().find(|g| g.id == genre).unwrap();
        let album = l.runtime.block_on(l.registry.get("itunes").unwrap().albums(Some(g))).unwrap().remove(0);
        let detail = l.runtime.block_on(l.registry.get("itunes").unwrap().collection(&album)).unwrap();
        println!("{}: {} songs", album.title, detail.tracks.len());
        assert!(!detail.tracks.is_empty());
    }
}

#[test]
#[ignore]
fn youtube_links() {
    let live = live();
    let link = "https://music.youtube.com/watch?v=dQw4w9WgXcQ";
    assert!(live.registry.for_link(link).unwrap().is_err(), "off until the user turns it on");
    live.registry.set_enabled("youtube", true).unwrap();
    let youtube = live.registry.for_link(link).unwrap().unwrap();
    let song = live.runtime.block_on(youtube.open_link(link)).unwrap();
    println!("{} by {}", song.title, song.artist);
    assert_eq!((song.artist.as_str(), song.availability), ("Rick Astley", Availability::Embedded));
    assert!(live.runtime.block_on(youtube.open_link("https://youtu.be/zzzzzzzzzzz")).is_err());
    let ids = ["dQw4w9WgXcQ".to_owned(), "zzzzzzzzzzz".to_owned()];
    assert_eq!(live.runtime.block_on(youtube.describe(&ids)).unwrap().len(), 1);

    // Without a key, what follows comes from the other sources.
    let (_, next) = live.runtime.block_on(live.similar.find(&[song], &[], 6)).unwrap();
    next.iter().for_each(|t| println!("  then {} by {} ({})", t.title, t.artist, t.provider));
    assert!(next.len() >= 3);
}
