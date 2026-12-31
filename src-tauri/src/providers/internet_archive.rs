//! Internet Archive audio: netlabels, live concerts, radio and more.
//! <https://archive.org/developers/>
//!
//! The archive has items (usually albums) that contain files, so tracks are
//! found by searching items and then reading their file lists.

use super::http::{Api, part, some, text, year};
use super::traits::*;
use crate::audio::source::Locator;
use crate::error::{Error, Result};
use crate::model::{Availability, Collection, CollectionKind, Track};
use async_trait::async_trait;
use futures_util::future::join_all;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use url::Url;

pub static INFO: ProviderInfo = ProviderInfo {
    id: "archive",
    name: "Internet Archive",
    description: "Netlabels, live concerts and historic recordings, often in FLAC. Free to download when openly licensed.",
    homepage: "https://archive.org/details/audio",
    capabilities: Capabilities {
        search: &[SearchKind::Tracks, SearchKind::Albums, SearchKind::Artists, SearchKind::Genres],
        playback: "full",
        downloads: true,
        discover: true,
        albums: true,
    },
    credentials: &[],
    setup_url: None,
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

/// Collections whose rights holders allow downloading.
const OPEN_COLLECTIONS: &[&str] = &["netlabels", "etree", "librivoxaudio"];

pub struct InternetArchive {
    pub api: Api,
}

/// Keeps what the user typed from being read as search syntax.
fn quote(s: &str) -> String {
    let words: Vec<String> = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\""))
        .collect();
    format!("({})", words.join(" AND "))
}

/// The album's name without what labels put around it: "[LBN003] Elisa Luu -
/// The Time of Waiting" by Elisa Luu is The Time of Waiting.
fn album_name(title: &str, creator: &str) -> String {
    let mut name = title.trim();
    for (open, close) in [('[', ']'), ('(', ')')] {
        if let Some((code, rest)) = name.strip_prefix(open).and_then(|n| n.split_once(close))
            && code.chars().any(|c| c.is_ascii_digit())
        {
            name = rest.trim_start_matches([' ', '-', ':']);
        }
        if let Some((rest, code)) = name.strip_suffix(close).and_then(|n| n.rsplit_once(open))
            && code.chars().any(|c| c.is_ascii_digit())
            && !code.contains(' ')
        {
            name = rest.trim_end_matches([' ', '-', ':']);
        }
    }
    if !creator.is_empty()
        && name.get(..creator.len()).is_some_and(|start| start.eq_ignore_ascii_case(creator))
        && let Some(rest) = name[creator.len()..].trim_start().strip_prefix(['-', ':', '\u{2013}', '\u{2014}'])
    {
        name = rest.trim_start();
    }
    if name.is_empty() { title.trim() } else { name.trim_matches('"') }.to_owned()
}

fn item(d: &Value) -> Option<Collection> {
    let id = d["identifier"].as_str()?;
    let creator = text(&d["creator"]);
    Some(Collection {
        provider: INFO.id.into(),
        provider_ref: id.into(),
        kind: CollectionKind::Album,
        title: album_name(&text(&d["title"]), &creator),
        subtitle: creator,
        art: Some(format!("https://archive.org/services/img/{id}")),
        page_url: Some(format!("https://archive.org/details/{id}")),
        year: text(&d["year"]).parse().ok(),
        track_count: None,
        genre: text(&d["subject"]),
    })
}

/// Whether an item is somebody's album, filed with care. Label catalogues
/// and thousand-song dumps carry every genre there is.
fn is_album(d: &Value) -> bool {
    let creator = text(&d["creator"]).to_lowercase();
    let filed = d["subject"].as_array().map_or(1, Vec::len);
    let title = text(&d["title"]).to_lowercase();
    !creator.is_empty()
        && !creator.starts_with("various")
        && !["va", "v.a.", "v.a", "v/a", "vv.aa."].contains(&creator.as_str())
        && filed <= 9
        && !["discography", " songs", "podcast", "mixtape", "complete"].iter().any(|w| title.contains(w))
}

impl InternetArchive {
    /// Descriptions of recordings that meet a condition.
    async fn found(&self, condition: &str, sort: &str, limit: usize) -> Result<Vec<Value>> {
        let query = format!("mediatype:audio AND NOT access-restricted-item:true AND {condition}");
        let rows = limit.to_string();
        let fields = ["identifier", "title", "creator", "year", "subject"];
        let mut params: Vec<(&str, &str)> =
            vec![("q", &query), ("rows", &rows), ("output", "json"), ("sort[]", sort)];
        params.extend(fields.iter().map(|f| ("fl[]", *f)));
        let answer: Value = self.api.json("https://archive.org/advancedsearch.php", &params).await?;
        Ok(answer["response"]["docs"].as_array().cloned().unwrap_or_default())
    }

