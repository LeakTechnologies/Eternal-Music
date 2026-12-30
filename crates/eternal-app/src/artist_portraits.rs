//! Host-owned artist portraits.
//!
//! Last.fm is the artist-information provider, but its `artist.getInfo` images
//! are frequently placeholders. TheAudioDB supplies the portrait while Last.fm
//! keeps the biography, tags, similar artists and the future scrobbling path.
//!
//! The desktop owns the provider key, request pacing and cache. The paired
//! Android client asks the host for bytes and never needs a provider key.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use eternal_sync::{
    ArtistBackdrop, ArtistBackdropSource, ArtistPortrait, ArtistPortraitSource,
    ArtistPortraitWriter, ArtistProfileSource,
};
use serde::{Deserialize, Serialize};

const API_HOST: &str = "www.theaudiodb.com";
const API_KEY_ENV: &str = "ETERNAL_THEAUDIODB_API_KEY";
/// TheAudioDB documents this shared key for development. A personal key must
/// be supplied through the environment for release builds.
const TEST_API_KEY: &str = "123";

fn configured_api_key() -> String {
    std::env::var(API_KEY_ENV)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            if cfg!(debug_assertions) {
                TEST_API_KEY.to_owned()
            } else {
                String::new()
            }
        })
}
const USER_AGENT: &str = "Eternal/0.1.31 (https://github.com/LeakTechnologies/Eternal-Music)";
const PORTRAIT_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const NOT_FOUND_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// The shared test key is limited to 30 requests per minute. Portraits are
/// requested when an artist page opens, not during a library-wide sweep.
const BETWEEN_REQUESTS: Duration = Duration::from_secs(2);
const IMAGE_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheEntry {
    /// Relative file name below the portrait cache directory. `None` records
    /// a negative answer so a missing artist is not requested repeatedly.
    file: Option<String>,
    #[serde(default)]
    mime: Option<String>,
    fetched_at_epoch_seconds: u64,
    /// Avoid re-reading a just-downloaded image. Not persisted.
    #[serde(skip)]
    bytes: Option<Arc<Vec<u8>>>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CacheFile {
    portraits: HashMap<String, CacheEntry>,
}

pub struct TheAudioDbPortraits {
    api_key: String,
    cache: Mutex<HashMap<String, CacheEntry>>,
    cache_dir: Option<PathBuf>,
    last_request: Mutex<Option<Instant>>,
}

impl TheAudioDbPortraits {
    fn new() -> Self {
        let api_key = configured_api_key();
        let cache_dir =
            crate::state::config_root().map(|root| root.join("Eternal").join("artist-portraits"));
        let cache = cache_dir
            .as_deref()
            .map(|dir| dir.join("index.json"))
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<CacheFile>(&bytes).ok())
            .map(|file| file.portraits)
            .unwrap_or_default();
        Self {
            api_key,
            cache: Mutex::new(cache),
            cache_dir,
            last_request: Mutex::new(None),
        }
    }

    fn wait_turn(&self) {
        let mut last = self
            .last_request
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = *last {
            let elapsed = previous.elapsed();
            if elapsed < BETWEEN_REQUESTS {
                std::thread::sleep(BETWEEN_REQUESTS - elapsed);
            }
        }
        *last = Some(Instant::now());
    }

    fn save_cache(&self) {
        let Some(dir) = &self.cache_dir else {
            return;
        };
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let file = CacheFile {
            portraits: self
                .cache
                .lock()
                .map(|cache| cache.clone())
                .unwrap_or_default(),
        };
        if let Ok(bytes) = serde_json::to_vec(&file) {
            let _ = std::fs::write(dir.join("index.json"), bytes);
        }
    }

    fn cached(&self, key: &str) -> Option<CacheEntry> {
        self.cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(key).cloned())
    }

    fn remember(&self, key: String, entry: CacheEntry) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(key, entry);
        }
        self.save_cache();
    }

    fn cached_portrait(&self, entry: &CacheEntry) -> Option<ArtistPortrait> {
        let file = entry.file.as_deref()?;
        if let Some(bytes) = &entry.bytes {
            return Some(ArtistPortrait {
                bytes: bytes.clone(),
                mime: image_mime(bytes).unwrap_or("image/jpeg"),
                source: "TheAudioDB".to_owned(),
            });
        }
        let directory = self.cache_dir.as_deref()?;
        let bytes = std::fs::read(directory.join(file)).ok()?;
        Some(ArtistPortrait {
            bytes: Arc::new(bytes.clone()),
            mime: image_mime(&bytes).unwrap_or("image/jpeg"),
            source: "TheAudioDB".to_owned(),
        })
    }

    fn store_portrait(
        &self,
        key: String,
        bytes: Vec<u8>,
        mime: &'static str,
    ) -> Option<ArtistPortrait> {
        let bytes = Arc::new(bytes);
        let file = self.cache_dir.as_deref().and_then(|dir| {
            if std::fs::create_dir_all(dir).is_err() {
                return None;
            }
            let file = format!("{}.{}", stable_key(&key), extension(mime));
            std::fs::write(dir.join(&file), bytes.as_ref()).ok()?;
            Some(file)
        });
        self.remember(
            key,
            CacheEntry {
                file,
                mime: Some(mime.to_owned()),
                fetched_at_epoch_seconds: now_epoch(),
                bytes: Some(bytes.clone()),
            },
        );
        Some(ArtistPortrait {
            bytes,
            mime,
            source: "TheAudioDB".to_owned(),
        })
    }

    fn remember_miss(&self, key: String) {
        self.remember(
            key,
            CacheEntry {
                file: None,
                mime: None,
                fetched_at_epoch_seconds: now_epoch(),
                bytes: None,
            },
        );
    }

    fn fetch_portrait(&self, key: String, artist: &str) -> Option<ArtistPortrait> {
        self.wait_turn();
        let image_url = match lookup_image_url(&self.api_key, artist) {
            Ok(Some(url)) => url,
            Ok(None) => {
                self.remember_miss(key);
                return None;
            }
            Err(_) => return None,
        };
        let image = match fetch_image(&image_url) {
            Ok(image) => image,
            Err(_) => return None,
        };
        self.store_portrait(key, image.0, image.1)
    }
}

