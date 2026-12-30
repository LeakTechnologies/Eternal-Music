//! Album artwork for the display in the interface bar.
//!
//! The library XML carries an `Artwork Count` but no image: the artwork lives
//! inside the audio file. FFmpeg already reads those files for the probe, so it
//! is what extracts the cover here, into a cache directory so a track played
//! twice costs one extraction rather than two.
//!
//! Extraction is attempted once per track and the failure is remembered, because
//! a file without a cover is asked about every time it plays and re-running
//! FFmpeg on it would be pure noise.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use eternal_core::TrackId;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ArtworkKey {
    track: TrackId,
    source: PathBuf,
    stamp: Option<(u64, Option<SystemTime>)>,
    /// A folder cover can appear or be replaced without touching the audio file.
    folder_cover: Option<(PathBuf, Option<SystemTime>)>,
}

impl ArtworkKey {
    fn new(track: TrackId, source: &Path) -> Self {
        let source = source.canonicalize().unwrap_or_else(|_| source.to_owned());
        let stamp = source.metadata().ok().map(|m| (m.len(), m.modified().ok()));
        let folder_cover = folder_cover(&source).map(|path| {
            let stamp = path.metadata().ok().and_then(|m| m.modified().ok());
            (path, stamp)
        });
        Self {
            track,
            source,
            stamp,
            folder_cover,
        }
    }
}

/// Find the album's own cover file when the audio file has no embedded picture.
fn folder_cover(source: &Path) -> Option<PathBuf> {
    let folder = source.parent()?;
    for name in eternal_core::scan::ARTWORK_FILENAMES {
        let candidate = folder.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let mut best: Option<PathBuf> = None;
    for entry in std::fs::read_dir(folder).ok()? {
        let candidate = entry.ok()?.path();
        if !candidate.is_file() {
            continue;
        }
        let extension = candidate
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "jpg" | "jpeg" | "png" | "webp") {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|existing| eternal_core::scan::prefer_artwork(Some(existing), &candidate))
        {
            best = Some(candidate);
        }
    }
    best
}

/// Where covers fetched from the catalogue are kept.
///
/// This is application state, not a music folder: nothing is written into a
/// file the operator owns. A file that carries its own picture keeps it - the
/// display prefers the embedded image and falls back to this cache.
pub fn cache_directory() -> Option<PathBuf> {
    let directory = crate::state::config_root()?.join("Eternal").join("artwork");
    std::fs::create_dir_all(&directory).ok()?;
    Some(directory)
}

/// The cover already fetched for a track, if one was.
///
/// The catalogue's covers are always JPEGs, but a picture taken out of an
/// archive keeps its own extension, so both are looked for.
pub fn fetched_cover(track: TrackId) -> Option<PathBuf> {
    let directory = cache_directory()?;
    ["jpg", "jpeg", "png"]
        .iter()
        .map(|extension| directory.join(format!("fetched-{}.{extension}", track.0)))
        .find(|path| path.is_file())
}

/// Keeps `source` as this track's cover, returning where it was kept.
///
/// This is the same cache the catalogue fills, so the display finds it without
/// knowing where the picture came from. The file is copied rather than moved:
/// the archive's extracted folder is the operator's, and its cover is theirs to
/// keep.
pub fn store_cover(track: TrackId, source: &Path) -> std::io::Result<PathBuf> {
    let directory = cache_directory()
        .ok_or_else(|| std::io::Error::other("the artwork cache is not available"))?;
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|extension| matches!(extension.as_str(), "jpg" | "jpeg" | "png"))
        .ok_or_else(|| std::io::Error::other("the picture is neither a JPEG nor a PNG"))?;
    let destination = directory.join(format!("fetched-{}.{extension}", track.0));
    std::fs::copy(source, &destination)?;
    Ok(destination)
}

#[derive(Default)]
pub struct ArtworkCache {
    /// Extracted cover per track. `Some(None)` is "asked, and there is none".
    covers: HashMap<ArtworkKey, Option<PathBuf>>,
}

impl ArtworkCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The cached answer for this source, including a remembered "no cover".
    /// `None` means the question has not been asked yet; `Some(None)` means it
    /// was asked and the file has no usable picture.
    pub fn cached(&self, track: TrackId, source: &Path) -> Option<Option<PathBuf>> {
        self.covers.get(&ArtworkKey::new(track, source)).cloned()
    }

    /// Keep an answer produced by the background cover worker.
    pub fn remember(&mut self, track: TrackId, source: &Path, cover: Option<PathBuf>) {
        self.covers.insert(ArtworkKey::new(track, source), cover);
    }
}

/// Extract one cover into `directory`, or report that the file has none.
///
/// This is separate from [`ArtworkCache`] so a background worker can resolve a
/// cover without borrowing the UI-owned cache. It performs no library edits and
/// writes only into the application's temporary artwork directory.
fn extract_cover(directory: &Path, key: &ArtworkKey, source: &Path) -> Option<PathBuf> {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hash);
    let destination = directory.join(format!("source-{:016x}.jpg", hash.finish()));
    if destination.is_file() {
        return Some(destination);
    }
    // `-c:v mjpeg` re-encodes whatever the cover is (JPEG or PNG) to one
    // format the display can load, rather than hoping the container's codec
    // can be copied out byte for byte.
    let mut command = Command::new("ffmpeg");
    command
        .args(["-v", "error", "-y", "-i"])
        .arg(source)
        .args(["-an", "-c:v", "mjpeg", "-frames:v", "1"])
        .arg(&destination)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let status = command.status().ok()?;
    if !status.success() || !destination.is_file() {
        return None;
    }
    Some(destination)
}