    async fn items(&self, condition: &str, sort: &str, limit: usize) -> Result<Vec<Collection>> {
        Ok(self.found(condition, sort, limit).await?.iter().filter_map(item).collect())
    }

    async fn metadata(&self, id: &str) -> Result<Value> {
        let answer: Value = self.api.json(&format!("https://archive.org/metadata/{}", part(id)), &[]).await?;
        if answer["metadata"].is_null() {
            return Err(Error::NotFound("That recording".into()));
        }
        Ok(answer)
    }
}

fn in_collection(meta: &Value, name: &str) -> bool {
    match &meta["collection"] {
        Value::Array(list) => list.iter().any(|c| c.as_str() == Some(name)),
        one => one.as_str() == Some(name),
    }
}

/// What a recording is about, without the words nearly all of them carry.
fn subjects(meta: &Value) -> Vec<String> {
    const EMPTY_WORDS: &[&str] = &["netlabel", "netlabels", "live concert", "music", "audio", "mp3", "album", "live", "soundcloud", "video", "podcast"];
    let all: Vec<&str> = match &meta["subject"] {
        Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
        one => one.as_str().into_iter().flat_map(|s| s.split([';', ','])).collect(),
    };
    let named = all.iter().map(|s| s.trim().to_lowercase());
    named.filter(|s| !s.is_empty() && !EMPTY_WORDS.contains(&s.as_str())).collect()
}

/// Whether the item's own terms allow keeping a copy.
fn may_download(meta: &Value) -> bool {
    let in_collection = |name: &str| in_collection(meta, name);
    if in_collection("stream_only") || text(&meta["access-restricted-item"]) == "true" {
        return false;
    }
    !text(&meta["licenseurl"]).is_empty() || OPEN_COLLECTIONS.iter().any(|c| in_collection(c))
}

fn license(meta: &Value) -> Option<String> {
    let url = some(text(&meta["licenseurl"]))?;
    let path = url.split("creativecommons.org/").nth(1)?;
    let mut parts = path.trim_matches('/').split('/');
    match (parts.next()?, parts.next()?) {
        ("licenses", kind) => Some(format!("CC {}", kind.to_uppercase())),
        ("publicdomain", "zero") => Some("CC0".into()),
        ("publicdomain", _) => Some("Public domain".into()),
        _ => None,
    }
}

struct AudioFile {
    name: String,
    format: &'static str,
    extension: String,
    lossless: bool,
    kbps: Option<u32>,
    size: Option<u64>,
}

fn audio_file(f: &Value) -> Option<AudioFile> {
    let name = f["name"].as_str()?.to_owned();
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    let (format, lossless) = match extension.as_str() {
        "flac" => ("FLAC", true),
        "wav" => ("WAV", true),
        "mp3" => ("MP3", false),
        "ogg" => ("Vorbis", false),
        "m4a" => ("AAC", false),
        "opus" => ("Opus", false),
        _ => return None,
    };
    let size: Option<u64> = text(&f["size"]).parse().ok();
    let kbps = size
        .zip(seconds(&text(&f["length"])))
        .map(|(b, s)| (b as f64 * 8.0 / s / 1000.0) as u32);
    Some(AudioFile { name, format, extension, lossless, kbps, size })
}

/// Lengths come as `240.9` or `4:01`.
fn seconds(s: &str) -> Option<f64> {
    s.split(':').try_fold(0.0, |total, part| Some(total * 60.0 + part.trim().parse::<f64>().ok()?)).filter(|s| *s > 0.0)
}

/// Orders files from best to most convenient. FLAC beats WAV because it is
/// the same audio at half the size.
fn preference(f: &AudioFile) -> u32 {
    let base = match f.format {
        "FLAC" => 0,
        "WAV" => 1,
        "MP3" => 2,
        "AAC" => 3,
        "Opus" => 4,
        _ => 5,
    };
    // Low bitrate copies such as "64Kbps MP3" come last.
    if f.kbps.is_some_and(|k| k < 100) && !f.lossless { base + 10 } else { base }
}