impl ArtistPortraitSource for TheAudioDbPortraits {
    fn lookup(&self, artist: &str, allow_fetch: bool) -> Option<ArtistPortrait> {
        let display = artist.trim();
        if display.is_empty() {
            return None;
        }
        let key = display.to_lowercase();
        let cached = self.cached(&key);
        if let Some(entry) = &cached {
            let ttl = if entry.file.is_some() {
                PORTRAIT_TTL
            } else {
                NOT_FOUND_TTL
            };
            let fresh = now_epoch().saturating_sub(entry.fetched_at_epoch_seconds) < ttl.as_secs();
            if entry.file.is_none() {
                if fresh || !allow_fetch {
                    return None;
                }
            } else if fresh {
                if let Some(portrait) = self.cached_portrait(entry) {
                    return Some(portrait);
                }
                // A missing cache file is not a provider miss; allow a fetch
                // instead of serving a broken entry until the TTL expires.
            } else if !allow_fetch {
                return self.cached_portrait(entry);
            }
        }
        if !allow_fetch {
            return cached
                .as_ref()
                .and_then(|entry| self.cached_portrait(entry));
        }
        self.fetch_portrait(key, display).or_else(|| {
            cached
                .as_ref()
                .and_then(|entry| self.cached_portrait(entry))
        })
    }
}

/// Last.fm-first portraits. The profile provider already owns the Last.fm key
/// and profile cache; this source only downloads and caches the image URL it
/// returns. A missing image is a normal result and falls through to TheAudioDB.
pub struct LastFmPortraits {
    cache: Mutex<HashMap<String, CacheEntry>>,
    cache_dir: Option<PathBuf>,
}

