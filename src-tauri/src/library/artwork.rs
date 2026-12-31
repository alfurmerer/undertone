//! Cover art cache and colour extraction.
//!
//! Each picture is stored once per size, named after a hash of its bytes, so
//! an album's tracks share one set of files. The UI loads them through the
//! `art://` protocol and never touches original files.

use super::database::Database;
use crate::error::{Error, Result};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageReader, RgbImage};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// List rows.
    Small,
    /// Grid cards and the mini-player.
    Medium,
    /// The now-playing screen.
    Large,
}

impl Size {
    const ALL: [(Size, u32, &'static str); 3] =
        [(Size::Large, 800, "l"), (Size::Medium, 360, "m"), (Size::Small, 112, "s")];

    pub fn parse(s: &str) -> Self {
        match s {
            "s" => Size::Small,
            "l" => Size::Large,
            _ => Size::Medium,
        }
    }

    fn suffix(self) -> &'static str {
        Self::ALL.iter().find(|(s, ..)| *s == self).map_or("m", |(.., suffix)| suffix)
    }
}

/// 64-bit FNV-1a over 8-byte words. Stable across releases, which the names
/// of cached files depend on.
fn hash(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ bytes.len() as u64;
    let mut chunks = bytes.chunks_exact(8);
    let mut mix = |word: u64| {
        h = (h ^ word).wrapping_mul(0x0000_0100_0000_01b3);
        h ^= h >> 32;
    };
    for chunk in &mut chunks {
        mix(u64::from_le_bytes(chunk.try_into().expect("chunk is 8 bytes")));
    }
    for &byte in chunks.remainder() {
        mix(byte as u64);
    }
    h
}

/// Opens a picture. A crafted one must not be able to exhaust memory.
pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|e| Error::Invalid(format!("That picture could not be read: {e}")))
}

pub struct ArtworkCache {
    dir: PathBuf,
    /// Songs of one album are scanned side by side and share a cover. These
    /// make one thread write it while the others wait and then find it.
    writing: [Mutex<()>; 16],
}

impl ArtworkCache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, writing: Default::default() }
    }

    /// Cache files are named by us; anything else is refused.
    fn is_key(key: &str) -> bool {
        key.len() == 17
            && matches!(key.as_bytes()[0], b'a' | b'r')
            && key.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
    }

    pub fn path(&self, key: &str, size: Size) -> Option<PathBuf> {
        Self::is_key(key).then(|| self.dir.join(format!("{key}_{}.jpg", size.suffix())))
    }

    /// Key under which the picture at a web address is cached.
    pub fn remote_key(url: &str) -> String {
        format!("r{:016x}", hash(url.as_bytes()))
    }

    /// Stores a picture from a file's tags and returns its key.
    pub fn store(&self, bytes: &[u8]) -> Result<String> {
        let key = format!("a{:016x}", hash(bytes));
        self.store_as(&key, bytes)?;
        Ok(key)
    }

    pub fn store_as(&self, key: &str, bytes: &[u8]) -> Result<()> {
        let small = self
            .path(key, Size::Small)
            .ok_or_else(|| Error::Internal("bad artwork key".into()))?;
        if small.exists() {
            return Ok(());
        }
        let slot = hash(key.as_bytes()) as usize % self.writing.len();
        let _writing = self.writing[slot].lock().unwrap_or_else(|e| e.into_inner());
        if small.exists() {
            return Ok(());
        }
        let mut picture = decode(bytes)?;
        // Largest first: each size is made from the previous one. The small
        // file is written last and marks the set as complete.
        for (size, pixels, _) in Size::ALL {
            if picture.width().max(picture.height()) > pixels {
                picture = picture.thumbnail(pixels, pixels);
            }
            let mut out = Vec::new();
            JpegEncoder::new_with_quality(&mut out, 86)
                .encode_image(&flatten(&picture))
                .map_err(|e| Error::Internal(e.to_string()))?;
            let path = self.path(key, size).expect("the key was checked above");
            crate::system::filesystem::write_atomic(&path, &out)?;
        }
        Ok(())
    }

    /// Deletes cached web artwork, oldest first, until it fits `max_bytes`.
    /// Artwork from local files stays; it goes when the cache is cleared.
    pub fn trim_remote(&self, max_bytes: u64) -> Result<()> {
        let mut files: Vec<_> = std::fs::read_dir(&self.dir)?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with('r'))
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((m.modified().ok()?, m.len(), e.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort();
        for (_, len, path) in files {
            if total <= max_bytes {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                total -= len;
            }
        }
        Ok(())
    }

    pub fn clear_remote(&self) -> Result<()> {
        self.trim_remote(0)
    }
}

/// JPEG has no transparency, so transparent covers are laid on dark grey.
fn flatten(picture: &DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let rgba = picture.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y).0;
        let a = p[3] as u32;
        image::Rgb([0, 1, 2].map(|i| ((p[i] as u32 * a + 24 * (255 - a)) / 255) as u8))
    })
}

/// A cover picture lying next to the music files.
pub fn folder_cover(dir: &Path) -> Option<PathBuf> {
    ["cover", "folder", "front", "album"]
        .iter()
        .flat_map(|stem| ["jpg", "jpeg", "png", "webp"].map(|ext| dir.join(format!("{stem}.{ext}"))))
        .find(|p| p.is_file())
}

/// Colours the UI uses for backgrounds and accents, as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    /// A lively colour that stays readable on dark backgrounds.
    pub accent: String,
    /// Up to four prominent colours, most common first.
    pub colors: Vec<String>,
}