/// All versions of each track, keyed by the original recording's file name.
fn group_files(files: &[Value]) -> BTreeMap<String, Vec<(&Value, AudioFile)>> {
    let mut groups: BTreeMap<String, Vec<(&Value, AudioFile)>> = BTreeMap::new();
    for f in files {
        let Some(audio) = audio_file(f) else { continue };
        let original = some(text(&f["original"])).unwrap_or_else(|| audio.name.clone());
        let stem = original.rsplit_once('.').map_or(original.as_str(), |(s, _)| s);
        let stem = stem.trim_end_matches("_64kb").trim_end_matches("_vbr").to_owned();
        groups.entry(stem).or_default().push((f, audio));
    }
    for versions in groups.values_mut() {
        versions.sort_by_key(|(_, a)| preference(a));
    }
    groups
}

fn tracks(id: &str, answer: &Value) -> Vec<Track> {
    let meta = &answer["metadata"];
    let downloadable = may_download(meta);
    let files = answer["files"].as_array().map(Vec::as_slice).unwrap_or_default();
    group_files(files)
        .iter()
        .enumerate()
        .map(|(index, (stem, versions))| {
            let (_, best) = &versions[0];
            // Tags are usually only on the original, so look at every version.
            let field = |key: &str| versions.iter().map(|(f, _)| text(&f[key])).find(|s| !s.is_empty());
            let title = field("title").unwrap_or_else(|| {
                stem.rsplit('/').next().unwrap_or(stem).replace('_', " ")
            });
            Track {
                provider: INFO.id.into(),
                provider_ref: format!("{id}/{}", best.name),
                title,
                artist: field("artist").or_else(|| field("creator")).unwrap_or_else(|| text(&meta["creator"])),
                album: field("album").unwrap_or_else(|| text(&meta["title"])),
                genre: field("genre").unwrap_or_default(),
                year: year(&text(&meta["date"])).or_else(|| text(&meta["year"]).parse().ok()),
                track_no: field("track")
                    .and_then(|t| t.split('/').next()?.trim().parse().ok())
                    .or(Some(index as u32 + 1)),
                duration_ms: field("length").and_then(|l| seconds(&l)).map(|s| (s * 1000.0) as i64),
                codec: best.format.into(),
                bitrate_kbps: best.kbps,
                art: Some(format!("https://archive.org/services/img/{id}")),
                page_url: Some(format!("https://archive.org/details/{id}")),
                availability: Availability::Full,
                downloadable,
                license: license(meta),
                ..Default::default()
            }
        })
        .collect()
}

fn file_url(id: &str, name: &str) -> Result<String> {
    let mut url = Url::parse("https://archive.org/download/").expect("a valid constant");
    url.path_segments_mut().expect("https has a path").pop_if_empty().push(id).extend(name.split('/'));
    Ok(url.into())
}

fn split_ref(t: &Track) -> Result<(&str, &str)> {
    t.provider_ref.split_once('/').ok_or_else(|| Error::NotFound("That recording".into()))
}