impl LastFmPortraits {
    fn new() -> Self {
        let cache_dir =
            crate::state::config_root().map(|root| root.join("Eternal").join("lastfm-portraits"));
        let cache = cache_dir
            .as_deref()
            .map(|dir| dir.join("index.json"))
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<CacheFile>(&bytes).ok())
            .map(|file| file.portraits)
            .unwrap_or_default();
        Self {
            cache: Mutex::new(cache),
            cache_dir,
        }
    }

    fn save_cache(&self) {
        let Some(dir) = &self.cache_dir else {
            return;
        };
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let file = CacheFile {
            portraits: self
                .cache
                .lock()
                .map(|cache| cache.clone())
                .unwrap_or_default(),
        };
        if let Ok(bytes) = serde_json::to_vec(&file) {
            let _ = std::fs::write(dir.join("index.json"), bytes);
        }
    }

    fn cached(&self, key: &str) -> Option<CacheEntry> {
        self.cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(key).cloned())
    }

    fn remember(&self, key: String, entry: CacheEntry) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(key, entry);
        }
        self.save_cache();
    }

    fn cached_portrait(&self, entry: &CacheEntry) -> Option<ArtistPortrait> {
        let file = entry.file.as_deref()?;
        let directory = self.cache_dir.as_deref()?;
        let bytes = std::fs::read(directory.join(file)).ok()?;
        Some(ArtistPortrait {
            bytes: Arc::new(bytes.clone()),
            mime: image_mime(&bytes).unwrap_or("image/jpeg"),
            source: "Last.fm".to_owned(),
        })
    }

    fn store(&self, key: String, bytes: Vec<u8>, mime: &'static str) -> Option<ArtistPortrait> {
        let bytes = Arc::new(bytes);
        let file = self.cache_dir.as_deref().and_then(|dir| {
            if std::fs::create_dir_all(dir).is_err() {
                return None;
            }
            let file = format!("{}.{}", stable_key(&key), extension(mime));
            std::fs::write(dir.join(&file), bytes.as_ref()).ok()?;
            Some(file)
        });
        self.remember(
            key,
            CacheEntry {
                file,
                mime: Some(mime.to_owned()),
                fetched_at_epoch_seconds: now_epoch(),
                bytes: Some(bytes.clone()),
            },
        );
        Some(ArtistPortrait {
            bytes,
            mime,
            source: "Last.fm".to_owned(),
        })
    }

    fn fetch(&self, key: String, artist: &str) -> Option<ArtistPortrait> {
        let reply = crate::lastfm::shared().lookup(artist);
        let Some(url) = reply.profile.and_then(|profile| profile.image_url) else {
            self.remember(
                key,
                CacheEntry {
                    file: None,
                    mime: None,
                    fetched_at_epoch_seconds: now_epoch(),
                    bytes: None,
                },
            );
            return None;
        };
        let (image, mime) = fetch_lastfm_image(&url)?;
        self.store(key, image, mime)
    }
}

