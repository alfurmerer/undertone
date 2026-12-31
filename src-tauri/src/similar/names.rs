//! Comparing names that different sources write differently.

/// A song known by name only. Without a title it stands for anything by the
/// artist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub title: String,
    pub artist: String,
}

/// Words after a dash that say which version of a song it is.
const VERSION: &[&str] = &[
    "remaster", "remastered", "remix", "mix", "live", "edit", "version", "mono", "stereo", "demo", "acoustic",
    "instrumental", "single", "session", "sped", "slowed",
];

/// Splits before another performer: "A feat. B", "A & B", "A, B".
const JOINERS: &[&str] = &[" feat. ", " feat ", " ft. ", " ft ", " featuring ", " with ", " vs. ", " vs ", " & ", " and ", " x ", ", ", " + "];

/// Lowercase letters and digits only, one space between words.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().filter(|c| !matches!(c, '\'' | '’' | '‘' | '.')) {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with(' ') && !out.is_empty() {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

fn without_brackets(s: &str) -> String {
    let mut depth = 0;
    s.chars()
        .filter(|c| {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => {
                    depth = (depth - 1).max(0);
                    return false;
                }
                _ => {}
            }
            depth == 0
        })
        .collect()
}

/// The song's name without the version: "Paranoid (2012 Remaster)" and
/// "Paranoid - Live" are both Paranoid.
pub fn title(title: &str) -> String {
    let mut name = without_brackets(title);
    if let Some((song, rest)) = name.rsplit_once(" - ") {
        let rest = plain(rest);
        if rest.split(' ').any(|word| VERSION.contains(&word)) {
            name = song.to_owned();
        }
    }
    let lower = name.to_lowercase();
    if let Some(at) = [" feat. ", " feat ", " ft. ", " ft "].iter().filter_map(|j| lower.find(j)).min()
        && let Some(song) = name.get(..at)
    {
        name = song.to_owned();
    }
    let name = name.trim();
    if name.is_empty() { title.trim().to_owned() } else { name.to_owned() }
}

/// The song in a video: channels write "Artist - Song (Official Video)".
pub fn in_video(name: &str, channel: &str) -> Named {
    let bare = title(name.split(" | ").next().unwrap_or(name));
    match bare.split_once(" - ") {
        Some((artist, song)) if !artist.trim().is_empty() && !song.trim().is_empty() => {
            Named { title: song.trim().trim_matches('"').into(), artist: artist.trim().into() }
        }
        _ => {
            let artist = channel.strip_suffix("VEVO").unwrap_or(channel).trim();
            Named { title: bare.clone(), artist: artist.into() }
        }
    }
}

/// Whether a title names the same piece in more words: "Sonata No. 14,
/// Moonlight" is the Moonlight Sonata. One word alone would match too much.
pub fn is_same_piece(short: &str, long: &str) -> bool {
    let (short, long) = (title_key(short), plain(long));
    short.contains(' ') && short.split(' ').all(|word| long.split(' ').any(|w| w == word))
}

/// Whether this is the song as it was released, not a concert, a sketch or
/// somebody's rework. A remaster still counts.
pub fn is_original(full: &str) -> bool {
    const OTHERS: &[&str] = &[
        "live", "demo", "remix", "mix", "edit", "instrumental", "acoustic", "karaoke", "session", "sped", "slowed",
        "cover", "tribute",
    ];
    let (all, name) = (plain(full), plain(&title(full)));
    // The name itself may contain such a word, as in "Live and Let Die".
    all.split(' ').skip(name.split(' ').count()).all(|word| !OTHERS.contains(&word))
}

/// The performer named first: "Gorillaz featuring Shaun Ryder" is Gorillaz.
pub fn main_artist(artist: &str) -> String {
    let lower = artist.to_lowercase();
    let end = JOINERS.iter().filter_map(|j| lower.find(j)).filter(|at| *at > 0).min();
    end.and_then(|at| artist.get(..at)).unwrap_or(artist).trim().to_owned()
}

/// Equal for every version of a song.
pub fn title_key(t: &str) -> String {
    let key = plain(&title(t));
    // A title made of signs only, such as "( )", still needs a key.
    if key.is_empty() { t.trim().to_lowercase() } else { key }
}

/// Equal for every way of writing an artist.
pub fn artist_key(artist: &str) -> String {
    let key = plain(&main_artist(artist));
    match key.strip_prefix("the ") {
        Some(rest) => rest.to_owned(),
        None => key,
    }
}