#[async_trait]
impl Provider for InternetArchive {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }

    async fn search(&self, r: &SearchRequest) -> Result<SearchResults> {
        let words = quote(&r.text);
        if words == "()" {
            return Ok(SearchResults::default());
        }
        let popular = "downloads desc";
        match r.kind {
            SearchKind::Albums => {
                let q = format!("(title:{words} OR creator:{words})");
                Ok(self.items(&q, popular, r.limit).await?.into())
            }
            SearchKind::Artists => Ok(self.items(&format!("creator:{words}"), popular, r.limit).await?.into()),
            SearchKind::Genres => Ok(self
                .items(&format!("subject:{words} AND collection:(netlabels OR etree)"), popular, r.limit)
                .await?
                .into()),
            SearchKind::Tracks => {
                let q = format!("(title:{words} OR creator:{words})");
                let items = self.items(&q, popular, 6).await?;
                let details = join_all(items.iter().map(|i| self.metadata(&i.provider_ref))).await;
                let mut found = Vec::new();
                for (item, detail) in items.iter().zip(details) {
                    // One unreadable item should not spoil the others.
                    if let Ok(detail) = detail {
                        found.extend(tracks(&item.provider_ref, &detail).into_iter().take(12));
                    }
                }
                // Tracks that match by themselves go first.
                let wanted: Vec<String> = r.text.to_lowercase().split_whitespace().map(str::to_owned).collect();
                found.sort_by_key(|t| {
                    let title = t.title.to_lowercase();
                    !wanted.iter().all(|w| title.contains(w.as_str()))
                });
                found.truncate(r.limit);
                Ok(found.into())
            }
            _ => Ok(SearchResults::default()),
        }
    }

    async fn resolve(&self, track: &Track) -> Result<Locator> {
        let (id, name) = split_ref(track)?;
        Ok(Locator::Http { url: file_url(id, name)?, headers: Vec::new() })
    }

    async fn collection(&self, c: &Collection) -> Result<CollectionDetail> {
        let detail = self.metadata(&c.provider_ref).await?;
        let description = text(&detail["metadata"]["description"]);
        let mut collection = c.clone();
        let tracks = tracks(&c.provider_ref, &detail);
        collection.track_count = Some(tracks.len() as u32);
        Ok(CollectionDetail { collection, description: strip_html(&description), tracks, related: Vec::new() })
    }

    async fn albums(&self, genre: Option<&Genre>) -> Result<Vec<Collection>> {
        let (condition, sort) = match genre {
            None => ("collection:netlabels".to_owned(), "week desc"),
            Some(genre) => {
                let any: Vec<String> = genre.tags.iter().map(|t| format!("subject:\"{t}\"")).collect();
                (format!("collection:netlabels AND ({})", any.join(" OR ")), "downloads desc")
            }
        };
        Ok(self.found(&condition, sort, 250).await?.iter().filter(|d| is_album(d)).filter_map(item).collect())
    }

    fn knows_similar(&self) -> bool {
        true
    }

    /// The archive describes recordings by performer and subject, so songs
    /// from recordings that share those are the closest it can say.
    async fn similar(&self, r: &SimilarRequest) -> Result<Vec<Suggestion>> {
        let (id, _) = split_ref(&r.seed)?;
        let detail = self.metadata(id).await?;
        let meta = &detail["metadata"];
        // Outside these collections anybody files anything under a subject.
        let shelf = ["netlabels", "etree"].into_iter().find(|c| in_collection(meta, c));
        let shelf = shelf.map_or("(netlabels OR etree)".to_owned(), str::to_owned);
        let topics: HashSet<String> = subjects(meta).into_iter().take(8).collect();
        let creator = quote(&text(&meta["creator"]));
        let by_creator = async {
            if creator == "()" { Ok(Vec::new()) } else { self.found(&format!("creator:{creator}"), "downloads desc", 12).await }
        };
        let by_topic = async {
            if topics.is_empty() {
                return Ok(Vec::new());
            }
            let any: Vec<String> = topics.iter().map(|t| format!("subject:{}", quote(t))).collect();
            self.found(&format!("collection:{shelf} AND ({})", any.join(" OR ")), "downloads desc", 150).await
        };
        let (mut same, alike) = tokio::try_join!(by_creator, by_topic)?;
        fastrand::shuffle(&mut same);
        let shared = |d: &Value| subjects(d).iter().filter(|s| topics.contains(*s)).count() as f32 / topics.len() as f32;
        let mut near: Vec<(f32, Value)> = alike.into_iter().map(|d| (shared(&d) + fastrand::f32() * 0.1, d)).collect();
        near.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Mostly others, with a little more from the same performer.
        near.truncate(8);
        let (few, rest) = if near.is_empty() { (same.len(), 0.8) } else { (3, 0.5) };
        near.extend(same.into_iter().take(few).map(|d| (rest, d)));

        let mut seen = HashSet::from([id.to_owned()]);
        let near: Vec<(f32, String)> = near.into_iter().map(|(n, d)| (n, text(&d["identifier"]))).filter(|(_, id)| seen.insert(id.clone())).collect();
        let details = join_all(near.iter().map(|(_, id)| self.metadata(id))).await;
        let mut found = Vec::new();
        for ((nearness, id), detail) in near.iter().zip(details) {
            let Ok(detail) = detail else { continue };
            let mut songs = tracks(id, &detail);
            fastrand::shuffle(&mut songs);
            let closeness = 0.65 + 0.25 * nearness.min(1.0);
            found.extend(songs.into_iter().take(3).map(|track| Suggestion { track, closeness }));
        }
        Ok(found)
    }

    async fn downloads(&self, t: &Track) -> Result<Vec<DownloadOption>> {
        let (id, name) = split_ref(t)?;
        let detail = self.metadata(id).await?;
        if !may_download(&detail["metadata"]) {
            return Err(Error::NotAllowed(
                "This recording can be streamed, but its page does not say it may be downloaded.".into(),
            ));
        }
        let files = detail["files"].as_array().map(Vec::as_slice).unwrap_or_default();
        let groups = group_files(files);
        let versions = groups
            .values()
            .find(|v| v.iter().any(|(_, a)| a.name == name))
            .ok_or_else(|| Error::NotFound("That recording".into()))?;
        versions
            .iter()
            .map(|(_, a)| {
                Ok(DownloadOption {
                    id: a.name.clone(),
                    format: a.format.into(),
                    extension: a.extension.clone(),
                    lossless: a.lossless,
                    bitrate_kbps: a.kbps,
                    size: a.size,
                    url: file_url(id, &a.name)?,
                })
            })
            .collect()
    }

    async fn discover(&self) -> Result<Vec<Shelf>> {
        let (labels, concerts) = tokio::join!(
            self.items("collection:netlabels", "week desc", 12),
            self.items("collection:etree", "week desc", 12),
        );
        let shelf = |title: &str, collections| Shelf {
            title: title.into(),
            provider: INFO.id.into(),
            tracks: vec![],
            collections,
        };
        Ok(vec![
            shelf("Netlabel releases people are playing", labels?),
            shelf("Live concerts", concerts?),
        ])
    }
}