impl ArtistPortraitSource for LastFmPortraits {
    fn lookup(&self, artist: &str, allow_fetch: bool) -> Option<ArtistPortrait> {
        let display = artist.trim();
        if display.is_empty() {
            return None;
        }
        let key = display.to_lowercase();
        let cached = self.cached(&key);
        if let Some(entry) = &cached {
            let ttl = if entry.file.is_some() {
                PORTRAIT_TTL
            } else {
                NOT_FOUND_TTL
            };
            let fresh = now_epoch().saturating_sub(entry.fetched_at_epoch_seconds) < ttl.as_secs();
            if fresh || !allow_fetch {
                return self.cached_portrait(entry);
            }
        }
        if !allow_fetch {
            return cached
                .as_ref()
                .and_then(|entry| self.cached_portrait(entry));
        }
        self.fetch(key, display).or_else(|| {
            cached
                .as_ref()
                .and_then(|entry| self.cached_portrait(entry))
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LocalPortraitEntry {
    file: String,
    #[serde(default)]
    mime: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LocalPortraitFile {
    #[serde(default)]
    revision: u64,
    portraits: HashMap<String, LocalPortraitEntry>,
}

/// Explicit local portraits win over provider imagery. This is the host-side
/// home for images the owner has chosen, so every paired client sees one
/// consistent artist face rather than each phone keeping a private override.
struct LocalPortraitOverrides {
    dir: Option<PathBuf>,
    entries: Mutex<HashMap<String, LocalPortraitEntry>>,
    revision: AtomicU64,
}

impl LocalPortraitOverrides {
    fn new() -> Self {
        let dir = crate::state::config_root()
            .map(|root| root.join("Eternal").join("artist-portrait-overrides"));
        let stored = dir
            .as_deref()
            .map(|dir| dir.join("index.json"))
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<LocalPortraitFile>(&bytes).ok());
        let (entries, revision) = stored
            .map(|file| (file.portraits, file.revision))
            .unwrap_or_default();
        Self {
            dir,
            entries: Mutex::new(entries),
            revision: AtomicU64::new(revision),
        }
    }

    fn lookup(&self, artist: &str) -> Option<ArtistPortrait> {
        let entry = self
            .entries
            .lock()
            .ok()?
            .get(&artist.trim().to_lowercase())
            .cloned()?;
        let directory = self.dir.as_deref()?;
        let bytes = std::fs::read(directory.join(&entry.file)).ok()?;
        let bytes = Arc::new(bytes);
        let mime = match entry.mime.as_deref() {
            Some("image/png") => "image/png",
            Some("image/webp") => "image/webp",
            Some("image/gif") => "image/gif",
            _ => image_mime(&bytes).unwrap_or("image/jpeg"),
        };
        Some(ArtistPortrait {
            bytes,
            mime,
            source: "Local override".to_owned(),
        })
    }

    fn store(&self, artist: &str, bytes: &[u8]) -> Result<(), String> {
        let key = artist.trim().to_lowercase();
        if key.is_empty() || key.chars().count() > 256 {
            return Err("the artist name is empty or too long".to_owned());
        }
        let mime = image_mime(bytes).ok_or("the artist portrait is not a supported image")?;
        let directory = self
            .dir
            .as_deref()
            .ok_or("No configuration directory is available")?;
        std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        let file = format!("{}.{}", stable_key(&key), extension(mime));
        let path = directory.join(&file);
        let temporary = path.with_extension(format!("{}.tmp", extension(mime)));
        std::fs::write(&temporary, bytes).map_err(|error| error.to_string())?;
        std::fs::rename(&temporary, &path).map_err(|error| error.to_string())?;

        let index_path = directory.join("index.json");
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| "portrait index is poisoned")?;
        let mut updated = entries.clone();
        let previous = updated.insert(
            key,
            LocalPortraitEntry {
                file,
                mime: Some(mime.to_owned()),
            },
        );
        let next_revision = self.revision.load(Ordering::SeqCst).saturating_add(1);
        let encoded = serde_json::to_vec_pretty(&LocalPortraitFile {
            revision: next_revision,
            portraits: updated.clone(),
        })
        .map_err(|error| error.to_string())?;
        let index_temporary = directory.join("index.json.tmp");
        std::fs::write(&index_temporary, encoded).map_err(|error| error.to_string())?;
        std::fs::rename(&index_temporary, &index_path).map_err(|error| error.to_string())?;
        if let Some(previous) = previous {
            if previous.file
                != path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
            {
                let _ = std::fs::remove_file(directory.join(previous.file));
            }
        }
        *entries = updated;
        self.revision.store(next_revision, Ordering::SeqCst);
        Ok(())
    }
}

impl ArtistPortraitWriter for LocalPortraitOverrides {
    fn store(&self, artist: &str, bytes: &[u8]) -> Result<(), String> {
        LocalPortraitOverrides::store(self, artist, bytes)
    }
}

fn shared_local_overrides() -> Arc<LocalPortraitOverrides> {
    static LOCAL_OVERRIDES: OnceLock<Arc<LocalPortraitOverrides>> = OnceLock::new();
    LOCAL_OVERRIDES
        .get_or_init(|| Arc::new(LocalPortraitOverrides::new()))
        .clone()
}

/// The host's persistent destination for portraits chosen on a paired client.
pub fn shared_local_portrait_writer() -> Arc<dyn ArtistPortraitWriter> {
    shared_local_overrides()
}

/// Monotonic revision of explicit local portraits, persisted with the index.
/// The desktop uses it to refresh cached portraits and clients use the catalog
/// artwork revision to invalidate their portrait caches after an upload.
pub fn shared_local_portrait_revision() -> u64 {
    shared_local_overrides().revision.load(Ordering::SeqCst)
}

/// The product priority: explicit local override, TheAudioDB's square 700 px
/// image, then Last.fm.
pub struct AudioDbFirstPortraits {
    local: Arc<LocalPortraitOverrides>,
    audio_db: Arc<TheAudioDbPortraits>,
    lastfm: Arc<LastFmPortraits>,
}

impl ArtistPortraitSource for AudioDbFirstPortraits {
    fn lookup(&self, artist: &str, allow_fetch: bool) -> Option<ArtistPortrait> {
        self.local
            .lookup(artist)
            .or_else(|| self.audio_db.lookup(artist, allow_fetch))
            .or_else(|| self.lastfm.lookup(artist, allow_fetch))
    }
}

pub fn shared_audio_db_first() -> Arc<dyn ArtistPortraitSource> {
    static PORTRAITS: OnceLock<Arc<AudioDbFirstPortraits>> = OnceLock::new();
    PORTRAITS
        .get_or_init(|| {
            Arc::new(AudioDbFirstPortraits {
                local: shared_local_overrides(),
                audio_db: shared(),
                lastfm: Arc::new(LastFmPortraits::new()),
            })
        })
        .clone()
}

/// Wide artist artwork. It has its own cache because a 16:9 backdrop and a
/// square portrait are not interchangeable.
pub struct TheAudioDbBackdrops {
    api_key: String,
    cache: Mutex<HashMap<String, CacheEntry>>,
    cache_dir: Option<PathBuf>,
    last_request: Mutex<Option<Instant>>,
}

impl TheAudioDbBackdrops {
    fn new() -> Self {
        let api_key = configured_api_key();
        let cache_dir =
            crate::state::config_root().map(|root| root.join("Eternal").join("artist-backdrops"));
        let cache = cache_dir
            .as_deref()
            .map(|dir| dir.join("index.json"))
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<CacheFile>(&bytes).ok())
            .map(|file| file.portraits)
            .unwrap_or_default();
        Self {
            api_key,
            cache: Mutex::new(cache),
            cache_dir,
            last_request: Mutex::new(None),
        }
    }

    fn wait_turn(&self) {
        let mut last = self
            .last_request
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = *last {
            let elapsed = previous.elapsed();
            if elapsed < BETWEEN_REQUESTS {
                std::thread::sleep(BETWEEN_REQUESTS - elapsed);
            }
        }
        *last = Some(Instant::now());
    }

    fn save_cache(&self) {
        let Some(dir) = &self.cache_dir else {
            return;
        };
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let file = CacheFile {
            portraits: self
                .cache
                .lock()
                .map(|cache| cache.clone())
                .unwrap_or_default(),
        };
        if let Ok(bytes) = serde_json::to_vec(&file) {
            let _ = std::fs::write(dir.join("index.json"), bytes);
        }
    }

    fn cached(&self, key: &str) -> Option<CacheEntry> {
        self.cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(key).cloned())
    }

    fn remember(&self, key: String, entry: CacheEntry) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(key, entry);
        }
        self.save_cache();
    }

    fn cached_backdrop(&self, entry: &CacheEntry) -> Option<ArtistBackdrop> {
        let file = entry.file.as_deref()?;
        let directory = self.cache_dir.as_deref()?;
        let bytes = std::fs::read(directory.join(file)).ok()?;
        Some(ArtistBackdrop {
            bytes: Arc::new(bytes.clone()),
            mime: image_mime(&bytes).unwrap_or("image/jpeg"),
            source: "TheAudioDB".to_owned(),
        })
    }

    fn fetch(&self, key: String, artist: &str) -> Option<ArtistBackdrop> {
        self.wait_turn();
        let url = lookup_backdrop_url(&self.api_key, artist).ok().flatten()?;
        let (bytes, mime) = fetch_image(&url).ok()?;
        let bytes = Arc::new(bytes);
        let file = self.cache_dir.as_deref().and_then(|dir| {
            if std::fs::create_dir_all(dir).is_err() {
                return None;
            }
            let file = format!("{}.{}", stable_key(&key), extension(mime));
            std::fs::write(dir.join(&file), bytes.as_ref()).ok()?;
            Some(file)
        });
        self.remember(
            key,
            CacheEntry {
                file,
                mime: Some(mime.to_owned()),
                fetched_at_epoch_seconds: now_epoch(),
                bytes: Some(bytes.clone()),
            },
        );
        Some(ArtistBackdrop {
            bytes,
            mime,
            source: "TheAudioDB".to_owned(),
        })
    }
}

