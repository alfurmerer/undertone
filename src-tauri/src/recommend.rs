//! The Recommended page: rows of albums, one per genre, that stay the same
//! for a day or a week and then change.
//!
//! Sources offer a pool of albums for a genre. A row is drawn from that pool
//! with the date as the seed and saved, so it survives restarts, costs one
//! request per source and period, and is still there when a source is down.

use crate::error::{Error, Result, blocking};
use crate::library::database::name_key;
use crate::library::{Database, state, tracks};
use crate::model::Collection;
use crate::providers::Registry;
use crate::providers::traits::Provider;
use crate::similar::names::{artist_key, genre_likeness};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

/// A genre as the page shows it. Sources translate `id` to their own names.
#[derive(Debug)]
pub struct Genre {
    pub id: &'static str,
    pub title: &'static str,
    /// Changes every day rather than every Monday.
    pub daily: bool,
    /// Words people file this music under.
    pub tags: &'static [&'static str],
}

/// The row of what is popular whatever the genre.
const POPULAR: Genre = Genre { id: "popular", title: "Popular right now", daily: true, tags: &[] };

macro_rules! genres {
    ($($id:literal $refresh:ident title: $title:literal, $tags:expr;)*) => {
        &[$(Genre { id: $id, title: $title, daily: genres!($refresh), tags: &$tags }),*]
    };
    (daily) => { true };
    (weekly) => { false };
}

/// Fast-moving genres change daily, the others weekly.
pub const GENRES: &[Genre] = genres! {
    "pop" daily title: "Pop", ["pop"];
    "hiphop" daily title: "Hip-hop and rap", ["hip hop", "hip-hop", "rap"];
    "electronic" daily title: "Electronic", ["electronic", "electronica", "techno"];
    "rock" weekly title: "Rock", ["rock"];
    "alternative" weekly title: "Alternative and indie", ["indie", "alternative"];
    "rnb" weekly title: "R&B and soul", ["soul", "funk", "rnb"];
    "dance" weekly title: "Dance and house", ["house", "dance"];
    "jazz" weekly title: "Jazz", ["jazz"];
    "classical" weekly title: "Classical", ["classical", "piano"];
    "metal" weekly title: "Metal", ["metal"];
    "ambient" weekly title: "Ambient", ["ambient", "drone"];
    "folk" weekly title: "Folk and singer-songwriters", ["folk", "acoustic"];
    "country" weekly title: "Country", ["country"];
    "blues" weekly title: "Blues", ["blues"];
    "latin" weekly title: "Latin", ["latin"];
    "reggae" weekly title: "Reggae and dub", ["reggae", "dub"];
    "soundtrack" weekly title: "Soundtracks", ["soundtrack"];
    "world" weekly title: "World", ["world"];
    "kpop" weekly title: "K-pop", ["k-pop"];
};

const PER_ROW: usize = 24;
/// Rows being filled at the same time, to go easy on the sources.
const AT_ONCE: usize = 4;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Row {
    pub id: &'static str,
    pub title: &'static str,
    pub daily: bool,
    /// Where the row belongs; they arrive in any order.
    pub place: usize,
    pub collections: Vec<Collection>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    period: i64,
    /// The sources that were on. Turning one on or off asks again.
    sources: String,
    /// Raised to get another selection before the period is over.
    round: u32,
    collections: Vec<Collection>,
}

/// Weeks start on Monday. Day 0, the first of January 1970, was a Thursday.
fn period(daily: bool, day: i64) -> i64 {
    if daily { day } else { (day + 3).div_euclid(7) }
}

/// Mixes bits well enough to shuffle with (splitmix64).
fn scramble(mut n: u64) -> u64 {
    n = n.wrapping_add(0x9e37_79b9_7f4a_7c15);
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    n ^ (n >> 31)
}

fn seed(genre: &str, period: i64, round: u32) -> u64 {
    genre.bytes().fold(scramble(period as u64 ^ ((round as u64) << 40)), |h, b| scramble(h ^ b as u64))
}

/// Words that keep an album out of the recommendations. Open archives take
/// uploads from anyone, and nobody asked to see these on their first page.
/// Searching still finds everything.
const UNWELCOME: &[&str] = &[
    "anal", "bukkake", "coon", "cunt", "cunts", "dyke", "fag", "faggot", "faggots", "fags", "gangbang", "gook",
    "hentai", "hitler", "incest", "jizz", "kike", "kkk", "milf", "nazi", "nazis", "nigga", "niggas", "nigger", "niggers",
    "paki", "pedo", "porn", "porno", "pornstar", "pornstars", "pussy", "rape", "raped", "rapist", "retard",
    "shemale", "slut", "sluts", "spic", "tranny", "wetback", "whore", "whores", "xxx",
];