/// Descriptions are HTML; only their text is wanted.
pub fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    let text = quick_xml::escape::unescape(&out).map(|s| s.into_owned()).unwrap_or(out);
    text.replace('\u{a0}', " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(meta: Value) -> Value {
        json!({ "metadata": meta, "files": [
            { "name": "02 b.mp3", "source": "derivative", "original": "02 b.flac", "size": "4000000", "length": "200" },
            { "name": "02 b.flac", "title": "Second", "track": "2/9", "size": "20000000", "length": "3:20" },
            { "name": "01 a.mp3", "title": "First", "size": "4000000", "length": "200" },
            { "name": "cover.jpg" }
        ]})
    }

    #[test]
    fn labels_leave_album_names_alone() {
        for (title, creator, wanted) in [
            ("[LBN003] Elisa Luu - The Time of Waiting", "Elisa Luu", "The Time of Waiting"),
            ("Transit - Harmattan [LC 043]", "Transit", "Harmattan [LC 043]"),
            ("K.M. Krebs - The Light (WH099)", "K.M. Krebs", "The Light"),
            ("White Blue Black", "Clouds In My Home", "White Blue Black"),
            ("1999", "Prince", "1999"),
            ("(1984)", "", "(1984)"),
            ("Élan - Été", "élan", "Élan - Été"),
        ] {
            assert_eq!(album_name(title, creator), wanted);
        }
    }

    #[test]
    fn versions_of_one_track_are_merged_and_the_best_plays() {
        let t = tracks("x", &item(json!({ "title": "Album", "creator": ["Band"], "date": "2012-01-01" })));
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].title.as_str(), t[0].codec.as_str()), ("First", "MP3"));
        assert_eq!((t[1].title.as_str(), t[1].codec.as_str(), t[1].track_no), ("Second", "FLAC", Some(2)));
        assert_eq!((t[1].duration_ms, t[1].artist.as_str(), t[1].year), (Some(200_000), "Band", Some(2012)));
    }

    #[test]
    fn downloads_need_a_licence_or_an_open_collection() {
        assert!(!may_download(&json!({ "collection": "opensource_audio" })));
        assert!(may_download(&json!({ "collection": ["x", "netlabels"] })));
        assert!(may_download(&json!({ "licenseurl": "http://creativecommons.org/licenses/by/4.0/" })));
        assert!(!may_download(&json!({ "collection": ["etree", "stream_only"] })));
        assert!(!may_download(&json!({ "licenseurl": "x", "access-restricted-item": "true" })));
    }

    #[test]
    fn subjects_leave_out_empty_words() {
        assert_eq!(subjects(&json!({ "subject": ["Netlabel", "Ambient", "drone"] })), ["ambient", "drone"]);
        assert_eq!(subjects(&json!({ "subject": "techno; Live concert" })), ["techno"]);
        assert!(subjects(&json!({})).is_empty());
    }

    #[test]
    fn licences_are_readable() {
        let l = |u: &str| license(&json!({ "licenseurl": u }));
        assert_eq!(l("http://creativecommons.org/licenses/by-nc-sa/4.0/").as_deref(), Some("CC BY-NC-SA"));
        assert_eq!(l("https://creativecommons.org/publicdomain/zero/1.0/").as_deref(), Some("CC0"));
    }

    #[test]
    fn addresses_are_escaped_and_queries_quoted() {
        assert_eq!(file_url("i", "a b/c#1.mp3").unwrap(), "https://archive.org/download/i/a%20b/c%231.mp3");
        assert_eq!(quote("AC/DC: live*"), "(\"AC\" AND \"DC\" AND \"live\")");
    }

    #[test]
    fn html_becomes_plain_text() {
        assert_eq!(strip_html("<p>Rock &amp; roll<br/>live</p>"), "Rock & roll live");
    }
}