impl ArtistBackdropSource for TheAudioDbBackdrops {
    fn lookup(&self, artist: &str, allow_fetch: bool) -> Option<ArtistBackdrop> {
        let display = artist.trim();
        if display.is_empty() {
            return None;
        }
        let key = display.to_lowercase();
        let cached = self.cached(&key);
        if let Some(entry) = &cached {
            let ttl = if entry.file.is_some() {
                PORTRAIT_TTL
            } else {
                NOT_FOUND_TTL
            };
            let fresh = now_epoch().saturating_sub(entry.fetched_at_epoch_seconds) < ttl.as_secs();
            if fresh || !allow_fetch {
                return self.cached_backdrop(entry);
            }
        }
        if !allow_fetch {
            return cached
                .as_ref()
                .and_then(|entry| self.cached_backdrop(entry));
        }
        self.fetch(key, display).or_else(|| {
            cached
                .as_ref()
                .and_then(|entry| self.cached_backdrop(entry))
        })
    }
}

pub fn shared_backdrops() -> Arc<dyn ArtistBackdropSource> {
    static BACKDROPS: OnceLock<Arc<TheAudioDbBackdrops>> = OnceLock::new();
    BACKDROPS
        .get_or_init(|| Arc::new(TheAudioDbBackdrops::new()))
        .clone()
}