fn welcome(c: &Collection) -> bool {
    let text = format!("{} {}", c.title, c.subtitle).to_lowercase();
    !text.split(|ch: char| !ch.is_alphanumeric()).any(|word| UNWELCOME.contains(&word))
}

/// Draws a row from what the sources offer: every source gets its turn,
/// nothing appears twice, and what was shown last time goes to the back.
fn choose(pools: Vec<Vec<Collection>>, last: &[Collection], seed: u64) -> Vec<Collection> {
    let shown: HashSet<&str> = last.iter().map(|c| c.provider_ref.as_str()).collect();
    let mut rng = fastrand::Rng::with_seed(seed);
    let mut pools: Vec<_> = pools
        .into_iter()
        .map(|mut pool| {
            pool.retain(welcome);
            rng.shuffle(&mut pool);
            pool.sort_by_key(|c| shown.contains(c.provider_ref.as_str()));
            pool.into_iter()
        })
        .collect();
    let (mut seen, mut artists) = (HashSet::new(), HashSet::new());
    let mut row = Vec::new();
    let mut spare = Vec::new();
    while row.len() < PER_ROW {
        let mut any = false;
        for pool in &mut pools {
            // One album per artist while there are others to show.
            for c in pool.by_ref() {
                any = true;
                if !seen.insert((name_key(&c.title), artist_key(&c.subtitle))) {
                    continue;
                }
                if artists.insert(artist_key(&c.subtitle)) {
                    row.push(c);
                    break;
                }
                spare.push(c);
            }
        }
        if !any {
            break;
        }
    }
    row.extend(spare);
    row.truncate(PER_ROW);
    row
}

pub struct Recommender {
    registry: Arc<Registry>,
    db: Arc<Database>,
}

impl Recommender {
    pub fn new(registry: Arc<Registry>, db: Arc<Database>) -> Self {
        Self { registry, db }
    }

    /// Hands over each row as it is ready. `day` counts days since 1970 on
    /// the listener's own calendar. `count` stops after so many rows, and
    /// `again` draws a new selection of one row instead.
    pub async fn rows(&self, day: i64, count: usize, again: Option<&str>, mut on_row: impl FnMut(Row) + Send) -> Result<()> {
        let sources: Vec<Arc<dyn Provider>> =
            self.registry.active().into_iter().filter(|p| p.info().capabilities.albums).collect();
        if sources.is_empty() {
            return Ok(());
        }
        let genres = match again {
            Some(id) => vec![self.order().await?.into_iter().find(|(_, g)| g.id == id).ok_or_else(|| Error::NotFound("That row".into()))?],
            None => self.order().await?.into_iter().take(count).collect(),
        };
        // Collected first: a stream that borrows inside `map` is not `Send`.
        let mut waiting = Vec::new();
        for (place, genre) in genres {
            let row = self.row(genre, day, &sources, again.is_some());
            waiting.push(async move { (place, genre, row.await) });
        }
        let mut pending = stream::iter(waiting).buffer_unordered(AT_ONCE);
        let (mut answered, mut last_error) = (false, None);
        while let Some((place, genre, found)) = pending.next().await {
            match found {
                Ok(collections) => {
                    answered = true;
                    if !collections.is_empty() {
                        on_row(Row { id: genre.id, title: genre.title, daily: genre.daily, place, collections });
                    }
                }
                Err(e) => {
                    tracing::warn!("recommended {}: {e}", genre.id);
                    last_error = Some(e);
                }
            }
        }
        match last_error {
            Some(e) if !answered => Err(e),
            _ => Ok(()),
        }
    }

    /// What is popular first, then the genres the listener has most of.
    async fn order(&self) -> Result<Vec<(usize, &'static Genre)>> {
        let db = self.db.clone();
        let own = blocking(move || tracks::genres(&db)).await?;
        let weight = |g: &Genre| -> i64 {
            let likeness = |name: &str| g.tags.iter().map(|t| genre_likeness(t, name)).fold(0.0, f32::max);
            own.iter().filter(|(name, _)| likeness(name) >= 0.5).map(|(_, songs)| songs).sum()
        };
        let mut genres: Vec<&'static Genre> = GENRES.iter().collect();
        genres.sort_by_key(|g| std::cmp::Reverse(weight(g)));
        Ok(std::iter::once(&POPULAR).chain(genres).enumerate().collect())
    }

