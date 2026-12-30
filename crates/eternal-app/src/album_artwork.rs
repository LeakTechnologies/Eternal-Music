//! An album-wide artwork gallery.
//!
//! Embedded pictures belong to one track. The cover of an album, however, is
//! chosen by the album, not by whichever track happens to be first in a list.
//! This store keeps an ordered copy of the pictures selected for an album and a
//! separate primary index. Changing the primary never rewrites a music file or
//! reorders its embedded frames.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
};

use anyhow::{Context, Result};
use eternal_core::{artist_credits::ArtistCredits, Track};
use serde::{Deserialize, Serialize};

/// Changes whenever an album gallery is replaced or its primary changes.
/// Playlist and other artwork caches use it to invalidate artwork-only edits.
static ARTWORK_REVISION: AtomicU64 = AtomicU64::new(1);

pub fn revision() -> u64 {
    ARTWORK_REVISION.load(Ordering::Relaxed)
}

fn bump_revision() {
    ARTWORK_REVISION.fetch_add(1, Ordering::Relaxed);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumRef {
    pub title: String,
    pub artist: String,
}

impl AlbumRef {
    pub fn new(title: &str, artist: &str) -> Self {
        Self {
            title: title.trim().to_owned(),
            artist: artist.trim().to_owned(),
        }
    }

    pub fn from_track(track: &Track) -> Self {
        let artist = track
            .album_artist
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| {
                ArtistCredits::from_local(track.artist.as_deref().unwrap_or_default())
                    .display_credit
            });
        Self::new(track.album.as_deref().unwrap_or_default(), &artist)
    }

    fn cache_key(&self) -> String {
        format!(
            "{}\u{1f}{}",
            normalize(&self.title),
            normalize(&self.artist)
        )
    }

    fn directory_name(&self) -> String {
        format!("{:016x}", fnv1a(self.cache_key().as_bytes()))
    }
}

#[derive(Clone, Debug)]
pub struct Gallery {
    pub images: Vec<PathBuf>,
    pub primary: usize,
}