fn fetch_lastfm_image(image_url: &str) -> Option<(Vec<u8>, &'static str)> {
    let (host, path) = lastfm_parts(image_url)?;
    let response =
        eternal_windows::http::get(host, &path, &[("User-Agent", USER_AGENT)], IMAGE_LIMIT).ok()?;
    if !response.is_success() || response.body.is_empty() {
        return None;
    }
    let mime = image_mime(&response.body)?;
    Some((response.body, mime))
}

fn lastfm_parts(url: &str) -> Option<(&str, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    if host.is_empty() || path.is_empty() {
        return None;
    }
    let allowed = host == "lastfm.freetls.fastly.net"
        || host.ends_with(".lastfm.fm")
        || host.ends_with(".lastfm-img.akamaized.net");
    if !allowed {
        return None;
    }
    Some((host, format!("/{path}")))
}

/// The process-wide provider. The cache and pacing survive catalog refreshes
/// and Start/Stop sharing cycles within one desktop launch.
pub fn shared() -> Arc<TheAudioDbPortraits> {
    static PORTRAITS: OnceLock<Arc<TheAudioDbPortraits>> = OnceLock::new();
    PORTRAITS
        .get_or_init(|| Arc::new(TheAudioDbPortraits::new()))
        .clone()
}

fn lookup_image_url(api_key: &str, artist: &str) -> Result<Option<String>, String> {
    if api_key.trim().is_empty() {
        return Ok(None);
    }
    let path = format!(
        "/api/v1/json/{}/search.php?s={}",
        encode(api_key),
        encode(artist)
    );
    let response = eternal_windows::http::get(
        API_HOST,
        &path,
        &[("User-Agent", USER_AGENT)],
        eternal_windows::http::DEFAULT_LIMIT,
    )
    .map_err(|error| error.to_string())?;
    if !response.is_success() {
        return Err(format!("TheAudioDB answered with HTTP {}", response.status));
    }
    let root: serde_json::Value =
        serde_json::from_slice(&response.body).map_err(|error| error.to_string())?;
    let Some(artists) = root.get("artists").and_then(serde_json::Value::as_array) else {
        return Ok(None);
    };
    let chosen = artists
        .iter()
        .find(|entry| {
            entry
                .get("strArtist")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|name| name.eq_ignore_ascii_case(artist))
        })
        .or_else(|| artists.first());
    let Some(entry) = chosen else {
        return Ok(None);
    };
    // Only square artwork belongs in the portrait slot. WideThumb is reserved
    // for the backdrop source below.
    let url = ["strArtistThumb", "strArtistCutout"]
        .iter()
        .find_map(|field| {
            entry
                .get(field)
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|url| !url.is_empty())
        });
    Ok(url.map(str::to_owned))
}