/// What to try for a genre, most exact first: "Indie Rock; Pop" is indie
/// rock, then pop, then rock.
pub fn genre_parts(genre: &str) -> Vec<String> {
    let parts: Vec<String> =
        genre.split([';', ',', '|', '/', '\\']).map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect();
    let mut out = parts.clone();
    out.extend(parts.iter().filter_map(|p| p.rsplit_once([' ', '-'])).map(|(_, last)| last.to_owned()));
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| p.len() > 1 && seen.insert(p.clone()));
    out
}

/// How alike two genres are, from 0 to 1.
pub fn genre_likeness(a: &str, b: &str) -> f32 {
    let (a, b) = (genre_parts(a), genre_parts(b));
    let (Some(first), Some(other)) = (a.first(), b.first()) else { return 0.0 };
    if plain(first) == plain(other) {
        return 1.0;
    }
    let shared = a.iter().filter(|p| b.iter().any(|q| plain(p) == plain(q))).count();
    if shared == 0 { 0.0 } else { (0.5 + 0.15 * (shared - 1) as f32).min(0.9) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn videos_are_named_after_the_song_in_them() {
        let named = |title: &str, artist: &str| Named { title: title.into(), artist: artist.into() };
        assert_eq!(in_video("Band - Song (Official Video) [4K]", "Label"), named("Song", "Band"));
        assert_eq!(in_video("Band - Song | Live at Home", "Label"), named("Song", "Band"));
        assert_eq!(in_video("Song", "BandVEVO"), named("Song", "Band"));
        assert_eq!(in_video("Song - 2011 Remaster", "Band"), named("Song", "Band"));
    }

    #[test]
    fn versions_share_a_key() {
        for name in ["Don't Stop", "Don’t Stop (2012 Remaster)", "Don't Stop - Live", "DON'T STOP [Radio Edit]", "Don't Stop feat. X"] {
            assert_eq!(title_key(name), "dont stop", "{name}");
        }
        // A dash without a version word belongs to the name.
        assert_eq!(title_key("Yasper - Tunnels"), "yasper tunnels");
        assert_eq!(title_key("(Intro)"), "intro");
        assert_eq!(title_key("( )"), "( )");
        assert_eq!(title("D.A.N.C.E. (Demo)"), "D.A.N.C.E.");
        assert_eq!(title_key("D.A.N.C.E"), title_key("D.A.N.C.E."));
    }

    #[test]
    fn longer_names_of_one_piece_are_recognised() {
        assert!(is_same_piece("Moonlight Sonata (Beethoven)", "Sonata No. 14, Op. 27: \"Moonlight\""));
        assert!(!is_same_piece("Moonlight Sonata", "Moonlight Serenade"));
        assert!(!is_same_piece("Walk", "Walk This Way"));
    }

    #[test]
    fn originals_are_told_from_other_versions() {
        for name in ["Live and Let Die", "Walk (2015 Remaster)", "Mix", "Paranoid"] {
            assert!(is_original(name), "{name}");
        }
        for name in ["Walk (Live '82)", "Walk - Radio Edit", "Walk [Demo]"] {
            assert!(!is_original(name), "{name}");
        }
    }

    #[test]
    fn artists_match_across_spellings() {
        assert_eq!(artist_key("The Prodigy"), artist_key("Prodigy"));
        assert_eq!(artist_key("Gorillaz featuring Shaun Ryder"), "gorillaz");
        assert_eq!(artist_key("Miles Davis, John Coltrane"), "miles davis");
        assert_eq!(artist_key("The The"), "the");
        assert_eq!(main_artist("Måneskin & X"), "Måneskin");
    }

    #[test]
    fn genres_are_taken_apart() {
        assert_eq!(genre_parts("Indie Rock; Pop"), ["indie rock", "pop", "rock"]);
        assert_eq!(genre_parts("Hip-Hop/Rap"), ["hip-hop", "rap", "hop"]);
        assert!(genre_parts(" ").is_empty());
        assert_eq!(genre_likeness("Hip Hop", "hip-hop"), 1.0);
        assert!(genre_likeness("Hard Rock", "Rock") >= 0.5);
        assert_eq!(genre_likeness("Jazz", "Rock"), 0.0);
        assert_eq!(genre_likeness("", "Rock"), 0.0);
    }
}