impl Gallery {
    pub fn primary_path(&self) -> Option<&Path> {
        self.images.get(self.primary).map(PathBuf::as_path)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredImage {
    file: String,
    #[serde(default)]
    hash: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Manifest {
    album: String,
    album_artist: String,
    images: Vec<StoredImage>,
    primary: usize,
}

fn normalize(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn image_hash(bytes: &[u8]) -> String {
    format!("{:016x}", fnv1a(bytes))
}

fn store_root() -> Option<PathBuf> {
    crate::state::config_root().map(|root| root.join("Eternal").join("album-artwork"))
}

fn album_directory(album: &AlbumRef) -> Option<PathBuf> {
    Some(store_root()?.join(album.directory_name()))
}

fn manifest_path(album: &AlbumRef) -> Option<PathBuf> {
    Some(album_directory(album)?.join("index.json"))
}

fn load_manifest(album: &AlbumRef) -> Option<Manifest> {
    let path = manifest_path(album)?;
    let bytes = std::fs::read(path).ok()?;
    let manifest: Manifest = serde_json::from_slice(&bytes).ok()?;
    if normalize(&manifest.album) != normalize(&album.title)
        || normalize(&manifest.album_artist) != normalize(&album.artist)
    {
        return None;
    }
    Some(manifest)
}

fn save_manifest(album: &AlbumRef, manifest: &Manifest) -> Result<()> {
    let path = manifest_path(album).context("Album artwork cache is unavailable")?;
    let parent = path
        .parent()
        .context("Album artwork directory is unavailable")?;
    std::fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    let temporary = parent.join("index.json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(manifest)?)
        .with_context(|| format!("writing {}", temporary.display()))?;
    // Windows does not replace an existing target with rename.
    if path.exists() {
        std::fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
    }
    std::fs::rename(&temporary, &path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

fn gallery_from_manifest(album: &AlbumRef, manifest: &Manifest) -> Option<Gallery> {
    let directory = album_directory(album)?;
    let images: Vec<PathBuf> = manifest
        .images
        .iter()
        .map(|image| directory.join(&image.file))
        .filter(|path| path.is_file())
        .collect();
    if images.is_empty() {
        return None;
    }
    Some(Gallery {
        primary: manifest.primary.min(images.len() - 1),
        images,
    })
}

fn cache() -> &'static Mutex<HashMap<String, Option<Gallery>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Gallery>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn invalidate(album: &AlbumRef) {
    if let Ok(mut cache) = cache().lock() {
        cache.remove(&album.cache_key());
    }
}

/// The album's gallery, if one has been imported.
pub fn gallery(album: &AlbumRef) -> Option<Gallery> {
    let key = album.cache_key();
    if let Ok(cache) = cache().lock() {
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
    }
    let loaded = load_manifest(album).and_then(|manifest| gallery_from_manifest(album, &manifest));
    if let Ok(mut cache) = cache().lock() {
        cache.insert(key, loaded.clone());
    }
    loaded
}

pub fn primary(album: &AlbumRef) -> Option<PathBuf> {
    gallery(album).and_then(|gallery| gallery.primary_path().map(Path::to_path_buf))
}

pub fn primary_index(album: &AlbumRef) -> Option<usize> {
    gallery(album).map(|gallery| gallery.primary)
}

/// Import pictures from a track when this album has no gallery yet.
///
/// This is deliberately not called for every album in the library. A caller
/// asks for one album when it is opened, which keeps the first use of the
/// feature local and avoids a library-wide extraction sweep.
pub fn ensure_from_source(album: &AlbumRef, source: &Path) -> Result<bool> {
    if gallery(album).is_some() {
        return Ok(false);
    }
    import_from_source(album, source)?;
    Ok(true)
}

/// Replace the album gallery with the pictures currently carried by `source`.
///
/// The primary is preserved by image content when possible, so adding a new
/// picture does not silently make it the cover. A new gallery starts with its
/// first picture as primary.
pub fn import_from_source(album: &AlbumRef, source: &Path) -> Result<()> {
    let directory = album_directory(album).context("Album artwork cache is unavailable")?;
    std::fs::create_dir_all(&directory)
        .with_context(|| format!("creating {}", directory.display()))?;
    let scratch = std::env::temp_dir().join(format!(
        "eternal-album-artwork-{}-{}",
        std::process::id(),
        fnv1a(album.cache_key().as_bytes())
    ));
    let _ = std::fs::remove_dir_all(&scratch);
    let extracted = eternal_core::artwork::ArtworkEditor::discover()
        .and_then(|editor| editor.extract(source, &scratch));
    let extracted = match extracted {
        Ok(extracted) => extracted,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&scratch);
            return Err(error).context("reading the album artwork");
        }
    };

    let previous = load_manifest(album);
    let previous_primary = previous.as_ref().and_then(|manifest| {
        manifest
            .images
            .get(manifest.primary)
            .map(|image| image.hash.clone())
    });
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);

    let mut images = Vec::new();
    for (index, picture) in extracted.iter().enumerate() {
        let bytes = match std::fs::read(&picture.path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let extension = picture
            .path
            .extension()
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .unwrap_or("img");
        let file = format!("{stamp}-{index:02}.{extension}");
        if std::fs::copy(&picture.path, directory.join(&file)).is_err() {
            continue;
        }
        images.push(StoredImage {
            file,
            hash: image_hash(&bytes),
        });
    }
    let _ = std::fs::remove_dir_all(&scratch);

    if images.is_empty() {
        // A removed gallery must stop supplying a cover. Keep the old files for
        // recovery, but remove the manifest that points at them.
        if let Some(path) = manifest_path(album) {
            let _ = std::fs::remove_file(path);
        }
        invalidate(album);
        bump_revision();
        return Ok(());
    }

    let primary = previous_primary
        .and_then(|hash| images.iter().position(|image| image.hash == hash))
        .unwrap_or(0);
    let manifest = Manifest {
        album: album.title.clone(),
        album_artist: album.artist.clone(),
        images,
        primary,
    };
    if let Err(error) = save_manifest(album, &manifest) {
        let _ = std::fs::remove_dir_all(&directory);
        return Err(error);
    }
    invalidate(album);
    bump_revision();
    Ok(())
}

pub fn set_primary(album: &AlbumRef, index: usize) -> Result<bool> {
    let Some(mut manifest) = load_manifest(album) else {
        return Ok(false);
    };
    if index >= manifest.images.len() {
        return Ok(false);
    }
    if manifest.primary == index {
        return Ok(true);
    }
    manifest.primary = index;
    save_manifest(album, &manifest)?;
    invalidate(album);
    bump_revision();
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn album_keys_ignore_case_and_collapse_whitespace() {
        let a = AlbumRef::new("  Drama ", "AESPA");
        let b = AlbumRef::new("drama", "aespa");
        assert_eq!(a.cache_key(), b.cache_key());
        assert_eq!(a.directory_name(), b.directory_name());
    }

    #[test]
    fn a_gallery_with_no_images_is_not_returned() {
        let album = AlbumRef::new("No Such Album", "No Such Artist");
        assert!(gallery(&album).is_none());
        assert!(primary(&album).is_none());
    }

    /// Manual check against a real file:
    /// `ETERNAL_TEST_ARTWORK="C:\Example\Music\LEMONADE.flac" cargo test -p eternal-app live_import -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_import_reads_every_embedded_picture() {
        let source = std::env::var("ETERNAL_TEST_ARTWORK").expect("ETERNAL_TEST_ARTWORK");
        let album = AlbumRef::new("LEMONADE", "aespa");
        import_from_source(&album, Path::new(&source)).expect("album artwork import");
        let gallery = gallery(&album).expect("imported gallery");
        eprintln!(
            "album artwork: {} image(s), primary {}",
            gallery.images.len(),
            gallery.primary
        );
        assert!(gallery.images.len() > 1);
    }
}