fn lookup_backdrop_url(api_key: &str, artist: &str) -> Result<Option<String>, String> {
    if api_key.trim().is_empty() {
        return Ok(None);
    }
    let path = format!(
        "/api/v1/json/{}/search.php?s={}",
        encode(api_key),
        encode(artist)
    );
    let response = eternal_windows::http::get(
        API_HOST,
        &path,
        &[("User-Agent", USER_AGENT)],
        eternal_windows::http::DEFAULT_LIMIT,
    )
    .map_err(|error| error.to_string())?;
    if !response.is_success() {
        return Err(format!("TheAudioDB answered with HTTP {}", response.status));
    }
    let root: serde_json::Value =
        serde_json::from_slice(&response.body).map_err(|error| error.to_string())?;
    let Some(artists) = root.get("artists").and_then(serde_json::Value::as_array) else {
        return Ok(None);
    };
    let chosen = artists
        .iter()
        .find(|entry| {
            entry
                .get("strArtist")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|name| name.eq_ignore_ascii_case(artist))
        })
        .or_else(|| artists.first());
    let Some(entry) = chosen else {
        return Ok(None);
    };
    let url = [
        "strArtistFanart",
        "strArtistFanart2",
        "strArtistFanart3",
        "strArtistFanart4",
        "strArtistWideThumb",
    ]
    .iter()
    .find_map(|field| {
        entry
            .get(field)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
    });
    Ok(url.map(str::to_owned))
}

fn fetch_image(image_url: &str) -> Result<(Vec<u8>, &'static str), String> {
    let (host, path) =
        https_parts(image_url).ok_or("TheAudioDB returned an unsupported image URL")?;
    let response =
        eternal_windows::http::get(host, &path, &[("User-Agent", USER_AGENT)], IMAGE_LIMIT)
            .map_err(|error| error.to_string())?;
    if !response.is_success() {
        return Err(format!(
            "TheAudioDB image answered with HTTP {}",
            response.status
        ));
    }
    if response.body.is_empty() {
        return Err("TheAudioDB returned an empty image".to_owned());
    }
    let mime =
        image_mime(&response.body).ok_or("TheAudioDB returned an unsupported image format")?;
    Ok((response.body, mime))
}

fn https_parts(url: &str) -> Option<(&str, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    if host.is_empty() || path.is_empty() {
        return None;
    }
    if host != "theaudiodb.com" && !host.ends_with(".theaudiodb.com") {
        return None;
    }
    Some((host, format!("/{path}")))
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

fn extension(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    }
}

