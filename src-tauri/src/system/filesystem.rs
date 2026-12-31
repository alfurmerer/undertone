//! Application directories, atomic writes and file-name templates.

use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

/// Every place on disk the app uses.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data: PathBuf,
    pub artwork: PathBuf,
    pub cache: PathBuf,
    /// Unfinished downloads. Kept out of the cache, which the user can clear.
    pub partial: PathBuf,
    pub logs: PathBuf,
}

impl AppPaths {
    /// `UNDERTONE_DATA_DIR` keeps everything in one folder, for portable use and tests.
    pub fn resolve(default_data: PathBuf, default_cache: PathBuf) -> Result<Self> {
        let (data, cache) = match std::env::var_os("UNDERTONE_DATA_DIR") {
            Some(dir) => (PathBuf::from(&dir), PathBuf::from(dir).join("cache")),
            None => (default_data, default_cache.join("cache")),
        };
        let paths = Self {
            artwork: cache.join("artwork"),
            logs: data.join("logs"),
            partial: data.join("partial"),
            data,
            cache,
        };
        for dir in [&paths.data, &paths.artwork, &paths.cache, &paths.partial, &paths.logs] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(paths)
    }

    pub fn database(&self) -> PathBuf {
        self.data.join("library.db")
    }

    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.toml")
    }
}

/// Writes through a temporary file so a crash never leaves half a file behind.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(|| Error::Invalid("path has no parent folder".into()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    std::io::Write::write_all(&mut tmp, bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| Error::Io(e.error))?;
    Ok(())
}

/// Reads a whole file, unless it is larger than anything of its kind.
pub fn read_file(path: &Path, max: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    std::fs::File::open(path)?.take(max + 1).read_to_end(&mut out)?;
    if out.len() as u64 > max {
        return Err(Error::Invalid(format!("That file is larger than {} MB.", max / (1024 * 1024))));
    }
    Ok(out)
}

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "mp3", "wav", "m4a", "m4b", "mp4", "aac", "ogg", "oga", "opus", "aif", "aiff", "caf",
];

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The longest name a folder or file gets. Windows counts characters and most
/// other systems count bytes; both stop at 255, and an ending still follows.
const MAX_NAME: usize = 180;

/// Makes one path component safe on every system.
pub fn sanitize_component(name: &str) -> String {
    const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL"];
    let mut clean: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            // Turning text around could disguise what kind of file it is.
            '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .take(120)
        .collect();
    clean.truncate(clean.floor_char_boundary(MAX_NAME));
    // Windows silently drops trailing dots and spaces.
    clean.truncate(clean.trim_end_matches(['.', ' ']).len());
    let clean = clean.trim_start().to_owned();
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase();
    let is_port = stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.as_bytes()[3].is_ascii_digit();
    if clean.is_empty() {
        "Unknown".into()
    } else if RESERVED.contains(&stem.as_str()) || is_port {
        format!("_{clean}")
    } else {
        clean
    }
}

/// Values a naming template can refer to.
#[derive(Debug, Default, Clone)]
pub struct TemplateFields {
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub title: String,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<i32>,
    pub genre: String,
}

pub const DEFAULT_TEMPLATE: &str = "{artist}/{album}/{track} - {title}";

