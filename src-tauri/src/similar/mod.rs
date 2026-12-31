//! Finds songs that go well with another one.
//!
//! Advice comes from whoever knows best: a source that relates its own songs,
//! listening habits collected by ListenBrainz, or the genres and artists in
//! the user's library. This module asks them, then picks a varied handful.

mod listeners;
pub mod names;

use crate::error::{Error, Result, blocking};
use crate::library::{Database, tracks};
use crate::model::{Availability, LOCAL, Track};
use crate::net::Net;
use crate::player::Suggester;
use crate::providers::Registry;
use crate::providers::traits::{Named, Provider, SearchKind, SearchRequest, SimilarRequest, Suggestion, ranked};
use crate::settings::SettingsStore;
use async_trait::async_trait;
use futures_util::future::join_all;
use listeners::Listeners;
use names::{artist_key, genre_parts, is_same_piece, title_key};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Asked from each source, so that there is something to choose from.
const CANDIDATES: usize = 40;
/// With fewer close songs than this, looser ones are taken too.
const FEW: usize = 3;
/// Songs by one artist in a batch, unless there is nothing else.
const PER_ARTIST: usize = 2;
/// Longer than this is a DJ set or a whole album in one file.
const LONG_MS: i64 = 12 * 60_000;
/// Shorter than this is an intro or a sound effect.
const SHORT_MS: i64 = 45_000;

pub struct Similar {
    registry: Arc<Registry>,
    db: Arc<Database>,
    settings: Arc<SettingsStore>,
    listeners: Listeners,
}

impl Similar {
    pub fn new(registry: Arc<Registry>, db: Arc<Database>, settings: Arc<SettingsStore>, net: Arc<Net>) -> Self {
        Self { registry, db, settings, listeners: Listeners::new(net) }
    }

    /// Up to `limit` songs to play after the first seed, none of them a version
    /// of a seed or of anything in `known`. The other seeds help out when the
    /// first has little left. Returns which seed led, and the songs.
    pub async fn find(&self, seeds: &[Track], known: &[Track], limit: usize) -> Result<(usize, Vec<Track>)> {
        let (seeds, known): (Vec<_>, Vec<_>) = (seeds.iter().map(as_song).collect(), known.iter().map(as_song).collect());
        let Some(first) = seeds.first() else { return Ok((0, Vec::new())) };
        let known: HashSet<String> = known.iter().chain(&seeds).map(|t| title_key(&t.title)).collect();
        let sources = self.registry.active();
        let mut found = Vec::new();
        let mut leader = 0;
        // Whoever plays full songs should not get excerpts, if it can be helped.
        let excerpts = first.availability == Availability::Preview;
        for (i, seed) in seeds.iter().enumerate() {
            if found.is_empty() {
                leader = i;
            }
            let request = self.request(&sources, seed, &known).await;
            // Its own source and the library know best.
            let near = sources.iter().filter(|p| [LOCAL, &seed.provider].contains(&p.info().id));
            found.extend(ask(near, &request).await.into_iter().filter(|s| fits(&s.track, first, &known, excerpts)));
            if distinct(&found) < FEW && !request.wishes.is_empty() {
                // It is known what fits, but not here. Others may have it.
                let far = sources.iter().filter(|p| ![LOCAL, &seed.provider].contains(&p.info().id) && !p.knows_similar());
                found.extend(ask(far, &request).await.into_iter().filter(|s| fits(&s.track, first, &known, true)));
            }
            if distinct(&found) >= FEW {
                break;
            }
        }
        if distinct(&found) < FEW {
            if found.is_empty() {
                leader = 0;
            }
            let more = self.by_genre(&sources, first).await;
            found.extend(more.into_iter().filter(|s| fits(&s.track, first, &known, excerpts)));
        }
        Ok((leader, choose(found, first, limit)))
    }

    /// What to ask about a song, including what listeners play with it, if
    /// its own source cannot tell.
    async fn request(&self, sources: &[Arc<dyn Provider>], seed: &Track, known: &HashSet<String>) -> SimilarRequest {
        let own = sources.iter().find(|p| p.info().id == seed.provider);
        let mut wishes = Vec::new();
        if own.is_none_or(|p| !p.knows_similar()) && self.settings.get().privacy.ask_listeners {
            wishes = self.listeners.ask(seed).await;
            wishes.retain(|w| w.title.is_empty() || !known.contains(&title_key(&w.title)));
            loosen(&mut wishes);
        }
        SimilarRequest { seed: seed.clone(), wishes, limit: CANDIDATES }
    }