fn stable_key(value: &str) -> String {
    // FNV-1a is stable across runs and platforms; this is a cache key, not a
    // security boundary.
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            encoded.push_str(&format!("{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_urls_are_limited_to_the_audio_db() {
        assert_eq!(
            https_parts("https://r2.theaudiodb.com/images/media/artist/thumb/a.jpg"),
            Some((
                "r2.theaudiodb.com",
                "/images/media/artist/thumb/a.jpg".to_owned()
            ))
        );
        assert_eq!(
            https_parts("https://theaudiodb.com.evil.example/a.jpg"),
            None
        );
        assert_eq!(https_parts("http://r2.theaudiodb.com/a.jpg"), None);
    }

    #[test]
    fn lastfm_image_urls_are_limited_to_lastfm_hosts() {
        assert_eq!(
            lastfm_parts("https://lastfm.freetls.fastly.net/i/u/300x300/a.jpg"),
            Some(("lastfm.freetls.fastly.net", "/i/u/300x300/a.jpg".to_owned()))
        );
        assert_eq!(
            lastfm_parts("https://lastfm.freetls.fastly.net.evil/a.jpg"),
            None
        );
        assert_eq!(lastfm_parts("http://lastfm.freetls.fastly.net/a.jpg"), None);
    }

    #[test]
    fn a_local_override_wins_over_provider_imagery() {
        let root = std::env::temp_dir().join(format!(
            "eternal-local-portrait-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("dlb.jpg"), b"local portrait bytes").unwrap();
        let overrides = LocalPortraitOverrides {
            dir: Some(root.clone()),
            entries: Mutex::new(HashMap::from([(
                "dlb".to_owned(),
                LocalPortraitEntry {
                    file: "dlb.jpg".to_owned(),
                    mime: Some("image/jpeg".to_owned()),
                },
            )])),
            revision: AtomicU64::new(0),
        };
        let portrait = overrides.lookup("DLB").expect("local portrait");
        assert_eq!(portrait.source, "Local override");
        assert_eq!(portrait.mime, "image/jpeg");
        assert_eq!(portrait.bytes.as_slice(), b"local portrait bytes");
        assert!(overrides.lookup("missing").is_none());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_stored_local_override_is_served_and_persists_to_the_index() {
        let root = std::env::temp_dir().join(format!(
            "eternal-local-portrait-store-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let overrides = LocalPortraitOverrides {
            dir: Some(root.clone()),
            entries: Mutex::new(HashMap::new()),
            revision: AtomicU64::new(0),
        };
        let bytes = [0xFF, 0xD8, 0xFF, 0x10];
        overrides.store("New Artist", &bytes).unwrap();
        let portrait = overrides.lookup("new artist").expect("stored portrait");
        assert_eq!(portrait.mime, "image/jpeg");
        assert_eq!(portrait.bytes.as_slice(), bytes);
        let index: LocalPortraitFile =
            serde_json::from_slice(&std::fs::read(root.join("index.json")).unwrap()).unwrap();
        assert_eq!(index.portraits.len(), 1);
        assert!(root
            .join(index.portraits["new artist"].file.as_str())
            .is_file());
        assert!(overrides.store("New Artist", b"not an image").is_err());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn portrait_format_is_detected_from_bytes() {
        assert_eq!(image_mime(&[0xFF, 0xD8, 0xFF, 0x00]), Some("image/jpeg"));
        assert_eq!(image_mime(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_mime(b"RIFF1234WEBPrest"), Some("image/webp"));
        assert_eq!(image_mime(b"not an image"), None);
    }

    #[test]
    fn stable_cache_names_do_not_depend_on_process_randomness() {
        assert_eq!(stable_key("kraftwerk"), stable_key("kraftwerk"));
        assert_ne!(stable_key("kraftwerk"), stable_key("neu!"));
    }

    /// Live provider check; run explicitly with
    /// `cargo test -p eternal-app live_theaudiodb -- --ignored`.
    #[test]
    #[ignore]
    fn live_theaudiodb_returns_a_real_portrait() {
        let provider = TheAudioDbPortraits::new();
        let portrait = provider
            .lookup("Kraftwerk", true)
            .expect("TheAudioDB should have a Kraftwerk portrait");
        assert!(!portrait.bytes.is_empty());
        assert!(matches!(
            portrait.mime,
            "image/jpeg" | "image/png" | "image/webp"
        ));
    }
}