/// Produce one size-specific cache copy of a cover.
///
/// List surfaces should ask for the size they actually draw instead of sharing
/// the largest derivative. The cache key includes the requested edge and the
/// source stamp, so replacing a cover cannot leave a stale row or grid tile.
pub fn cover_thumbnail_at(source: &Path, max_edge: u32) -> Option<PathBuf> {
    let max_edge = max_edge.max(16);
    let directory = std::env::temp_dir().join("eternal-artwork-thumbs");
    std::fs::create_dir_all(&directory).ok()?;
    let source = source.canonicalize().unwrap_or_else(|_| source.to_owned());
    let stamp = source.metadata().ok().map(|m| (m.len(), m.modified().ok()));
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hash);
    stamp.hash(&mut hash);
    max_edge.hash(&mut hash);
    let destination = directory.join(format!("thumb-{max_edge}-{:016x}.jpg", hash.finish()));
    if destination.is_file() {
        return Some(destination);
    }
    let image = image::ImageReader::open(&source)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let thumbnail = image.thumbnail(max_edge, max_edge).to_rgb8();
    let quality = if max_edge <= 128 { 82 } else { 85 };
    let mut encoded = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, quality)
        .encode_image(&thumbnail)
        .ok()?;
    std::fs::write(&destination, encoded).ok()?;
    Some(destination)
}

/// Resolve a cover off the UI thread.
///
/// The file's own picture wins; a fetched one is the fallback. A source with no
/// picture is an ordinary `None`, not an error. Slow extraction is logged so a
/// stalled first play can be attributed without blocking the event loop.
pub fn resolve_cover(track: TrackId, source: &Path) -> Option<PathBuf> {
    let started = Instant::now();
    let directory = std::env::temp_dir().join("eternal-artwork");
    let cover = std::fs::create_dir_all(&directory)
        .ok()
        .and_then(|()| {
            let key = ArtworkKey::new(track, source);
            extract_cover(&directory, &key, source)
        })
        .or_else(|| folder_cover(source))
        .or_else(|| fetched_cover(track));
    let elapsed = started.elapsed();
    if elapsed >= Duration::from_millis(500) {
        crate::diagnostics::log(
            "artwork",
            &format!(
                "cover for track {} took {} ms (found={})",
                track.0,
                elapsed.as_millis(),
                cover.is_some()
            ),
        );
    }
    cover
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_track_ids_in_different_files_have_distinct_artwork_keys() {
        assert_ne!(
            ArtworkKey::new(TrackId(1), Path::new("source-a.mp3")),
            ArtworkKey::new(TrackId(1), Path::new("source-b.mp3"))
        );
    }

    #[test]
    fn covers_have_size_specific_derivatives() {
        let source =
            std::env::temp_dir().join(format!("eternal-artwork-size-{}.png", std::process::id()));
        let image = image::RgbImage::from_fn(320, 240, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 120])
        });
        image.save(&source).unwrap();

        let small = cover_thumbnail_at(&source, 64).expect("small thumbnail");
        let large = cover_thumbnail_at(&source, 256).expect("large thumbnail");
        assert_ne!(small, large);
        let small_image = image::ImageReader::open(&small).unwrap().decode().unwrap();
        let large_image = image::ImageReader::open(&large).unwrap().decode().unwrap();
        assert!(small_image.width() <= 64 && small_image.height() <= 64);
        assert!(large_image.width() <= 256 && large_image.height() <= 256);

        let _ = std::fs::remove_file(source);
        let _ = std::fs::remove_file(small);
        let _ = std::fs::remove_file(large);
    }

    #[test]
    fn replacing_file_contents_invalidates_the_source_stamp() {
        let path =
            std::env::temp_dir().join(format!("eternal-artwork-stamp-{}", std::process::id()));
        std::fs::write(&path, b"first").unwrap();
        let first = ArtworkKey::new(TrackId(1), &path);
        std::fs::write(&path, b"a different size").unwrap();
        assert_ne!(first, ArtworkKey::new(TrackId(1), &path));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_without_artwork_is_remembered_as_having_none() {
        let directory =
            std::env::temp_dir().join(format!("eternal-no-cover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let missing = directory.join("eternal-artwork-no-such-file.mp3");
        let mut cache = ArtworkCache::new();
        assert!(resolve_cover(TrackId(1), &missing).is_none());
        // A remembered absence must not run FFmpeg again.
        cache.remember(TrackId(1), &missing, None);
        assert_eq!(cache.cached(TrackId(1), &missing), Some(None));
        assert_eq!(cache.cached(TrackId(1), &missing), Some(None));
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn a_folder_cover_is_used_when_the_file_has_no_embedded_picture() {
        let directory =
            std::env::temp_dir().join(format!("eternal-folder-cover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let source = directory.join("track.flac");
        let cover = directory.join("cover.jpg");
        std::fs::write(&source, b"not an audio file").unwrap();
        std::fs::write(&cover, b"not a real image").unwrap();
        assert_eq!(resolve_cover(TrackId(7), &source), Some(cover));
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn a_background_answer_distinguishes_unknown_from_no_cover() {
        let mut cache = ArtworkCache::new();
        let source = std::env::temp_dir().join("eternal-artwork-background.mp3");
        assert_eq!(cache.cached(TrackId(1), &source), None);
        cache.remember(TrackId(1), &source, None);
        assert_eq!(cache.cached(TrackId(1), &source), Some(None));
        cache.remember(TrackId(1), &source, Some(source.clone()));
        assert_eq!(cache.cached(TrackId(1), &source), Some(Some(source)));
    }
}