    /// Songs of the same genre from the other sources: a looser fit, for when
    /// the closer ones run out.
    async fn by_genre(&self, sources: &[Arc<dyn Provider>], seed: &Track) -> Vec<Suggestion> {
        let genres = genre_parts(&seed.genre);
        let asked = sources
            .iter()
            .filter(|p| p.info().id != LOCAL && p.info().capabilities.search.contains(&SearchKind::Genres))
            .map(|p| async {
                for genre in genres.iter().take(3) {
                    let request = SearchRequest { text: genre.clone(), kind: SearchKind::Genres, limit: CANDIDATES };
                    let tracks = match p.search(&request).await {
                        Ok(found) => found.tracks,
                        Err(e) => {
                            tracing::warn!("songs by genre at {}: {e}", p.info().id);
                            break;
                        }
                    };
                    if !tracks.is_empty() {
                        // The popular ones first, but not always the same.
                        let mut found = ranked(tracks, 0.3, 0.2);
                        found.iter_mut().for_each(|s| s.closeness += fastrand::f32() * 0.04);
                        return found;
                    }
                }
                Vec::new()
            });
        join_all(asked).await.concat()
    }
}

#[async_trait]
impl Suggester for Similar {
    async fn similar(&self, seeds: Vec<i64>, known: Vec<i64>, limit: usize) -> Result<(i64, Vec<i64>)> {
        let db = self.db.clone();
        let (seeds, known) =
            blocking(move || Ok((tracks::get_many(&db, &seeds)?, tracks::get_many(&db, &known)?))).await?;
        let (leader, mut found) = self.find(&seeds, &known, limit).await?;
        let leader = seeds.get(leader).and_then(|t| t.id).ok_or_else(|| Error::NotFound("That track".into()))?;
        let db = self.db.clone();
        blocking(move || {
            tracks::annotate(&db, &mut found)?;
            Ok((leader, tracks::ensure_ids(&db, &found)?))
        })
        .await
    }
}

/// Asks some sources at once. One that fails only leaves its songs out.
async fn ask(sources: impl Iterator<Item = &Arc<dyn Provider>>, request: &SimilarRequest) -> Vec<Suggestion> {
    let answers = sources.map(|p| async move {
        p.similar(request).await.unwrap_or_else(|e| {
            tracing::warn!("similar songs at {}: {e}", p.info().id);
            Vec::new()
        })
    });
    join_all(answers).await.concat()
}

/// Lets neighbours in the list swap places, so the same song does not lead to
/// exactly the same ones every time.
fn loosen(wishes: &mut Vec<Named>) {
    let mut placed: Vec<(f32, Named)> =
        wishes.drain(..).enumerate().map(|(i, w)| (i as f32 + fastrand::f32() * 8.0, w)).collect();
    placed.sort_by(|a, b| a.0.total_cmp(&b.0));
    wishes.extend(placed.into_iter().map(|(_, w)| w));
}

/// Videos are named after more than the song in them.
fn as_song(t: &Track) -> Track {
    if t.availability != Availability::Embedded {
        return t.clone();
    }
    let Named { title, artist } = names::in_video(&t.title, &t.artist);
    Track { title, artist, ..t.clone() }
}

fn fits(t: &Track, seed: &Track, known: &HashSet<String>, excerpts: bool) -> bool {
    let playable = match t.availability {
        Availability::Full => true,
        Availability::Preview => excerpts,
        // It has to be watched, so only for those who chose to.
        Availability::Embedded => seed.availability == Availability::Embedded,
        _ => false,
    };
    let t = &as_song(t);
    // An unusually long or short song may lead to others like it.
    let (length, own) = (t.duration_ms.unwrap_or(SHORT_MS), seed.duration_ms.unwrap_or(SHORT_MS));
    let usual_length = (SHORT_MS.min(own / 2)..=LONG_MS.max(own * 2)).contains(&length);
    // Uploads without a real name are rarely what anybody wants to hear.
    let named = t.title.chars().any(char::is_alphabetic) || seed.provider == LOCAL;
    let new = !known.contains(&title_key(&t.title)) && !is_same_piece(&seed.title, &t.title);
    playable && named && usual_length && new
}

fn distinct(found: &[Suggestion]) -> usize {
    found.iter().map(|s| title_key(&as_song(&s.track).title)).collect::<HashSet<_>>().len()
}