    async fn row(&self, genre: &'static Genre, day: i64, sources: &[Arc<dyn Provider>], again: bool) -> Result<Vec<Collection>> {
        let key = format!("recommended.{}", genre.id);
        let names: Vec<&str> = sources.iter().map(|p| p.info().id).collect();
        let names = names.join(",");
        let period = period(genre.daily, day);
        let (db, wanted) = (self.db.clone(), key.clone());
        let saved: Option<Saved> = blocking(move || Ok(state::get(&db, &wanted))).await?;
        if let Some(saved) = &saved
            && saved.period == period
            && saved.sources == names
            && !again
        {
            // Rows kept by an older version were not looked through.
            return Ok(saved.collections.iter().filter(|c| welcome(c)).cloned().collect());
        }

        let named = (genre.id != POPULAR.id).then_some(genre);
        let answers = futures_util::future::join_all(sources.iter().map(|p| p.albums(named))).await;
        let (mut pools, mut last_error) = (Vec::new(), None);
        for (source, answer) in sources.iter().zip(answers) {
            match answer {
                Ok(pool) => pools.push(pool),
                Err(e) => {
                    tracing::warn!("albums at {}: {e}", source.info().id);
                    last_error = Some(e);
                }
            }
        }
        let round = saved.as_ref().filter(|s| s.period == period).map_or(0, |s| s.round + again as u32);
        let last = saved.as_ref().map_or(&[][..], |s| &s.collections);
        let collections = choose(pools, last, seed(genre.id, period, round));
        if collections.is_empty() {
            // Last time's albums are better than none.
            return match (saved.filter(|s| !s.collections.is_empty() && s.sources == names), last_error) {
                (Some(saved), _) => Ok(saved.collections),
                (None, Some(e)) => Err(e),
                (None, None) => Ok(Vec::new()),
            };
        }
        // With a source missing the row is shown but not kept, so that the
        // next visit asks again.
        if last_error.is_none() {
            let (db, row) = (self.db.clone(), Saved { period, sources: names, round, collections: collections.clone() });
            blocking(move || state::set(&db, &key, &row)).await?;
        }
        Ok(collections)
    }

    pub fn clear(&self) -> Result<()> {
        state::remove_all(&self.db, "recommended.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;
    use crate::model::CollectionKind;
    use crate::net::Net;
    use crate::providers::traits::*;
    use crate::audio::source::Locator;
    use crate::model::Track;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn album(provider: &str, n: usize) -> Collection {
        Collection {
            provider: provider.into(),
            provider_ref: format!("{provider}{n}"),
            kind: CollectionKind::Album,
            title: format!("Album {n}"),
            subtitle: format!("{provider} artist {n}"),
            art: None,
            page_url: None,
            year: None,
            track_count: None,
            genre: String::new(),
        }
    }

    static SHOP: ProviderInfo = ProviderInfo {
        id: "shop",
        name: "Shop",
        description: "",
        homepage: "",
        capabilities: Capabilities { search: &[], playback: "full", downloads: false, discover: false, albums: true },
        credentials: &[],
        setup_url: None,
        enabled_by_default: true,
        terms: &[],
        offline: false,
    };

    #[derive(Default)]
    struct Shop {
        asked: AtomicUsize,
        broken: std::sync::atomic::AtomicBool,
    }

    #[async_trait]
    impl Provider for Shop {
        fn info(&self) -> &'static ProviderInfo {
            &SHOP
        }
        async fn search(&self, _: &SearchRequest) -> Result<SearchResults> {
            Ok(SearchResults::default())
        }
        async fn resolve(&self, _: &Track) -> Result<Locator> {
            Err(Error::NotFound("It".into()))
        }
        async fn albums(&self, _: Option<&Genre>) -> Result<Vec<Collection>> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            if self.broken.load(Ordering::SeqCst) {
                return Err(Error::Network("down".into()));
            }
            Ok((0..100).map(|n| album("shop", n)).collect())
        }
    }