pub fn palette(db: &Database, cache: &ArtworkCache, key: &str) -> Result<Palette> {
    let cached: Option<String> = db.read(|c| {
        Ok(c.query_row("SELECT colors FROM palettes WHERE art = ?", [key], |r| r.get(0)).optional()?)
    })?;
    if let Some(palette) = cached.and_then(|t| serde_json::from_str(&t).ok()) {
        return Ok(palette);
    }
    let path = cache
        .path(key, Size::Small)
        .filter(|p| p.exists())
        .ok_or_else(|| Error::NotFound("That cover".into()))?;
    let picture = image::open(path).map_err(|e| Error::Internal(e.to_string()))?.to_rgb8();
    let palette = extract_palette(&picture);
    let text = serde_json::to_string(&palette)?;
    db.write(|tx| {
        Ok(tx.execute("INSERT OR REPLACE INTO palettes VALUES (?, ?)", params![key, text]).map(drop)?)
    })?;
    Ok(palette)
}

/// Groups pixels into 12 hue families plus greys, and scores each family by
/// how common and how colourful it is.
pub fn extract_palette(picture: &RgbImage) -> Palette {
    #[derive(Default, Clone, Copy)]
    struct Bucket {
        weight: f32,
        rgb: [f32; 3],
    }
    let mut buckets = [Bucket::default(); 14];
    for p in picture.pixels() {
        let rgb = p.0.map(|c| c as f32 / 255.0);
        let (h, s, l) = to_hsl(rgb);
        let colourful = s * (1.0 - (2.0 * l - 1.0).abs());
        let (index, weight) = if colourful < 0.08 {
            (if l < 0.5 { 12 } else { 13 }, 0.12)
        } else {
            (((h * 12.0) as usize).min(11), 0.25 + colourful)
        };
        let b = &mut buckets[index];
        b.weight += weight;
        for i in 0..3 {
            b.rgb[i] += rgb[i] * weight;
        }
    }
    let mut found: Vec<([f32; 3], f32, bool)> = buckets
        .iter()
        .enumerate()
        .filter(|(_, b)| b.weight > 0.0)
        .map(|(i, b)| (b.rgb.map(|c| c / b.weight), b.weight, i < 12))
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));

    let accent = match found.iter().find(|(.., is_colour)| *is_colour) {
        Some((rgb, ..)) => {
            let (h, s, l) = to_hsl(*rgb);
            hex(from_hsl(h, s.clamp(0.45, 0.85), l.clamp(0.58, 0.72)))
        }
        None => "#a8b0bd".into(),
    };
    Palette { accent, colors: found.iter().take(4).map(|(rgb, ..)| hex(*rgb)).collect() }
}

fn hex(rgb: [f32; 3]) -> String {
    let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn to_hsl([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s.min(1.0), l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let channel = |n: f32| {
        let k = (n + h * 12.0) % 12.0;
        l - c / 2.0 * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [channel(0.0), channel(8.0), channel(4.0)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tags::test_support::png;

    #[test]
    fn stores_every_size_once() {
        let dir = tempfile::tempdir().unwrap();
        let cache = ArtworkCache::new(dir.path().into());
        let key = cache.store(&png([10, 200, 90])).unwrap();
        assert_eq!(cache.store(&png([10, 200, 90])).unwrap(), key);
        assert_ne!(cache.store(&png([200, 10, 90])).unwrap(), key);
        for (size, ..) in Size::ALL {
            assert!(cache.path(&key, size).unwrap().exists());
        }
    }

    #[test]
    fn many_threads_can_store_the_same_cover() {
        let dir = tempfile::tempdir().unwrap();
        let cache = ArtworkCache::new(dir.path().into());
        let picture = png([40, 90, 200]);
        std::thread::scope(|s| {
            let threads: Vec<_> = (0..12).map(|_| s.spawn(|| cache.store(&picture).unwrap())).collect();
            let keys: std::collections::HashSet<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
            assert_eq!(keys.len(), 1);
        });
    }

    #[test]
    fn keys_cannot_point_outside_the_cache() {
        let cache = ArtworkCache::new("cache".into());
        for bad in ["..\\..\\x", "a/../../../../etc", "", "a123", "x0123456789abcdef"] {
            assert!(cache.path(bad, Size::Small).is_none(), "{bad}");
        }
    }

    #[test]
    fn accent_follows_the_colourful_part_of_the_cover() {
        // Mostly black with a red corner: the accent should still be red.
        let picture = RgbImage::from_fn(50, 50, |x, y| {
            image::Rgb(if x < 15 && y < 25 { [220, 30, 30] } else { [5, 5, 8] })
        });
        let accent = extract_palette(&picture).accent;
        let r = u8::from_str_radix(&accent[1..3], 16).unwrap();
        let g = u8::from_str_radix(&accent[3..5], 16).unwrap();
        assert!(r > 180 && g < 140, "{accent}");
    }

    #[test]
    fn grey_covers_get_a_neutral_accent() {
        let picture = RgbImage::from_pixel(20, 20, image::Rgb([128, 128, 128]));
        assert_eq!(extract_palette(&picture).accent, "#a8b0bd");
    }

    #[test]
    fn hsl_conversion_round_trips() {
        for rgb in [[0.2, 0.5, 0.9], [0.9, 0.1, 0.3], [0.4, 0.8, 0.2], [0.5, 0.5, 0.5]] {
            let (h, s, l) = to_hsl(rgb);
            let back = from_hsl(h, s, l);
            for i in 0..3 {
                assert!((rgb[i] - back[i]).abs() < 0.01, "{rgb:?} became {back:?}");
            }
        }
    }
}