/// The closest songs, each once, with the artists mixed.
fn choose(mut found: Vec<Suggestion>, seed: &Track, limit: usize) -> Vec<Track> {
    found.sort_by(|a, b| b.closeness.total_cmp(&a.closeness));
    let mut titles = HashSet::new();
    found.retain(|s| titles.insert(title_key(&as_song(&s.track).title)));

    let mut by_artist: HashMap<String, usize> = HashMap::new();
    let (mut chosen, mut spare) = (Vec::new(), Vec::new());
    for s in found {
        let count = by_artist.entry(artist_key(&s.track.artist)).or_default();
        *count += 1;
        if *count <= PER_ARTIST { chosen.push(s.track) } else { spare.push(s.track) }
    }
    chosen.extend(spare);
    chosen.truncate(limit);

    // Closest first, but not one artist twice in a row while others remain.
    let mut order = Vec::with_capacity(chosen.len());
    let mut last = artist_key(&seed.artist);
    while !chosen.is_empty() {
        let next = chosen.iter().position(|t| artist_key(&t.artist) != last).unwrap_or(0);
        let track = chosen.remove(next);
        last = artist_key(&track.artist);
        order.push(track);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str) -> Track {
        Track { title: title.into(), artist: artist.into(), duration_ms: Some(200_000), ..Default::default() }
    }

    fn suggest(title: &str, artist: &str, closeness: f32) -> Suggestion {
        Suggestion { track: song(title, artist), closeness }
    }

    fn titles(tracks: &[Track]) -> Vec<&str> {
        tracks.iter().map(|t| t.title.as_str()).collect()
    }

    #[test]
    fn picks_the_closest_and_mixes_artists() {
        let found = vec![
            suggest("Far", "Z", 0.1),
            suggest("A1", "A", 0.9),
            suggest("A2", "A", 0.8),
            suggest("A3", "A", 0.7),
            suggest("B1", "B", 0.6),
            suggest("A1 (Live)", "B", 0.5),
        ];
        // A3 is a third song by A, so it waits; the live version is the same song.
        assert_eq!(titles(&choose(found.clone(), &song("Seed", "S"), 4)), ["A1", "B1", "A2", "Far"]);
        // With nothing else left, the limit per artist gives way.
        assert_eq!(choose(found, &song("Seed", "S"), 9).len(), 5);
    }

    #[test]
    fn does_not_start_with_the_same_artist() {
        let found = vec![suggest("One", "Seeds", 0.9), suggest("Two", "Other", 0.5)];
        assert_eq!(titles(&choose(found, &song("Seed", "The Seeds"), 5)), ["Two", "One"]);
    }

    #[test]
    fn versions_sets_and_excerpts_do_not_fit() {
        let seed = song("Hello", "Adele");
        let known: HashSet<String> = [title_key("Hello")].into();
        assert!(fits(&song("Skyfall", "Adele"), &seed, &known, false));
        assert!(!fits(&song("Hello (Remix)", "Someone"), &seed, &known, false));
        assert!(!fits(&Track { provider: "archive".into(), ..song("221099243", "X") }, &seed, &known, false));
        assert!(!fits(&Track { duration_ms: Some(3_600_000), ..song("Mix", "DJ") }, &seed, &known, false));
        let intro = Track { duration_ms: Some(20_000), ..song("Intro", "X") };
        assert!(!fits(&intro, &seed, &known, false));
        assert!(fits(&intro, &Track { duration_ms: Some(30_000), ..seed.clone() }, &known, false));
        let excerpt = Track { availability: Availability::Preview, ..song("Skyfall", "Adele") };
        assert!(!fits(&excerpt, &seed, &known, false));
        assert!(fits(&excerpt, &seed, &known, true));
        let elsewhere = Track { availability: Availability::External, ..song("Skyfall", "Adele") };
        assert!(!fits(&elsewhere, &seed, &known, true));
    }

    #[test]
    fn loosening_keeps_every_wish_near_its_place() {
        let wish = |i: usize| Named { title: i.to_string(), artist: String::new() };
        let mut wishes: Vec<Named> = (0..50).map(wish).collect();
        loosen(&mut wishes);
        assert_eq!(wishes.len(), 50);
        for (place, w) in wishes.iter().enumerate() {
            assert!(w.title.parse::<usize>().unwrap().abs_diff(place) <= 8);
        }
    }
}