    async fn all(r: &Recommender, day: i64) -> Result<Vec<Row>> {
        let mut rows = Vec::new();
        r.rows(day, 99, None, |row| rows.push(row)).await?;
        rows.sort_by_key(|r| r.place);
        Ok(rows)
    }

    #[test]
    fn weeks_begin_on_monday() {
        // Day 4 was Monday the fifth of January 1970.
        assert_eq!((period(false, 3), period(false, 4), period(false, 10), period(false, 11)), (0, 1, 1, 2));
        assert_eq!(period(true, 9), 9);
    }

    #[test]
    fn a_row_mixes_sources_without_repeats() {
        let pools = || vec![(0..40).map(|n| album("a", n)).collect(), (0..40).map(|n| album("b", n)).collect::<Vec<_>>()];
        let row = choose(pools(), &[], 7);
        assert_eq!(row.len(), PER_ROW);
        assert_eq!(row.iter().filter(|c| c.provider == "a").count(), PER_ROW / 2);
        assert_eq!(row, choose(pools(), &[], 7));
        let next = choose(pools(), &row, 8);
        assert!(next.iter().all(|c| !row.contains(c)), "albums from last time came back");
    }

    #[test]
    fn offensive_titles_stay_out() {
        let named = |title: &str| Collection { title: title.into(), ..album("a", 1) };
        assert!(!welcome(&named("21 Creamy PORN Stars")));
        assert!(!welcome(&named("untitled (fag)")));
        // Only whole words count.
        assert!(welcome(&named("Scunthorpe Analogue Cumulus")));
        let row = choose(vec![vec![named("Porno"), album("a", 2)]], &[], 1);
        assert_eq!(row.len(), 1);
    }

    #[test]
    fn one_prolific_artist_does_not_fill_a_row() {
        let mut pool: Vec<Collection> = (0..60).map(|n| album("a", n)).collect();
        for c in &mut pool[..40] {
            c.subtitle = "Same".into();
        }
        let row = choose(vec![pool], &[], 1);
        assert_eq!(row.iter().filter(|c| c.subtitle == "Same").count(), PER_ROW - 20);
        assert!(row[..21].iter().filter(|c| c.subtitle == "Same").count() == 1);
    }

    #[tokio::test]
    async fn rows_stay_for_their_period_and_then_change() {
        let (_dir, db) = database();
        let db = Arc::new(db);
        let shop = Arc::new(Shop::default());
        let registry = Arc::new(Registry::with_providers(vec![shop.clone()], db.clone(), Arc::new(Net::default())));
        let r = Recommender::new(registry, db);
        let monday = 4;
        let first = all(&r, monday).await.unwrap();
        assert_eq!(first.len(), GENRES.len() + 1);
        let asked = shop.asked.load(Ordering::SeqCst);
        assert_eq!(all(&r, monday).await.unwrap(), first);
        assert_eq!(shop.asked.load(Ordering::SeqCst), asked, "a saved row was fetched again");

        let tuesday = all(&r, monday + 1).await.unwrap();
        for (old, new) in first.iter().zip(&tuesday) {
            assert_eq!(old.collections != new.collections, old.daily, "{}", old.id);
        }
        let next_week = all(&r, monday + 7).await.unwrap();
        assert!(first.iter().zip(&next_week).all(|(old, new)| old.collections != new.collections));

        // A source that is down leaves the last rows standing.
        shop.broken.store(true, Ordering::SeqCst);
        assert_eq!(all(&r, monday + 14).await.unwrap(), next_week);
        r.clear().unwrap();
        assert!(all(&r, monday + 14).await.is_err());
    }

    #[tokio::test]
    async fn one_row_can_be_drawn_again() {
        let (_dir, db) = database();
        let db = Arc::new(db);
        let registry = Arc::new(Registry::with_providers(vec![Arc::new(Shop::default())], db.clone(), Arc::new(Net::default())));
        let r = Recommender::new(registry, db);
        let before = all(&r, 4).await.unwrap();
        let mut again = Vec::new();
        r.rows(4, 99, Some("jazz"), |row| again.push(row)).await.unwrap();
        assert_eq!(again.len(), 1);
        let jazz = |rows: &[Row]| rows.iter().find(|r| r.id == "jazz").unwrap().collections.clone();
        assert_ne!(jazz(&before), jazz(&again));
        assert_eq!(jazz(&all(&r, 4).await.unwrap()), jazz(&again));
        assert!(r.rows(4, 99, Some("polka"), |_| {}).await.is_err());
    }
}