/// Expands a template such as `{artist}/{album}/{track} - {title}` into a
/// relative path. `/` and `\` separate folders; everything substituted is
/// sanitised, so tag contents can never escape the music folder.
pub fn render_template(template: &str, fields: &TemplateFields) -> PathBuf {
    let or = |s: &str, fallback: &str| {
        if s.trim().is_empty() { fallback.to_owned() } else { s.trim().to_owned() }
    };
    let album_artist = if fields.album_artist.trim().is_empty() {
        or(&fields.artist, "Unknown Artist")
    } else {
        fields.album_artist.trim().to_owned()
    };
    let values: [(&str, String); 9] = [
        ("{artist}", or(&fields.artist, "Unknown Artist")),
        ("{album_artist}", album_artist.clone()),
        // How Settings writes it.
        ("{albumartist}", album_artist),
        ("{album}", or(&fields.album, "Singles")),
        ("{title}", or(&fields.title, "Untitled")),
        ("{track}", fields.track.map(|t| format!("{t:02}")).unwrap_or_default()),
        ("{disc}", fields.disc.map(|d| d.to_string()).unwrap_or_default()),
        ("{year}", fields.year.map(|y| y.to_string()).unwrap_or_default()),
        ("{genre}", or(&fields.genre, "Unknown Genre")),
    ];

    let template = if template.trim().is_empty() { DEFAULT_TEMPLATE } else { template };
    let mut path = PathBuf::new();
    for part in template.split(['/', '\\']).filter(|p| !matches!(p.trim(), "" | "." | "..")) {
        let mut out = part.to_owned();
        for (key, value) in &values {
            out = out.replace(key, value);
        }
        // An absent number leaves " - Title" or "() Album"; tidy that up.
        let out = out.replace("()", "").replace("[]", "");
        path.push(sanitize_component(out.trim_start_matches(['-', ' '])));
    }
    if path.as_os_str().is_empty() { PathBuf::from("Untitled") } else { path }
}

/// Appends ` (2)`, ` (3)`… until the name is free.
pub fn unique_path(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file").to_owned();
    let ext = path.extension().and_then(|s| s.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    (2..)
        .map(|n| path.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .expect("an unused file name exists")
}

/// Total size of a directory, for the cache display in Settings.
pub fn dir_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> TemplateFields {
        TemplateFields {
            artist: "AC/DC".into(),
            album: "Back in Black".into(),
            title: "Hells Bells?".into(),
            track: Some(1),
            ..Default::default()
        }
    }

    #[test]
    fn default_template_builds_artist_album_track() {
        let expected: PathBuf = ["AC_DC", "Back in Black", "01 - Hells Bells_"].iter().collect();
        assert_eq!(render_template(DEFAULT_TEMPLATE, &fields()), expected);
    }

    #[test]
    fn missing_track_number_leaves_no_dangling_separator() {
        let f = TemplateFields { track: None, ..fields() };
        assert!(render_template(DEFAULT_TEMPLATE, &f).ends_with("Hells Bells_"));
    }

    #[test]
    fn tags_cannot_escape_the_music_folder() {
        let f = TemplateFields { artist: "..".into(), album: "../../etc".into(), ..fields() };
        let path = render_template(DEFAULT_TEMPLATE, &f);
        assert!(path.components().all(|c| matches!(c, std::path::Component::Normal(_))), "{path:?}");
        assert!(render_template("../../{title}", &fields()).components().count() == 1);
    }

    #[test]
    fn reserved_and_trailing_names_are_fixed() {
        assert_eq!(sanitize_component("CON"), "_CON");
        assert_eq!(sanitize_component("com1.txt"), "_com1.txt");
        assert_eq!(sanitize_component("Album..."), "Album");
        assert_eq!(sanitize_component("  "), "Unknown");
        assert_eq!(sanitize_component("song\u{202E}3pm.exe"), "song_3pm.exe");
        let long = sanitize_component(&"\u{97F3}".repeat(200));
        assert!(long.len() <= MAX_NAME && long.chars().all(|c| c == '\u{97F3}'));
    }

    #[test]
    fn every_placeholder_in_settings_works() {
        let f = TemplateFields { album_artist: "Various".into(), disc: Some(2), year: Some(1980), genre: "Rock".into(), ..fields() };
        let path = render_template("{albumartist}/{album_artist}/{disc}{track} {year} {genre}", &f);
        assert_eq!(path, ["Various", "Various", "201 1980 Rock"].iter().collect::<PathBuf>());
    }

    #[test]
    fn large_files_are_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        std::fs::write(&path, [0; 11]).unwrap();
        assert!(read_file(&path, 10).is_err());
        assert_eq!(read_file(&path, 11).unwrap().len(), 11);
    }
}
