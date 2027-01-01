//! Local-network sync host for the Eternal Android client.
//!
//! The host is deliberately small and read-only: a pairing code, per-device
//! bearer tokens, a catalog snapshot, range streaming and full downloads. It
//! does not own playback, write the library or call any external service.
//!
//! The first slice serves a folder (useful for device testing). The desktop
//! application can build the same `SyncLibrary` from its open library later.

mod tls;

pub use tls::{default_config_dir, default_tls_dir, SyncTls};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::File,
    io::{Read, Seek, SeekFrom},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, RwLock,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

pub const SERVICE: &str = "eternal-sync";
pub const PROTOCOL: u32 = 2;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DISCOVERY_PORT: u16 = 47832;

/// Upper bound for simultaneous long-lived media requests. Control requests
/// stay on their own worker; this cap only limits streams, downloads, artwork
/// and provider-backed image requests.
const MAX_MEDIA_HANDLERS: usize = 16;
const MAX_DIAGNOSTICS: usize = 256;
const MAX_PAIR_BODY: usize = 16 * 1024;
const MAX_CONTROL_BODY: usize = 64 * 1024;
const MAX_PLAYLIST_BODY: usize = 1024 * 1024;
const MAX_ARTIST_PORTRAIT_BODY: usize = 24 * 1024 * 1024;
#[cfg(feature = "dev-host-updates")]
const MAX_APK_BYTES: u64 = 256 * 1024 * 1024;
const LRCLIB_DEFAULT_BASE_URL: &str = "https://lrclib.net";
const LRCLIB_USER_AGENT: &str =
    "Eternal/0.1.31 (https://github.com/LeakTechnologies/Eternal-Music)";
const LRCLIB_MAX_BYTES: u64 = 512 * 1024;
const LRCLIB_TIMEOUT_SECS: u64 = 8;

/// One track as the phone sees it. `id` is opaque and stable for the host's
/// library; it is not a file path or a runtime `TrackId`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub display_artist: String,
    #[serde(default)]
    pub artist_credits: eternal_core::artist_credits::ArtistCredits,
    pub album: String,
    pub album_artist: String,
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    /// ISO release date (full date required for New Release freshness).
    #[serde(default)]
    pub release_date: Option<String>,
    /// ISO timestamp when the track entered the library; drives the timed NEW
    /// badge and New & Popular highlight.
    #[serde(default)]
    pub date_added: Option<String>,
    /// `None` means unknown; Android must not present unknown as clean.
    #[serde(default)]
    pub explicit: Option<bool>,
    #[serde(default)]
    pub display_album_artist: String,
    /// Structured album-artist credits. Joint comma-separated album artists
    /// are reconciled against performer credits so every co-owner is explicit.
    #[serde(default)]
    pub album_artist_credits: eternal_core::artist_credits::ArtistCredits,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration_ms: Option<u64>,
    pub size_bytes: u64,
    pub format: String,
    pub bit_depth: Option<u16>,
    pub sample_rate_hz: Option<u32>,
    pub bit_rate_kbps: Option<u32>,
    pub channels: Option<u16>,
    #[serde(default)]
    pub play_count: Option<u32>,
    /// iTunes rating scale, 0-100.
    #[serde(default)]
    pub rating: Option<u8>,
    /// Album-level rating shared by the release, 0-100, when the host has one.
    #[serde(default)]
    pub album_rating: Option<u8>,
    /// Unix epoch milliseconds of the last rating edit. Older clients omit it.
    #[serde(default)]
    pub rating_updated_at: Option<u64>,
    #[serde(default)]
    pub composer: Option<String>,
    /// Optional display aliases (translation, romanization, alternate script).
    #[serde(default)]
    pub alternate_titles: Vec<eternal_core::TitleAlias>,
}

/// A playlist as a client sees it. Membership is an ordered list of catalog
/// track ids; the host preserves the library's explicit or cached order.
#[derive(Debug, Deserialize)]
struct PlayRequest {
    track_id: String,
    #[serde(default)]
    event_id: Option<String>,
    #[serde(default)]
    playback_session_id: Option<String>,
    #[serde(default)]
    played_at: Option<u64>,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    library_id: Option<String>,
    #[serde(default)]
    platform: Option<String>,
    #[serde(default)]
    local_offset_minutes: Option<i32>,
    #[serde(default)]
    audible_ms: Option<u64>,
    #[serde(default)]
    duration_ms: Option<u64>,
    #[serde(default)]
    source_detail: Option<String>,
    #[serde(default)]
    app_version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PlaybackStartRequest {
    session_id: String,
    track_id: String,
    #[serde(default)]
    played_at: Option<u64>,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    library_id: Option<String>,
    #[serde(default)]
    platform: Option<String>,
    #[serde(default)]
    local_offset_minutes: Option<i32>,
    #[serde(default)]
    duration_ms: Option<u64>,
    #[serde(default)]
    source_detail: Option<String>,
    #[serde(default)]
    app_version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PlaybackHeartbeatRequest {
    session_id: String,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    position_ms: Option<u64>,
    #[serde(default)]
    audible_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct PlaybackEndRequest {
    session_id: String,
    #[serde(default)]
    ended_at: Option<u64>,
    #[serde(default)]
    position_ms: Option<u64>,
    #[serde(default)]
    audible_ms: Option<u64>,
    #[serde(default)]
    end_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MixNextRequest {
    #[serde(default)]
    seed_track_ids: Vec<String>,
    #[serde(default)]
    exclude_track_ids: Vec<String>,
    #[serde(default)]
    count: usize,
    #[serde(default)]
    exclude_explicit: bool,
    #[serde(default)]
    seed: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DeviceDownloads {
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    subscriptions: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct DeviceDownloadsRequest {
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    subscriptions: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RatingRequest {
    track_id: String,
    rating: Option<u8>,
    #[serde(default)]
    updated_at: Option<u64>,
    #[serde(default)]
    device_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreatePlaylistRequest {
    name: String,
    #[serde(default)]
    track_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PlaylistTracksRequest {
    #[serde(default)]
    track_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPlaylist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub track_ids: Vec<String>,
    #[serde(default)]
    pub smart: bool,
    /// Eternal-native pin/favourite; clients surface pinned playlists first.
    #[serde(default)]
    pub pinned: bool,
    /// Optional artwork source for a future playlist cover editor.
    #[serde(default)]
    pub cover_track_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
}

/// Offline library counts reported by one paired client.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DeviceDownloadSummary {
    pub downloads: usize,
    pub subscriptions: usize,
}

/// A listener that was requested but could not be started.
///
/// The error is kept beside the running server rather than replacing it: a
/// requested LAN listener may fail while an already available Tailscale
/// listener continues to serve. Nothing that failed here is advertised.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListenerFailure {
    pub bind: String,
    pub reason: String,
}

/// One bounded, structured network diagnostic record.
///
/// Paths are stored without their query string, and authorization values are
/// never recorded. The same request id can be sent by the client in
/// `X-Eternal-Request-Id` so a client log and the server record can be matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NetworkDiagnostic {
    pub at_ms: u64,
    pub request_id: String,
    pub listener: String,
    pub remote: String,
    pub method: String,
    pub path: String,
    pub status: Option<u16>,
    pub stage: String,
    pub detail: String,
}

#[derive(Default)]
struct NetworkDiagnostics {
    entries: VecDeque<NetworkDiagnostic>,
}

impl NetworkDiagnostics {
    fn record(&mut self, mut entry: NetworkDiagnostic) {
        entry.request_id = sanitized_request_id(&entry.request_id);
        if entry.path.len() > 256 {
            entry.path.truncate(256);
        }
        if entry.detail.len() > 512 {
            entry.detail.truncate(512);
        }
        self.entries.push_back(entry);
        while self.entries.len() > MAX_DIAGNOSTICS {
            self.entries.pop_front();
        }
    }

    fn snapshot(&self) -> Vec<NetworkDiagnostic> {
        self.entries.iter().cloned().collect()
    }
}

fn sanitized_request_id(value: &str) -> String {
    let trimmed = value.trim();
    if !trimmed.is_empty()
        && trimmed.len() <= 64
        && trimmed
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
    {
        trimmed.to_owned()
    } else {
        random_token().unwrap_or_else(|_| "request".to_owned())
    }
}

fn diagnostic_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    pub service: String,
    pub protocol: u32,
    pub version: String,
    pub revision: u64,
    pub library: String,
    #[serde(default)]
    pub computer: String,
    pub tracks: Vec<CatalogTrack>,
    #[serde(default)]
    pub playlists: Vec<CatalogPlaylist>,
    /// Advances only when artwork sources change; ordinary library edits keep
    /// clients' image caches valid.
    #[serde(default)]
    pub artwork_revision: u64,
}

/// Provider-neutral artist information cached by the host.
///
/// This is deliberately separate from library metadata: a profile never
/// rewrites a track, album or artist tag. `fetched_at_epoch_seconds` is the
/// time the provider answer was obtained, not the time it was displayed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ArtistProfile {
    pub provider: String,
    pub name: String,
    pub url: String,
    pub bio: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub similar: Vec<String>,
    #[serde(default)]
    pub events: Vec<ArtistEvent>,
    #[serde(default)]
    pub image_url: Option<String>,
    pub fetched_at_epoch_seconds: u64,
}

/// One provider-supplied upcoming concert. The client renders this only when
/// the provider actually returned an event; an empty list is not a placeholder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ArtistEvent {
    pub title: String,
    pub venue: String,
    pub city: String,
    pub country: String,
    pub date: String,
    pub url: String,
}

/// The host's answer to a profile request. `status` is one of `found`,
/// `not_found`, `disabled` or `unavailable`; the client must not infer a
/// successful profile from an empty `profile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ArtistProfileReply {
    pub status: String,
    pub profile: Option<ArtistProfile>,
    pub message: String,
    pub attribution: String,
    #[serde(default)]
    pub stale: bool,
}

/// A host-owned source for artist information. Implementations own caching,
/// rate limiting and credentials; the sync server only serves their answers.
pub trait ArtistProfileSource: Send + Sync {
    fn lookup(&self, artist: &str) -> ArtistProfileReply;
}

/// Cross-device qualified listen counts per catalog entry inside a trailing
/// day window. The host implementation reads the private listening store.
pub trait RecentListeningSource: Send + Sync {
    fn recent_entry_plays(&self, days: u32) -> Vec<(String, u64)>;
}

/// Provider-neutral portrait bytes. The host resolves the provider URL and
/// caches the image, so a paired client never needs the provider key or CDN.
#[derive(Debug, Clone)]
pub struct ArtistPortrait {
    pub bytes: Arc<Vec<u8>>,
    pub mime: &'static str,
    /// Provider that supplied the bytes, for attribution in the host response.
    pub source: String,
}

/// A host-owned portrait source. `allow_fetch` is false for browsing requests:
/// they may use a cached portrait but must not trigger a provider lookup for
/// every visible artist card.
pub trait ArtistPortraitSource: Send + Sync {
    fn lookup(&self, artist: &str, allow_fetch: bool) -> Option<ArtistPortrait>;
}

/// Host-owned destination for an explicit artist portrait chosen on a paired
/// client. The host validates and persists the bytes; the client never gets a
/// filesystem path or a provider credential.
pub trait ArtistPortraitWriter: Send + Sync {
    fn store(&self, artist: &str, bytes: &[u8]) -> Result<(), String>;
}

/// A wide artist image for the artist-profile backdrop. It is deliberately
/// separate from the square portrait so callers cannot stretch one into the
/// other.
#[derive(Debug, Clone)]
pub struct ArtistBackdrop {
    pub bytes: Arc<Vec<u8>>,
    pub mime: &'static str,
    pub source: String,
}

pub trait ArtistBackdropSource: Send + Sync {
    fn lookup(&self, artist: &str, allow_fetch: bool) -> Option<ArtistBackdrop>;
}

/// A completed client-side play event, already mapped to the host library when
/// the catalog id belongs to an embedded desktop library.
#[derive(Debug, Clone)]
pub struct PlayEvent {
    pub catalog_id: String,
    pub track_id: Option<eternal_core::TrackId>,
    /// Client-generated identity kept across retries. `None` for older clients,
    /// which always count as a fresh listen.
    pub event_id: Option<String>,
    /// Optional live session that preceded this completed play.
    pub playback_session_id: Option<String>,
    /// Validated client occurrence time in Unix epoch milliseconds.
    pub played_at: Option<u64>,
    pub device_id: Option<String>,
    /// Host catalog library identity this event was accepted for.
    pub library_id: String,
    pub platform: Option<String>,
    pub local_offset_minutes: Option<i32>,
    pub audible_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub source_detail: Option<String>,
    pub app_version: Option<String>,
}

pub trait PlayRecorder: Send + Sync {
    fn record(&self, event: PlayEvent);
}

/// One authenticated paired device's current live playback. Presence is
/// intentionally separate from canonical `listen_events`: a track must still
/// reach the completion threshold to count as a play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LivePlaybackSession {
    pub session_id: String,
    pub device_id: Option<String>,
    pub device_name: String,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub library_id: String,
    pub platform: String,
    pub state: String,
    pub position_ms: u64,
    pub audible_ms: u64,
    pub duration_ms: Option<u64>,
    pub started_at_ms: Option<u64>,
    pub updated_at_ms: u64,
    pub local_offset_minutes: Option<i32>,
    pub source_detail: Option<String>,
    pub app_version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlaybackSessionStart {
    pub session_id: String,
    pub catalog_id: String,
    pub track_id: Option<eternal_core::TrackId>,
    pub device_id: Option<String>,
    pub device_name: String,
    pub started_at_ms: Option<u64>,
    pub platform: Option<String>,
    pub local_offset_minutes: Option<i32>,
    pub source_detail: Option<String>,
    pub app_version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlaybackSessionEnd {
    pub session_id: String,
    pub catalog_id: Option<String>,
    pub track_id: Option<eternal_core::TrackId>,
    pub device_id: Option<String>,
    pub device_name: String,
    pub ended_at_ms: Option<u64>,
    pub position_ms: Option<u64>,
    pub audible_ms: Option<u64>,
    pub end_reason: String,
}

#[derive(Debug, Clone)]
pub enum PlaybackSessionEvent {
    Started(PlaybackSessionStart),
    Ended(PlaybackSessionEnd),
}

/// Receives paired live-session lifecycle events on the host. Persistence is
/// owned by the desktop, exactly like completed plays.
pub trait PlaybackSessionRecorder: Send + Sync {
    fn record(&self, event: PlaybackSessionEvent);
}

struct LivePlaybackEntry {
    owner_hash: String,
    session: LivePlaybackSession,
    track_id: Option<eternal_core::TrackId>,
    catalog_id: String,
    last_seen: Instant,
    last_seen_ms: u64,
}

const LIVE_PLAYBACK_TTL: Duration = Duration::from_secs(35);

fn playback_presence_key(owner_hash: &str, session_id: &str) -> String {
    format!("{owner_hash}\0{session_id}")
}

fn playback_end_event(
    entry: LivePlaybackEntry,
    ended_at_ms: u64,
    end_reason: &str,
) -> PlaybackSessionEvent {
    PlaybackSessionEvent::Ended(PlaybackSessionEnd {
        session_id: entry.session.session_id,
        catalog_id: Some(entry.catalog_id),
        track_id: entry.track_id,
        device_id: entry.session.device_id,
        device_name: entry.session.device_name,
        ended_at_ms: Some(ended_at_ms),
        position_ms: Some(entry.session.position_ms),
        audible_ms: Some(entry.session.audible_ms),
        end_reason: end_reason.to_owned(),
    })
}

/// A rating change from a paired client, applied to the host library on the UI
/// thread so the library file, smart playlists and catalog move together.
#[derive(Debug, Clone)]
pub struct RatingEvent {
    pub catalog_id: String,
    pub track_id: Option<eternal_core::TrackId>,
    pub rating: Option<u8>,
    /// Effective event timestamp in Unix epoch milliseconds.
    pub updated_at: u64,
    pub device_id: Option<String>,
}

pub trait RatingWriter: Send + Sync {
    fn set_rating(&self, event: RatingEvent);
}

/// A playlist write from a paired client, applied to the host library on the
/// desktop UI thread. The sync host validates catalog identities; the desktop
/// remains the owner of names, ordering and XML persistence.
#[derive(Debug, Clone)]
pub enum PlaylistChange {
    Create {
        name: String,
        tracks: Vec<eternal_core::TrackId>,
    },
    AddTracks {
        playlist: eternal_core::PlaylistId,
        tracks: Vec<eternal_core::TrackId>,
    },
    RemoveTracks {
        playlist: eternal_core::PlaylistId,
        tracks: Vec<eternal_core::TrackId>,
    },
}

pub trait PlaylistWriter: Send + Sync {
    fn apply(&self, change: PlaylistChange);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LyricsReply {
    /// `found`, `instrumental`, `not_found` or `unavailable`.
    pub status: String,
    #[serde(default)]
    pub document: Option<eternal_core::lyrics::LyricsDocument>,
    /// Present when the provider asked the client to wait before retrying.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackCredit {
    pub role: String,
    pub name: String,
    #[serde(default)]
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackCreditsReply {
    /// `found`, `not_found` or `unavailable`.
    pub status: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub recording_id: Option<String>,
    #[serde(default)]
    pub release_id: Option<String>,
    #[serde(default)]
    pub release_title: String,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub country: String,
    /// Human-readable form of `country`, when the code is known.
    #[serde(default)]
    pub country_name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub barcode: String,
    #[serde(default)]
    pub release_type: String,
    #[serde(default)]
    pub performers: Vec<String>,
    #[serde(default)]
    pub credits: Vec<TrackCredit>,
    #[serde(default)]
    pub attribution: String,
}

#[derive(Debug, Clone)]
struct Source {
    path: PathBuf,
    size: u64,
    mime: String,
    /// A folder cover, when the scan found one.
    artwork: Option<PathBuf>,
    /// The album's chosen cover. This is separate from a per-file embedded
    /// picture so every track in an album can share one cover.
    album_artwork: Option<PathBuf>,
    track_id: Option<eternal_core::TrackId>,
}

/// A catalog plus the host-local sources behind its ids.
pub struct SyncLibrary {
    catalog: Catalog,
    sources: HashMap<String, Source>,
    playlist_sources: HashMap<String, eternal_core::PlaylistId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncCatalogCache {
    #[serde(default = "catalog_cache_version")]
    pub version: u32,
    #[serde(default)]
    pub entries: HashMap<String, SyncCatalogCacheEntry>,
}

impl Default for SyncCatalogCache {
    fn default() -> Self {
        Self {
            version: catalog_cache_version(),
            entries: HashMap::new(),
        }
    }
}

fn catalog_cache_version() -> u32 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncCatalogCacheEntry {
    pub size: u64,
    #[serde(default)]
    pub modified_ms: Option<u64>,
    #[serde(default)]
    pub bit_depth: Option<u16>,
    #[serde(default)]
    pub sample_rate_hz: Option<u32>,
    #[serde(default)]
    pub channels: Option<u16>,
}

impl SyncLibrary {
    /// Build a catalog from one folder. Kept for the desktop and tests that
    /// serve a single root.
    pub fn from_folder(root: &Path) -> Result<Self> {
        Self::from_folders(&[root.to_path_buf()])
    }

    /// Build one catalog from several roots. This lets the development host
    /// serve the real library beside the fixture library without copying it;
    /// duplicate ids from overlapping roots are collapsed.
    pub fn from_folders(roots: &[PathBuf]) -> Result<Self> {
        let Some(first) = roots.first() else {
            bail!("at least one folder is required");
        };
        let mut tracks = Vec::new();
        let mut sources = HashMap::new();
        let mut seen = HashSet::new();
        for root in roots {
            let scan = eternal_core::scan::scan_folder(root)
                .with_context(|| format!("scanning {}", root.display()))?;
            for track in scan.library.tracks.values() {
                let Some(path) = track.path.as_deref().map(PathBuf::from) else {
                    continue;
                };
                let id = track
                    .persistent_id
                    .map(|persistent| format!("{:016x}", persistent.0))
                    .unwrap_or_else(|| {
                        format!("{:016x}", eternal_core::scan::stable_path_id(&path))
                    });
                if !seen.insert(id.clone()) {
                    continue;
                }
                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                let format = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or("")
                    .to_ascii_uppercase();
                let parent = path.parent().unwrap_or(root);
                let mut artist = track
                    .artist
                    .clone()
                    .filter(|artist| !artist.trim().is_empty())
                    .or_else(|| artist_from_path(&path, root));
                let mut album = track
                    .album
                    .clone()
                    .filter(|album| !album.trim().is_empty())
                    .or_else(|| {
                        if parent == root {
                            None
                        } else {
                            parent
                                .file_name()
                                .and_then(|name| name.to_str())
                                .map(str::to_owned)
                        }
                    })
                    .unwrap_or_else(|| "Unknown album".to_owned());
                if let Some(current) = artist.as_mut() {
                    let prefix = format!("{} - ", current.trim());
                    if album.to_lowercase().starts_with(&prefix.to_lowercase()) {
                        album = album[prefix.len()..].trim().to_owned();
                    }
                    *current = current.trim().to_owned();
                } else if let Some((before, after)) = album.split_once(" - ") {
                    artist = Some(before.trim().to_owned());
                    album = after.trim().to_owned();
                }
                let album_artist = track
                    .album_artist
                    .clone()
                    .filter(|value| !value.trim().is_empty())
                    .or_else(|| artist.clone())
                    .unwrap_or_default();
                let raw_title = track
                    .name
                    .clone()
                    .or_else(|| {
                        path.file_stem()
                            .and_then(|stem| stem.to_str())
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| "Untitled".to_owned());
                let (file_track, file_disc) = parse_disc_track(&raw_title);
                let track_number = track.track_number.or(file_track);
                let disc_number = track.disc_number.or(file_disc);
                let title = clean_title(&raw_title, artist.as_deref().unwrap_or(""), track_number);
                let artist = artist.unwrap_or_default();
                let artist_credits =
                    eternal_core::artist_credits::ArtistCredits::from_local(&artist)
                        .with_title_featured(&title)
                        .with_collaboration_evidence(&title, &album_artist);
                let album_artist_credits =
                    eternal_core::artist_credits::ArtistCredits::from_album_artist(
                        &album_artist,
                        &artist_credits,
                    );
                let display_album_artist = album_artist_credits.display_credit.clone();
                let mime = mime_for(&path).to_owned();
                let (bit_depth, sample_rate_hz, channels) =
                    if track.bit_depth.is_some() && track.sample_rate_hz.is_some() {
                        (track.bit_depth, track.sample_rate_hz, track.channels)
                    } else if let Some((depth, rate, channel_count)) = flac_streaminfo(&path) {
                        (Some(depth), Some(rate), Some(channel_count))
                    } else {
                        (track.bit_depth, track.sample_rate_hz, track.channels)
                    };
                let bit_rate_kbps = track.bit_rate_kbps.or_else(|| {
                    track
                        .duration_ms
                        .filter(|duration| *duration > 0)
                        .map(|duration| ((size as u128 * 8) / duration as u128) as u32)
                });
                let artwork = path
                    .parent()
                    .and_then(|folder| scan.artwork_by_folder.get(folder))
                    .cloned();
                let explicit = track.explicit.or_else(|| {
                    if eternal_core::explicit::known_explicit_title_artist(
                        title.as_str(),
                        artist.as_str(),
                    ) {
                        return Some(true);
                    }
                    let sig = eternal_core::explicit::detect_explicit(
                        eternal_core::explicit::ExplicitSignals {
                            title: Some(title.as_str()),
                            album: Some(album.as_str()),
                            version: None,
                            lyrics: None,
                            metadata_explicit: None,
                        },
                    );
                    match sig.status {
                        eternal_core::explicit::ExplicitStatus::Explicit
                        | eternal_core::explicit::ExplicitStatus::SuggestedExplicit => Some(true),
                        eternal_core::explicit::ExplicitStatus::Clean
                        | eternal_core::explicit::ExplicitStatus::SuggestedClean => Some(false),
                        _ => None,
                    }
                });
                tracks.push(CatalogTrack {
                    id: id.clone(),
                    title,
                    artist,
                    display_artist: artist_credits.display_credit.clone(),
                    artist_credits,
                    album,
                    album_artist,
                    genre: track.genre.clone(),
                    year: track.year,
                    release_date: track.release_date.clone(),
                    date_added: track.date_added.clone(),
                    explicit,
                    display_album_artist,
                    album_artist_credits,
                    track_number,
                    disc_number,
                    duration_ms: track.duration_ms,
                    size_bytes: size,
                    format,
                    bit_depth,
                    sample_rate_hz,
                    bit_rate_kbps,
                    channels,
                    play_count: None,
                    rating: track.rating,
                    album_rating: track.album_rating,
                    rating_updated_at: track.rating_updated_at,
                    composer: track.composer.clone(),
                    alternate_titles: track.alternate_titles.clone(),
                });
                sources.insert(
                    id,
                    Source {
                        path,
                        size,
                        mime,
                        artwork,
                        album_artwork: None,
                        track_id: Some(track.track_id),
                    },
                );
            }
        }
        tracks.sort_by(|a, b| {
            a.album_artist
                .to_lowercase()
                .cmp(&b.album_artist.to_lowercase())
                .then_with(|| a.album.to_lowercase().cmp(&b.album.to_lowercase()))
                .then_with(|| a.disc_number.cmp(&b.disc_number))
                .then_with(|| a.track_number.cmp(&b.track_number))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        let library_name = if roots.len() == 1 {
            first
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Eternal library")
                .to_owned()
        } else {
            "Eternal library".to_owned()
        };
        let revision = content_revision(&tracks);
        Ok(Self {
            catalog: Catalog {
                service: SERVICE.to_owned(),
                protocol: PROTOCOL,
                version: VERSION.to_owned(),
                revision,
                library: library_name,
                computer: computer_name(),
                tracks,
                playlists: Vec::new(),
                artwork_revision: 0,
            },
            sources,
            playlist_sources: HashMap::new(),
        })
    }

    /// Build the embedded host's catalog from the open desktop library. Only
    /// tracks whose files still exist are served; a stale record is not a
    /// streamable song.
    pub fn from_library(library: &eternal_core::Library, name: &str) -> Self {
        let mut cache = SyncCatalogCache::default();
        Self::from_library_with_cache(library, name, &mut cache)
    }

    pub fn from_library_with_cache(
        library: &eternal_core::Library,
        name: &str,
        cache: &mut SyncCatalogCache,
    ) -> Self {
        let mut tracks = Vec::new();
        let mut sources = HashMap::new();
        let mut core_ids = HashMap::new();
        let mut seen = HashSet::new();
        // Many tracks share an album folder. Reading the folder once per
        // track made a catalog rebuild scale with the library size and run a
        // directory enumeration for every song, which blocked the desktop UI
        // after an import. One lookup per folder is enough: the chosen cover
        // is deterministic for that folder.
        let mut folder_covers = HashMap::<PathBuf, Option<PathBuf>>::new();
        for track in library.tracks.values() {
            let Some(path) = track.path.as_deref().and_then(|location| {
                eternal_core::location_to_path(location).or_else(|| {
                    let path = PathBuf::from(location);
                    path.is_absolute().then_some(path)
                })
            }) else {
                continue;
            };
            let Some(metadata) = std::fs::metadata(&path)
                .ok()
                .filter(|metadata| metadata.is_file())
            else {
                continue;
            };
            let id = track
                .persistent_id
                .map(|persistent| format!("{:016x}", persistent.0))
                .unwrap_or_else(|| format!("{:016x}", eternal_core::scan::stable_path_id(&path)));
            if !seen.insert(id.clone()) {
                continue;
            }
            let size = metadata.len();
            let format = path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("")
                .to_ascii_uppercase();
            let artist = track
                .artist
                .clone()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| {
                    track
                        .album_artist
                        .clone()
                        .filter(|value| !value.trim().is_empty())
                })
                .or_else(|| library_artist(&path));
            let mut album = track
                .album
                .clone()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| {
                    path.parent()
                        .and_then(|folder| folder.file_name())
                        .and_then(|name| name.to_str())
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| "Unknown album".to_owned());
            if let Some(current) = artist.as_deref() {
                let prefix = format!("{current} - ");
                if album.to_lowercase().starts_with(&prefix.to_lowercase()) {
                    album = album[prefix.len()..].trim().to_owned();
                }
            }
            let album_artist = track
                .album_artist
                .clone()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| artist.clone())
                .unwrap_or_default();
            let raw_title = track
                .name
                .clone()
                .or_else(|| {
                    path.file_stem()
                        .and_then(|stem| stem.to_str())
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| "Untitled".to_owned());
            let (file_track, file_disc) = parse_disc_track(&raw_title);
            let track_number = track.track_number.or(file_track);
            let disc_number = track.disc_number.or(file_disc);
            let title = clean_title(&raw_title, artist.as_deref().unwrap_or(""), track_number);
            let artist = artist.unwrap_or_default();
            let artist_credits = eternal_core::artist_credits::ArtistCredits::from_local(&artist)
                .with_title_featured(&title)
                .with_collaboration_evidence(&title, &album_artist);
            let album_artist_credits =
                eternal_core::artist_credits::ArtistCredits::from_album_artist(
                    &album_artist,
                    &artist_credits,
                );
            let display_album_artist = album_artist_credits.display_credit.clone();
            let cache_key = path.to_string_lossy().into_owned();
            let modified_ms = metadata.modified().ok().and_then(|modified| {
                modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|duration| duration.as_millis() as u64)
            });
            let cached = cache
                .entries
                .get(&cache_key)
                .filter(|entry| entry.size == size && entry.modified_ms == modified_ms);
            let (bit_depth, sample_rate_hz, channels) =
                if track.bit_depth.is_some() && track.sample_rate_hz.is_some() {
                    (track.bit_depth, track.sample_rate_hz, track.channels)
                } else if let Some(entry) = cached {
                    (entry.bit_depth, entry.sample_rate_hz, entry.channels)
                } else if let Some((depth, rate, channel_count)) = flac_streaminfo(&path) {
                    (Some(depth), Some(rate), Some(channel_count))
                } else {
                    (track.bit_depth, track.sample_rate_hz, track.channels)
                };
            cache.entries.insert(
                cache_key,
                SyncCatalogCacheEntry {
                    size,
                    modified_ms,
                    bit_depth,
                    sample_rate_hz,
                    channels,
                },
            );
            let bit_rate_kbps = track.bit_rate_kbps.or_else(|| {
                track
                    .duration_ms
                    .filter(|duration| *duration > 0)
                    .map(|duration| ((size as u128 * 8) / duration as u128) as u32)
            });
            let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
            let artwork = folder_covers
                .entry(folder)
                .or_insert_with(|| folder_cover(&path))
                .clone();
            let mime = mime_for(&path).to_owned();
            let explicit = track.explicit.or_else(|| {
                if eternal_core::explicit::known_explicit_title_artist(
                    title.as_str(),
                    artist.as_str(),
                ) {
                    return Some(true);
                }
                let sig = eternal_core::explicit::detect_explicit(
                    eternal_core::explicit::ExplicitSignals {
                        title: Some(title.as_str()),
                        album: Some(album.as_str()),
                        version: None,
                        lyrics: None,
                        metadata_explicit: None,
                    },
                );
                match sig.status {
                    eternal_core::explicit::ExplicitStatus::Explicit
                    | eternal_core::explicit::ExplicitStatus::SuggestedExplicit => Some(true),
                    eternal_core::explicit::ExplicitStatus::Clean
                    | eternal_core::explicit::ExplicitStatus::SuggestedClean => Some(false),
                    _ => None,
                }
            });
            tracks.push(CatalogTrack {
                id: id.clone(),
                title,
                artist,
                display_artist: artist_credits.display_credit.clone(),
                artist_credits,
                album,
                album_artist,
                genre: track.genre.clone(),
                year: track.year,
                release_date: track.release_date.clone(),
                date_added: track.date_added.clone(),
                explicit,
                display_album_artist,
                album_artist_credits,
                track_number,
                disc_number,
                duration_ms: track.duration_ms,
                size_bytes: size,
                format,
                bit_depth,
                sample_rate_hz,
                bit_rate_kbps,
                channels,
                play_count: track.play_count,
                rating: track.rating,
                album_rating: track.album_rating,
                rating_updated_at: track.rating_updated_at,
                composer: track.composer.clone(),
                alternate_titles: track.alternate_titles.clone(),
            });
            core_ids.insert(track.track_id, id.clone());
            sources.insert(
                id,
                Source {
                    path,
                    size,
                    mime,
                    artwork,
                    album_artwork: None,
                    track_id: Some(track.track_id),
                },
            );
        }
        tracks.sort_by(|a, b| {
            a.album_artist
                .to_lowercase()
                .cmp(&b.album_artist.to_lowercase())
                .then_with(|| a.album.to_lowercase().cmp(&b.album.to_lowercase()))
                .then_with(|| a.disc_number.cmp(&b.disc_number))
                .then_with(|| a.track_number.cmp(&b.track_number))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        let playlist_sources = library
            .playlists
            .values()
            .filter(|playlist| playlist.visible && playlist.distinguished_kind != Some(4))
            .map(|playlist| {
                (
                    format!(
                        "playlist-{:016x}",
                        playlist.persistent_id.unwrap_or(playlist.playlist_id.0)
                    ),
                    playlist.playlist_id,
                )
            })
            .collect();
        let playlists = library
            .playlists
            .values()
            .filter(|playlist| playlist.visible && playlist.distinguished_kind != Some(4))
            .map(|playlist| {
                let (items, smart) = match &playlist.membership {
                    eternal_core::Membership::Explicit(items) => (items.as_slice(), false),
                    eternal_core::Membership::Smart { cached, .. } => (cached.as_slice(), true),
                };
                CatalogPlaylist {
                    id: format!(
                        "playlist-{:016x}",
                        playlist.persistent_id.unwrap_or(playlist.playlist_id.0)
                    ),
                    name: playlist.name.clone(),
                    track_ids: items
                        .iter()
                        .filter_map(|track| core_ids.get(track).cloned())
                        .collect(),
                    smart,
                    pinned: playlist.pinned,
                    cover_track_id: None,
                }
            })
            .collect();
        Self {
            catalog: Catalog {
                service: SERVICE.to_owned(),
                protocol: PROTOCOL,
                version: VERSION.to_owned(),
                revision: content_revision(&tracks),
                library: name.to_owned(),
                computer: computer_name(),
                tracks,
                playlists,
                artwork_revision: 0,
            },
            sources,
            playlist_sources,
        }
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn track_count(&self) -> usize {
        self.catalog.tracks.len()
    }

    /// A stable in-process signature of every artwork source. It lets a
    /// replacement catalog invalidate phone artwork caches only when a cover
    /// source changed, not when a play count or rating did.
    pub fn artwork_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let stamp = |path: &std::path::Path| -> (u64, u64) {
            std::fs::metadata(path)
                .ok()
                .map(|metadata| {
                    let modified = metadata
                        .modified()
                        .ok()
                        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
                        .unwrap_or(0);
                    (metadata.len(), modified)
                })
                .unwrap_or((0, 0))
        };
        let mut entries: Vec<_> = self
            .sources
            .iter()
            .map(|(id, source)| {
                (
                    id,
                    &source.path,
                    stamp(&source.path),
                    &source.artwork,
                    source.artwork.as_deref().map(stamp).unwrap_or((0, 0)),
                    &source.album_artwork,
                    source.album_artwork.as_deref().map(stamp).unwrap_or((0, 0)),
                )
            })
            .collect();
        entries.sort_by(|left, right| left.0.cmp(right.0));
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for (id, path, path_stamp, folder, folder_stamp, album, album_stamp) in entries {
            id.hash(&mut hasher);
            path.hash(&mut hasher);
            path_stamp.hash(&mut hasher);
            folder.hash(&mut hasher);
            folder_stamp.hash(&mut hasher);
            album.hash(&mut hasher);
            album_stamp.hash(&mut hasher);
        }
        // Clients persist this value in signed 64-bit fields (Kotlin Long), so
        // keep the revision in the positive signed range even though the host
        // hashes 64 bits. The high bit carries no protocol meaning.
        hasher.finish() & 0x7FFF_FFFF_FFFF_FFFF
    }

    /// Seed the artwork revision from the current source set. A fresh host
    /// start then gives paired clients a stable revision that changes with the
    /// covers, rather than always advertising zero.
    pub fn seed_artwork_revision(&mut self) {
        self.seed_artwork_revision_with_extra(0);
    }

    /// Include a persisted host-side portrait revision so a portrait override
    /// survives host restarts and invalidates client portrait caches.
    pub fn seed_artwork_revision_with_extra(&mut self, extra: u64) {
        let mixed = self.artwork_signature() ^ extra.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.catalog.artwork_revision = mixed & 0x7FFF_FFFF_FFFF_FFFF;
    }

    /// Unique performer identities for the host-owned portrait importer.
    /// Uses structured credits when present and the display/raw artist
    /// otherwise; featured credits are included because they have cards too.
    pub fn artist_names(&self) -> Vec<String> {
        let mut names = std::collections::BTreeSet::new();
        for track in &self.catalog.tracks {
            if !track.artist_credits.credits.is_empty() {
                for credit in &track.artist_credits.credits {
                    let name = credit.name.trim();
                    if !name.is_empty() {
                        names.insert(name.to_owned());
                    }
                }
            } else {
                let name = if track.display_artist.trim().is_empty() {
                    track.artist.trim()
                } else {
                    track.display_artist.trim()
                };
                if !name.is_empty() {
                    names.insert(name.to_owned());
                }
            }
        }
        names.into_iter().collect()
    }

    /// Update the paired-client view of a rating. The host library remains the
    /// source of truth; this keeps the catalog consistent until its next refresh.
    pub fn set_rating(&mut self, catalog_id: &str, rating: Option<u8>) -> bool {
        matches!(
            self.apply_rating(catalog_id, rating, diagnostic_now_ms()),
            Some(true)
        )
    }

    /// Apply a timestamped rating to the catalog.
    ///
    /// Returns `None` when the catalog id is unknown, `Some(true)` when the
    /// newer event was applied and the revision moved, and `Some(false)` when
    /// the catalog already holds the same or a newer rating.
    pub fn apply_rating(
        &mut self,
        catalog_id: &str,
        rating: Option<u8>,
        updated_at: u64,
    ) -> Option<bool> {
        let track = self
            .catalog
            .tracks
            .iter_mut()
            .find(|track| track.id == catalog_id)?;
        if let Some(existing) = track.rating_updated_at {
            if updated_at <= existing {
                return Some(false);
            }
        }
        track.rating = rating;
        track.rating_updated_at = Some(updated_at);
        self.catalog.revision = self.catalog.revision.saturating_add(1);
        Some(true)
    }

    /// Apply authoritative credits from the versioned resolver cache. The raw
    /// tag remains in `artist`; only the derived presentation fields change.
    pub fn apply_artist_credit_overrides(
        &mut self,
        overrides: &HashMap<String, eternal_core::artist_credits::ArtistCredits>,
    ) {
        if overrides.is_empty() {
            return;
        }
        let mut changed = false;
        for track in &mut self.catalog.tracks {
            let key = artist_credit_key(&track.artist, &track.title, &track.album);
            if let Some(credits) = overrides.get(&key) {
                if track.display_artist != credits.display_credit
                    || track.artist_credits != *credits
                {
                    track.display_artist = credits.display_credit.clone();
                    track.artist_credits = credits.clone();
                    track.album_artist_credits =
                        eternal_core::artist_credits::ArtistCredits::from_album_artist(
                            &track.album_artist,
                            credits,
                        );
                    track.display_album_artist = track.album_artist_credits.display_credit.clone();
                    changed = true;
                }
            }
        }
        if changed {
            // The cache can change without the library XML changing. Derive the
            // revision from both the library content and the authoritative
            // entries so a phone that cached the previous catalog always
            // refetches after a correction or a deletion.
            self.catalog.revision = revision_with_overrides(self.catalog.revision, overrides);
        }
    }

    /// Attach the album-level chosen cover to every track in that album.
    ///
    /// The resolver belongs to the desktop application, which owns the album
    /// artwork store. Tracks in the same album share one lookup and one file,
    /// so a phone receives the same cover for every track even when individual
    /// files carry different embedded pictures.
    pub fn apply_album_artwork<F>(&mut self, mut resolve: F)
    where
        F: FnMut(&CatalogTrack) -> Option<PathBuf>,
    {
        let mut covers: HashMap<(String, String), Option<PathBuf>> = HashMap::new();
        for track in &self.catalog.tracks {
            let key = (
                track.album.to_lowercase(),
                track.album_artist.to_lowercase(),
            );
            let cover = covers
                .entry(key)
                .or_insert_with(|| resolve(track).filter(|path| path.is_file()))
                .clone();
            if let Some(source) = self.sources.get_mut(&track.id) {
                source.album_artwork = cover;
            }
        }
    }
}

fn content_revision(tracks: &[CatalogTrack]) -> u64 {
    let bytes = serde_json::to_vec(tracks).unwrap_or_default();
    revision_from_bytes(&bytes)
}

fn revision_with_overrides(
    base: u64,
    overrides: &HashMap<String, eternal_core::artist_credits::ArtistCredits>,
) -> u64 {
    let mut entries: Vec<_> = overrides.iter().collect();
    entries.sort_by_key(|(key, _)| key.as_str());
    let mut bytes = base.to_be_bytes().to_vec();
    bytes.extend(serde_json::to_vec(&entries).unwrap_or_default());
    revision_from_bytes(&bytes)
}

fn revision_from_bytes(bytes: &[u8]) -> u64 {
    let digest = Sha256::digest(bytes);
    let value = u64::from_be_bytes(
        digest[..8]
            .try_into()
            .expect("SHA-256 always has at least eight bytes"),
    ) & (i64::MAX as u64);
    value.max(2)
}

/// Read the versioned resolver cache used by the desktop and the dev host.
/// A missing, malformed or old file simply leaves local parsing in place.
pub fn load_artist_credit_overrides(
    path: &Path,
) -> HashMap<String, eternal_core::artist_credits::ArtistCredits> {
    #[derive(serde::Deserialize)]
    struct ArtistCreditCache {
        version: u32,
        #[serde(default)]
        entries: HashMap<String, eternal_core::artist_credits::ArtistCredits>,
        #[serde(default)]
        overrides: HashMap<String, eternal_core::artist_credits::ArtistCredits>,
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(cache) = serde_json::from_str::<ArtistCreditCache>(&text) else {
        return HashMap::new();
    };
    if cache.version != 1 {
        return HashMap::new();
    }
    // Merge both maps: explicit overrides win over resolver entries.
    let mut merged = cache.entries;
    merged.extend(cache.overrides);
    for credits in merged.values_mut() {
        *credits = credits.clone().normalized_roles();
    }
    merged
}

/// Stable key for the separate resolver cache. It is deliberately not a
/// library identity; it only scopes a cache entry to the tag context that
/// produced it.
pub fn artist_credit_key(artist: &str, title: &str, album: &str) -> String {
    format!(
        "{}\u{001f}{}\u{001f}{}",
        artist.trim().to_lowercase(),
        title.trim().to_lowercase(),
        album.trim().to_lowercase()
    )
}

fn library_artist(path: &Path) -> Option<String> {
    path.parent()
        .and_then(|folder| folder.parent())
        .and_then(|folder| folder.file_name())
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

fn folder_cover(path: &Path) -> Option<PathBuf> {
    let folder = path.parent()?;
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

/// The artist folder above the album folder, when the tags are missing. A
/// file directly inside an artist folder uses that folder's name.
fn artist_from_path(path: &Path, root: &Path) -> Option<String> {
    let parent = path.parent()?;
    if parent == root {
        return None;
    }
    let candidate = if parent.parent() == Some(root) {
        parent.file_name()
    } else {
        parent.parent().and_then(|folder| folder.file_name())
    };
    candidate
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// `1-01` is disc 1, track 1; `01` is track 1. Returns (track, disc).
fn parse_disc_track(raw: &str) -> (Option<u32>, Option<u32>) {
    let trimmed = raw.trim_start();
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return (None, None);
    }
    let first = trimmed[..digits].parse::<u32>().ok();
    let rest = &trimmed[digits..];
    if let Some(after) = rest.strip_prefix('-') {
        let second_digits = after.chars().take_while(char::is_ascii_digit).count();
        if second_digits > 0 && second_digits <= 2 {
            if let (Ok(track), Some(disc)) = (after[..second_digits].parse::<u32>(), first) {
                if disc <= 9 && track <= 99 {
                    return (Some(track), Some(disc));
                }
            }
        }
    }
    (first, None)
}

fn strip_track_prefix(raw: &str, track_number: Option<u32>) -> Option<String> {
    let trimmed = raw.trim_start();
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return None;
    }
    let number = trimmed[..digits].parse::<u32>().ok()?;
    let rest = &trimmed[digits..];
    let separated = match rest.chars().next()? {
        '-' | '.' | ')' => rest[1..].trim_start().to_owned(),
        ' ' if trimmed[..digits].starts_with('0')
            || (Some(number) == track_number && number <= 30) =>
        {
            rest.trim_start().to_owned()
        }
        ' ' => return None,
        _ => return None,
    };
    if separated.is_empty() {
        None
    } else {
        Some(separated)
    }
}

/// Remove leading disc/track numbers and a leading artist prefix, so the
/// catalog title is the song title rather than the file name.
fn clean_title(raw: &str, artist: &str, track_number: Option<u32>) -> String {
    let mut title = raw.trim().to_owned();
    for _ in 0..3 {
        let before = title.clone();
        if !artist.is_empty() {
            let prefix = format!("{} - ", artist);
            if title.to_lowercase().starts_with(&prefix.to_lowercase()) {
                title = title[prefix.len()..].trim_start().to_owned();
            }
        }
        for _ in 0..2 {
            match strip_track_prefix(&title, track_number) {
                Some(next) => title = next,
                None => break,
            }
        }
        title = title
            .trim_start_matches(|character: char| {
                character == '-' || character == '–' || character == '—'
            })
            .trim_start()
            .to_owned();
        if title == before {
            break;
        }
    }
    dedupe_last_group(&restore_punctuation(&title))
}

/// Windows filenames cannot carry `:` or `'`; libraries commonly substitute
/// `_`. Restore the common cases without touching ordinary underscores.
fn restore_punctuation(title: &str) -> String {
    let characters: Vec<char> = title.chars().collect();
    let mut restored = String::new();
    for (index, character) in characters.iter().enumerate() {
        if *character != '_' {
            restored.push(*character);
            continue;
        }
        let previous = index
            .checked_sub(1)
            .and_then(|before| characters.get(before))
            .copied();
        let next = characters.get(index + 1).copied();
        if previous.is_some_and(|value| value.is_ascii_digit())
            && next.is_some_and(|value| value.is_ascii_digit())
        {
            restored.push(':');
        } else if previous.is_some_and(|value| value.is_alphanumeric()) {
            restored.push('\'');
        } else {
            restored.push(' ');
        }
    }
    restored
}

/// Drop one of two identical trailing parentheticals, e.g. "(Live) (Live)".
fn dedupe_last_group(title: &str) -> String {
    let trimmed = title.trim_end();
    let Some(last_open) = trimmed.rfind(" (") else {
        return trimmed.to_owned();
    };
    let last = &trimmed[last_open..];
    let before = &trimmed[..last_open];
    let Some(previous_open) = before.rfind(" (") else {
        return trimmed.to_owned();
    };
    if &before[previous_open..] == last {
        before.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Read FLAC STREAMINFO directly: no ffprobe process and no tag rewrite.
fn flac_streaminfo(path: &Path) -> Option<(u16, u32, u16)> {
    let mut file = File::open(path).ok()?;
    let mut header = [0u8; 4];
    file.read_exact(&mut header).ok()?;
    if &header != b"fLaC" {
        return None;
    }
    loop {
        let mut block = [0u8; 4];
        file.read_exact(&mut block).ok()?;
        let last = block[0] & 0x80 != 0;
        let kind = block[0] & 0x7f;
        let length = ((block[1] as usize) << 16) | ((block[2] as usize) << 8) | block[3] as usize;
        if kind == 0 && length >= 34 {
            let mut info = [0u8; 34];
            file.read_exact(&mut info).ok()?;
            let packed = u64::from_be_bytes(info[10..18].try_into().ok()?);
            let sample_rate = ((packed >> 44) & 0xFFFFF) as u32;
            let channels = (((packed >> 41) & 0x7) + 1) as u16;
            let bit_depth = (((packed >> 36) & 0x1F) + 1) as u16;
            if sample_rate == 0 || bit_depth == 0 {
                return None;
            }
            return Some((bit_depth, sample_rate, channels));
        }
        file.seek(SeekFrom::Current(length as i64)).ok()?;
        if last {
            return None;
        }
    }
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "m4a" | "mp4" => "audio/mp4",
        "aac" => "audio/aac",
        "wav" | "wave" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "aiff" | "aif" | "aifc" => "audio/aiff",
        "webm" => "audio/webm",
        _ => "application/octet-stream",
    }
}

#[derive(Deserialize)]
struct PairRequest {
    code: String,
    #[serde(default)]
    device_name: String,
    #[serde(default)]
    client_version: String,
    #[serde(default)]
    client_protocol: Option<u32>,
}

#[derive(Serialize)]
struct PairResponse {
    token: String,
    host_version: &'static str,
    protocol: u32,
    capabilities: &'static [&'static str],
    host_id: String,
    route_key: String,
    routes: Vec<String>,
    tls_fingerprint: String,
}

#[derive(Serialize)]
struct PingResponse {
    service: &'static str,
    protocol: u32,
    version: &'static str,
    capabilities: &'static [&'static str],
    host_id: String,
    routes: Vec<String>,
    tls_fingerprint: String,
}

/// What this host implementation can do. Additive entries do not change the
/// protocol number; a breaking change does.
const CAPABILITIES: &[&str] = &[
    "catalog",
    "stream",
    "range",
    "download",
    "sha256",
    "artwork",
    "lyrics",
    "credits",
    "artist-profile",
    "artist-portrait",
    "artist-backdrop",
    "play-count",
    "recent-listening",
    "playback-presence",
    "mix",
    "rating",
    "playlist-write",
    "quality",
    "status",
    "diagnostics",
    "tls-pin",
];

#[derive(Serialize, Deserialize)]
struct DeviceRecord {
    name: String,
    token_sha256: String,
}
const PAIR_ATTEMPT_WINDOW: Duration = Duration::from_secs(5 * 60);
const PAIR_ATTEMPTS_PER_IP: usize = 5;
const PAIR_ATTEMPTS_GLOBAL: usize = 20;
const PAIR_CODE_TTL: Duration = Duration::from_secs(5 * 60);
const PAIR_CODE_ROTATE_AFTER_FAILURES: usize = 3;

/// Bounded, per-source pairing failure tracking. A successful pairing clears
/// only that source's window; the global budget remains as a second bound.
struct PairAttempts {
    by_ip: HashMap<IpAddr, VecDeque<Instant>>,
    global: VecDeque<Instant>,
}

impl PairAttempts {
    fn new() -> Self {
        Self {
            by_ip: HashMap::new(),
            global: VecDeque::new(),
        }
    }

    fn prune(&mut self, now: Instant) {
        let cutoff = now.checked_sub(PAIR_ATTEMPT_WINDOW).unwrap_or(now);
        self.by_ip.retain(|_, attempts| {
            while attempts.front().is_some_and(|attempt| *attempt <= cutoff) {
                attempts.pop_front();
            }
            !attempts.is_empty()
        });
        while self
            .global
            .front()
            .is_some_and(|attempt| *attempt <= cutoff)
        {
            self.global.pop_front();
        }
    }

    fn allowed(&mut self, ip: IpAddr, now: Instant) -> bool {
        self.prune(now);
        self.global.len() < PAIR_ATTEMPTS_GLOBAL
            && self
                .by_ip
                .get(&ip)
                .is_none_or(|attempts| attempts.len() < PAIR_ATTEMPTS_PER_IP)
    }

    fn record_failure(&mut self, ip: IpAddr, now: Instant) {
        self.prune(now);
        self.by_ip.entry(ip).or_default().push_back(now);
        self.global.push_back(now);
    }

    fn record_success(&mut self, ip: IpAddr) {
        self.by_ip.remove(&ip);
    }

    fn retry_after_seconds(&mut self, ip: IpAddr, now: Instant) -> u64 {
        self.prune(now);
        let oldest = self
            .by_ip
            .get(&ip)
            .and_then(|attempts| attempts.front().copied())
            .or_else(|| self.global.front().copied());
        oldest
            .and_then(|attempt| (attempt + PAIR_ATTEMPT_WINDOW).checked_duration_since(now))
            .map(|remaining| remaining.as_secs().max(1))
            .unwrap_or(1)
    }

    /// Longest wait currently required by any limited source or the global
    /// budget. This is display state; enforcement stays in `allowed`.
    fn lockout_seconds(&mut self, now: Instant) -> u64 {
        self.prune(now);
        let wait = |attempt: &Instant| {
            (*attempt + PAIR_ATTEMPT_WINDOW)
                .checked_duration_since(now)
                .map(|remaining| remaining.as_secs())
                .unwrap_or(0)
        };
        let mut longest = 0;
        if self.global.len() >= PAIR_ATTEMPTS_GLOBAL {
            if let Some(attempt) = self.global.front() {
                longest = longest.max(wait(attempt));
            }
        }
        for attempts in self.by_ip.values() {
            if attempts.len() >= PAIR_ATTEMPTS_PER_IP {
                if let Some(attempt) = attempts.front() {
                    longest = longest.max(wait(attempt));
                }
            }
        }
        longest
    }
}

#[derive(Default, Clone)]
struct HostIdentity {
    id: String,
    route_key: String,
    routes: Vec<String>,
}

/// A short-lived pairing code. The displayed value rotates after a success,
/// after a small failure budget, and when its lifetime elapses.
struct PairingCode {
    value: String,
    expires_at: Instant,
    failures: usize,
}

impl PairingCode {
    fn new(value: String, now: Instant) -> Self {
        Self {
            value,
            expires_at: now + PAIR_CODE_TTL,
            failures: 0,
        }
    }

    fn expired(&self, now: Instant) -> bool {
        now >= self.expires_at
    }

    fn rotate(&mut self, now: Instant) -> Result<()> {
        self.value = random_code()?;
        self.expires_at = now + PAIR_CODE_TTL;
        self.failures = 0;
        Ok(())
    }

    fn refresh_if_expired(&mut self, now: Instant) -> Result<()> {
        if self.expired(now) {
            self.rotate(now)?;
        }
        Ok(())
    }

    fn seconds_remaining(&self, now: Instant) -> u64 {
        self.expires_at
            .checked_duration_since(now)
            .map(|remaining| remaining.as_secs())
            .unwrap_or(0)
    }
}

const MAX_SEEN_PLAY_EVENTS: usize = 50_000;
const MAX_FUTURE_CLIENT_SKEW_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_EVENT_ID_LEN: usize = 200;
const MAX_DEVICE_ID_LEN: usize = 128;

/// Bounded insertion-ordered set of accepted play event identities.
#[derive(Default)]
struct SeenPlayEvents {
    order: VecDeque<String>,
    ids: HashSet<String>,
}

impl SeenPlayEvents {
    /// Returns true when the key is new and was recorded.
    fn insert(&mut self, key: String) -> bool {
        if !self.ids.insert(key.clone()) {
            return false;
        }
        self.order.push_back(key);
        while self.order.len() > MAX_SEEN_PLAY_EVENTS {
            if let Some(oldest) = self.order.pop_front() {
                self.ids.remove(&oldest);
            }
        }
        true
    }
}

fn valid_client_timestamp(ms: u64, now: u64) -> bool {
    ms > 0 && ms <= now.saturating_add(MAX_FUTURE_CLIENT_SKEW_MS)
}

fn normalized_optional_text(value: Option<&str>, max_len: usize) -> Result<Option<String>, ()> {
    let Some(trimmed) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if trimmed.len() > max_len || trimmed.chars().any(char::is_control) {
        return Err(());
    }
    Ok(Some(trimmed.to_owned()))
}

#[derive(Debug, Clone)]
struct MetadataJob {
    album_key: String,
    track_id: String,
}

struct State {
    library: RwLock<SyncLibrary>,
    identity: RwLock<HostIdentity>,
    /// Present whenever any listener is reachable from another device.
    tls: Option<Arc<SyncTls>>,
    pairing: Mutex<PairingCode>,
    /// SHA-256 of the bearer token -> device name.
    tokens: Mutex<HashMap<String, String>>,
    pair_attempts: Mutex<PairAttempts>,
    digests: Mutex<HashMap<String, String>>,
    devices_path: Option<PathBuf>,
    /// Track id -> extracted artwork; `None` is a cached "no artwork".
    artwork: Mutex<HashMap<String, Option<Artwork>>>,
    /// Track id + requested width -> resized artwork derivative.
    artwork_sizes: Mutex<HashMap<String, Option<Artwork>>>,
    /// Track id -> resolved private lyrics document, including negative and
    /// instrumental answers. Network errors are not cached.
    lyrics: Mutex<HashMap<String, LyricsReply>>,
    /// Track fingerprint -> resolved MusicBrainz credit document. Provider
    /// errors are not cached. A path, when set, keeps successful and
    /// not-found answers across host restarts.
    credits: Mutex<HashMap<String, TrackCreditsReply>>,
    credits_path: Mutex<Option<PathBuf>>,
    artist_credits_path: Mutex<Option<PathBuf>>,
    album_artist_checked: Mutex<HashSet<String>>,
    album_metadata_tx: Mutex<Option<mpsc::Sender<MetadataJob>>>,
    album_metadata_queued: Mutex<HashSet<String>>,
    album_metadata_done: Mutex<HashSet<String>>,
    /// Per-album retry deadline after a transient provider failure.
    album_metadata_retry_after: Mutex<HashMap<String, u64>>,
    /// Optional host-owned recent listening-count provider.
    recent_listening: RwLock<Option<Arc<dyn RecentListeningSource>>>,
    /// Short-lived aggregate cache keyed by requested days.
    recent_listening_cache: Mutex<HashMap<u32, (Instant, Vec<(String, u64)>)>>,
    /// Optional provider-owned artist profile cache.
    artist_profiles: RwLock<Option<Arc<dyn ArtistProfileSource>>>,
    /// Optional host-owned artist portrait cache.
    artist_portraits: RwLock<Option<Arc<dyn ArtistPortraitSource>>>,
    /// Optional exported artist-relations JSON (EternalDB knowledge export).
    artist_relations_json: RwLock<Option<std::path::PathBuf>>,
    /// Optional destination for portraits chosen on a paired client.
    artist_portrait_writer: RwLock<Option<Arc<dyn ArtistPortraitWriter>>>,
    /// Optional host-owned wide artist backdrop cache.
    artist_backdrops: RwLock<Option<Arc<dyn ArtistBackdropSource>>>,
    /// Play event identities already accepted by this host process.
    seen_play_events: Mutex<SeenPlayEvents>,
    /// Bounded, expiring live playback presence from paired clients.
    live_playback: Mutex<HashMap<String, LivePlaybackEntry>>,
    /// Optional recorder for plays from paired clients.
    play_recorder: RwLock<Option<Arc<dyn PlayRecorder>>>,
    /// Optional recorder for live-session lifecycle events from paired clients.
    playback_session_recorder: RwLock<Option<Arc<dyn PlaybackSessionRecorder>>>,
    /// Optional writer for rating edits from paired clients.
    rating_writer: RwLock<Option<Arc<dyn RatingWriter>>>,
    /// Optional writer for playlist changes from paired clients.
    playlist_writer: RwLock<Option<Arc<dyn PlaylistWriter>>>,
    stopping: Arc<AtomicBool>,
    transcodes: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
    diagnostics: Mutex<NetworkDiagnostics>,
}

impl State {
    fn prune_live_playback(&self, now: Instant) -> Vec<PlaybackSessionEvent> {
        let mut map = self.live_playback.lock().unwrap();
        let mut expired = Vec::new();
        map.retain(|_, entry| {
            if now.saturating_duration_since(entry.last_seen) <= LIVE_PLAYBACK_TTL {
                return true;
            }
            let ended_at_ms = entry.last_seen_ms;
            expired.push(playback_end_event(
                LivePlaybackEntry {
                    owner_hash: entry.owner_hash.clone(),
                    session: entry.session.clone(),
                    track_id: entry.track_id,
                    catalog_id: entry.catalog_id.clone(),
                    last_seen: entry.last_seen,
                    last_seen_ms: entry.last_seen_ms,
                },
                ended_at_ms,
                "interrupted",
            ));
            false
        });
        expired
    }

    fn emit_playback_events(&self, events: Vec<PlaybackSessionEvent>) {
        if events.is_empty() {
            return;
        }
        let recorder = self.playback_session_recorder.read().unwrap().clone();
        if let Some(recorder) = recorder {
            for event in events {
                recorder.record(event);
            }
        }
    }
}

#[derive(Clone)]
struct Artwork {
    bytes: Arc<Vec<u8>>,
    mime: &'static str,
}

/// A running host. Dropping it stops every accept loop and joins the threads.
pub struct SyncServer {
    /// The primary listener, retained for existing callers and tests.
    address: SocketAddr,
    addresses: Vec<SocketAddr>,
    failures: Vec<ListenerFailure>,
    state: Arc<State>,
    stop: Arc<AtomicBool>,
    /// Each listener lives here as well as in its worker, so dropping it
    /// closes the socket before the worker is joined.
    servers: Vec<(SocketAddr, Arc<Mutex<Option<Server>>>)>,
    threads: Vec<JoinHandle<()>>,
    beacon: Option<JoinHandle<()>>,
}

/// Bind the listener with a short retry. Stop and Start can race the worker
/// thread's teardown; a rapid restart should not surface WSAEADDRINUSE.
fn bind_listener(bind: &str, port: u16) -> Result<TcpListener> {
    for attempt in 0..20 {
        match TcpListener::bind((bind, port)) {
            Ok(listener) => return Ok(listener),
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse && attempt < 19 => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(error) => {
                return Err(error).with_context(|| format!("binding {bind}:{port}"));
            }
        }
    }
    anyhow::bail!("binding {bind}:{port}: address stayed in use")
}

fn is_tailnet_ipv4(address: std::net::IpAddr) -> bool {
    let std::net::IpAddr::V4(address) = address else {
        return false;
    };
    let octets = address.octets();
    octets[0] == 100 && (64..=127).contains(&octets[1])
}

fn routes_for_addresses(addresses: &[SocketAddr]) -> Vec<String> {
    let mut advertised: Vec<SocketAddr> = addresses
        .iter()
        .copied()
        .filter(|address| !address.ip().is_loopback() && !address.ip().is_unspecified())
        .collect();
    advertised.sort_by_key(|address| if is_tailnet_ipv4(address.ip()) { 0 } else { 1 });
    advertised
        .into_iter()
        .map(|address| {
            if address.ip().is_loopback() {
                format!("http://{address}")
            } else {
                format!("https://{address}")
            }
        })
        .collect()
}

/// Pick one address for the LAN discovery beacon. A LAN address is preferred
/// over a Tailscale address because the beacon itself is a LAN broadcast.
fn beacon_address(addresses: &[SocketAddr]) -> Option<SocketAddr> {
    if let Some(address) = addresses.iter().find(|address| {
        !address.ip().is_loopback()
            && !address.ip().is_unspecified()
            && !is_tailnet_ipv4(address.ip())
    }) {
        return Some(*address);
    }
    if let Some(address) = addresses
        .iter()
        .find(|address| !address.ip().is_loopback() && !address.ip().is_unspecified())
    {
        return Some(*address);
    }
    addresses.iter().find_map(|address| {
        if address.ip().is_unspecified() {
            local_ipv4().map(|ip| SocketAddr::new(std::net::IpAddr::V4(ip), address.port()))
        } else {
            None
        }
    })
}

fn spawn_worker(
    server: Arc<Mutex<Option<Server>>>,
    state: Arc<State>,
    stop: Arc<AtomicBool>,
    media_active: Arc<AtomicUsize>,
    listener: SocketAddr,
) -> Result<JoinHandle<()>> {
    thread::Builder::new()
        .name(format!("eternal-sync-{listener}"))
        .spawn(move || {
            while !stop.load(Ordering::Acquire) {
                let received = {
                    let guard = server.lock().unwrap();
                    match guard.as_ref() {
                        Some(server) => server.recv_timeout(Duration::from_millis(50)),
                        None => break,
                    }
                };
                match received {
                    Ok(Some(request)) => {
                        let path = request.url().split('?').next().unwrap_or("");
                        let media = path.starts_with("/api/v1/stream/")
                            || path.starts_with("/api/v1/download/")
                            || path.starts_with("/api/v1/art/")
                            || path.starts_with("/api/v1/lyrics/")
                            || path.starts_with("/api/v1/credits/")
                            || (cfg!(feature = "dev-host-updates")
                                && dev_host_updates_enabled()
                                && path == "/api/v1/app/android.apk")
                            || path == "/api/v1/artist"
                            || path == "/api/v1/artist/portrait"
                            || path == "/api/v1/artist/backdrop";
                        if media {
                            let active = media_active.fetch_add(1, Ordering::AcqRel);
                            if active >= MAX_MEDIA_HANDLERS {
                                media_active.fetch_sub(1, Ordering::AcqRel);
                                record_for(
                                    &request,
                                    &state,
                                    &request_id(&request),
                                    listener,
                                    Some(503),
                                    "media-capacity",
                                    "media handlers are busy",
                                );
                                respond_text(
                                    request,
                                    503,
                                    "media handlers are busy; retry shortly",
                                );
                                continue;
                            }
                            let worker_state = state.clone();
                            let worker_stop = stop.clone();
                            let slots = media_active.clone();
                            let release = media_active.clone();
                            if let Err(error) = thread::Builder::new()
                                .name("eternal-media-request".to_owned())
                                .spawn(move || {
                                    if !worker_stop.load(Ordering::Acquire) {
                                        handle_request(request, &worker_state, listener);
                                    }
                                    release.fetch_sub(1, Ordering::AcqRel);
                                })
                            {
                                slots.fetch_sub(1, Ordering::AcqRel);
                                eprintln!("[sync] could not start media handler: {error}");
                            }
                        } else {
                            handle_request(request, &state, listener);
                        }
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
        })
        .context("starting the sync worker")
}

impl SyncServer {
    pub fn start(
        bind: &str,
        port: u16,
        library: SyncLibrary,
        code: Option<String>,
    ) -> Result<Self> {
        Self::start_with_devices(bind, port, library, code, default_devices_path())
    }

    /// `devices_path` persists paired-device token hashes; `None` keeps them
    /// in memory only.
    pub fn start_with_devices(
        bind: &str,
        port: u16,
        library: SyncLibrary,
        code: Option<String>,
        devices_path: Option<PathBuf>,
    ) -> Result<Self> {
        Self::start_many_with_devices(&[bind.to_owned()], port, library, code, devices_path)
    }

    /// Start every requested listener that is available.
    ///
    /// A requested address that cannot be bound is retained as a
    /// `ListenerFailure` and is never advertised. This is intentional: LAN and
    /// Tailscale are independent routes, and a missing Tailscale route must not
    /// take a working LAN listener down with it. The caller can inspect the
    /// failures and show the distinction between saved configuration and an
    /// active listener. If no listener can be opened, startup fails.
    pub fn start_many(
        binds: &[String],
        port: u16,
        library: SyncLibrary,
        code: Option<String>,
    ) -> Result<Self> {
        Self::start_many_with_devices(binds, port, library, code, default_devices_path())
    }

    pub fn start_many_with_devices(
        binds: &[String],
        port: u16,
        library: SyncLibrary,
        code: Option<String>,
        devices_path: Option<PathBuf>,
    ) -> Result<Self> {
        let mut requested: Vec<String> = binds
            .iter()
            .map(|bind| bind.trim().to_owned())
            .filter(|bind| !bind.is_empty())
            .collect();
        let mut seen = HashSet::new();
        requested.retain(|bind| seen.insert(bind.clone()));
        if requested.is_empty() {
            anyhow::bail!("no listener address was requested");
        }

        let mut listeners: Vec<(String, TcpListener)> = Vec::new();
        let mut failures = Vec::new();
        let mut first_error = None;
        for bind in requested {
            let selected_port = listeners
                .first()
                .and_then(|(_, listener)| listener.local_addr().ok())
                .map(|address| address.port())
                .unwrap_or(port);
            match bind_listener(&bind, selected_port) {
                Ok(listener) => listeners.push((bind, listener)),
                Err(error) => {
                    let reason = format!("{error:#}");
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                    failures.push(ListenerFailure { bind, reason });
                }
            }
        }
        if listeners.is_empty() {
            if let Some(error) = first_error {
                return Err(error);
            }
            anyhow::bail!("no listener could be started");
        }

        let mut servers = Vec::new();
        let needs_tls = listeners.iter().any(|(_, listener)| {
            listener
                .local_addr()
                .map(|address| !address.ip().is_loopback())
                .unwrap_or(true)
        });
        let tls = if needs_tls {
            let directory = default_tls_dir().context(
                "no per-user application data directory is available for the sync TLS identity",
            )?;
            Some(Arc::new(SyncTls::load_or_create(&directory)?))
        } else {
            None
        };
        for (bind, listener) in listeners {
            let address = match listener.local_addr() {
                Ok(address) => address,
                Err(error) => {
                    failures.push(ListenerFailure {
                        bind,
                        reason: error.to_string(),
                    });
                    continue;
                }
            };
            let ssl = if address.ip().is_loopback() {
                None
            } else {
                let identity = tls
                    .as_ref()
                    .context("a reachable listener requires a TLS identity")?;
                Some(identity.ssl_config())
            };
            match Server::from_listener(listener, ssl) {
                Ok(server) => servers.push((address, Arc::new(Mutex::new(Some(server))))),
                Err(error) => failures.push(ListenerFailure {
                    bind,
                    reason: format!("starting the HTTPS server: {error}"),
                }),
            }
        }
        if servers.is_empty() {
            let reasons = failures
                .iter()
                .map(|failure| format!("{}: {}", failure.bind, failure.reason))
                .collect::<Vec<_>>()
                .join("; ");
            anyhow::bail!("no listener could be started: {reasons}");
        }

        let address = servers[0].0;
        let addresses: Vec<SocketAddr> = servers.iter().map(|(address, _)| *address).collect();
        let code = match code {
            Some(code) => code,
            None => random_code()?,
        };
        let tokens = match &devices_path {
            Some(path) => load_devices(path),
            None => HashMap::new(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (metadata_tx, metadata_rx) = mpsc::channel::<MetadataJob>();
        let state = Arc::new(State {
            library: RwLock::new(library),
            identity: RwLock::new(HostIdentity::default()),
            tls: tls.clone(),
            pairing: Mutex::new(PairingCode::new(code.clone(), Instant::now())),
            tokens: Mutex::new(tokens),
            pair_attempts: Mutex::new(PairAttempts::new()),
            digests: Mutex::new(HashMap::new()),
            devices_path,
            artwork: Mutex::new(HashMap::new()),
            artwork_sizes: Mutex::new(HashMap::new()),
            lyrics: Mutex::new(HashMap::new()),
            credits: Mutex::new(HashMap::new()),
            credits_path: Mutex::new(None),
            artist_credits_path: Mutex::new(None),
            album_artist_checked: Mutex::new(HashSet::new()),
            album_metadata_tx: Mutex::new(Some(metadata_tx)),
            album_metadata_queued: Mutex::new(HashSet::new()),
            album_metadata_done: Mutex::new(HashSet::new()),
            album_metadata_retry_after: Mutex::new(HashMap::new()),
            recent_listening: RwLock::new(None),
            recent_listening_cache: Mutex::new(HashMap::new()),
            artist_profiles: RwLock::new(None),
            artist_portraits: RwLock::new(None),
            artist_relations_json: RwLock::new(None),
            artist_portrait_writer: RwLock::new(None),
            artist_backdrops: RwLock::new(None),
            seen_play_events: Mutex::new(SeenPlayEvents::default()),
            live_playback: Mutex::new(HashMap::new()),
            play_recorder: RwLock::new(None),
            playback_session_recorder: RwLock::new(None),
            rating_writer: RwLock::new(None),
            playlist_writer: RwLock::new(None),
            stopping: stop.clone(),
            transcodes: Mutex::new(HashMap::new()),
            diagnostics: Mutex::new(NetworkDiagnostics::default()),
        });

        let media_active = Arc::new(AtomicUsize::new(0));
        let mut threads: Vec<JoinHandle<()>> = Vec::new();
        for (listener_address, server) in &servers {
            let worker_server = server.clone();
            let worker_state = state.clone();
            let worker_stop = stop.clone();
            let worker_media = media_active.clone();
            let listener = *listener_address;
            let handle = match spawn_worker(
                worker_server,
                worker_state,
                worker_stop,
                worker_media,
                listener,
            ) {
                Ok(handle) => handle,
                Err(error) => {
                    stop.store(true, Ordering::Release);
                    for (address, server) in servers.drain(..) {
                        if let Some(server) = server.lock().unwrap().take() {
                            drop(server);
                            let target = if address.ip().is_unspecified() {
                                SocketAddr::from(([127, 0, 0, 1], address.port()))
                            } else {
                                address
                            };
                            let _ = TcpStream::connect_timeout(
                                &target,
                                std::time::Duration::from_millis(200),
                            );
                        }
                    }
                    for thread in threads.drain(..) {
                        let _ = thread.join();
                    }
                    return Err(error);
                }
            };
            threads.push(handle);
        }

        if let Ok(handle) = thread::Builder::new()
            .name("eternal-metadata".to_owned())
            .spawn({
                let state = state.clone();
                let stop = stop.clone();
                move || metadata_worker_loop(state, stop, metadata_rx)
            })
        {
            threads.push(handle);
        }

        let beacon_address = beacon_address(&addresses);
        let beacon = beacon_address
            .map(|address| start_beacon(address, state.clone(), stop.clone()))
            .flatten();
        Ok(Self {
            address,
            addresses,
            failures,
            state,
            stop,
            servers,
            threads,
            beacon,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Every address on which this host is actually listening.
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.addresses
    }

    pub fn listener_failures(&self) -> &[ListenerFailure] {
        &self.failures
    }

    /// Routes derived from the actual bound sockets. Loopback and wildcard
    /// listeners are deliberately not advertised to remote clients.
    pub fn local_routes(&self) -> Vec<String> {
        routes_for_addresses(&self.addresses)
    }

    pub fn diagnostics(&self) -> Vec<NetworkDiagnostic> {
        self.state.diagnostics.lock().unwrap().snapshot()
    }

    pub fn pairing_code(&self) -> String {
        let now = Instant::now();
        let mut pairing = self.state.pairing.lock().unwrap();
        if let Err(error) = pairing.refresh_if_expired(now) {
            eprintln!("[sync] could not rotate the pairing code: {error:#}");
            return "------".to_owned();
        }
        pairing.value.clone()
    }

    /// Seconds left on the current pairing code, or zero when it is unusable.
    pub fn pairing_code_seconds(&self) -> u64 {
        let now = Instant::now();
        let mut pairing = self.state.pairing.lock().unwrap();
        if let Err(error) = pairing.refresh_if_expired(now) {
            eprintln!("[sync] could not rotate the pairing code: {error:#}");
            return 0;
        }
        pairing.seconds_remaining(now)
    }

    /// Longest current pairing-rate-limit wait, for the desktop status panel.
    pub fn pairing_lockout_seconds(&self) -> u64 {
        self.state
            .pair_attempts
            .lock()
            .unwrap()
            .lockout_seconds(Instant::now())
    }

    /// Publish the stable host identity and derive the routes from active
    /// listeners. A route that is not backed by a bound socket is never
    /// advertised.
    pub fn set_identity(&self, id: String, route_key: String) {
        *self.state.identity.write().unwrap() = HostIdentity {
            id,
            route_key,
            routes: self.local_routes(),
        };
    }

    pub fn url(&self) -> String {
        let scheme = if self.address.ip().is_loopback() {
            "http"
        } else {
            "https"
        };
        format!("{scheme}://{}", self.address)
    }

    /// The certificate fingerprint a client must pin for this host.
    pub fn tls_fingerprint(&self) -> Option<&str> {
        self.state
            .tls
            .as_ref()
            .map(|identity| identity.fingerprint())
    }

    pub fn catalog(&self) -> Catalog {
        self.state.library.read().unwrap().catalog.clone()
    }

    /// Install or replace the host-owned artist profile source. A source owns
    /// its credentials, cache and rate limit; the server only serves answers.
    pub fn set_artist_profiles(&self, source: Arc<dyn ArtistProfileSource>) {
        *self.state.artist_profiles.write().unwrap() = Some(source);
    }

    /// Install the host-owned recent-listening source used by Home rankings.
    pub fn set_recent_listening_source(&self, source: Arc<dyn RecentListeningSource>) {
        *self.state.recent_listening.write().unwrap() = Some(source);
    }

    /// Install or replace the host-owned artist portrait source. The source
    /// owns its credentials, cache and pacing; the server only serves bytes.
    pub fn set_artist_portraits(&self, source: Arc<dyn ArtistPortraitSource>) {
        *self.state.artist_portraits.write().unwrap() = Some(source);
    }

    /// Install the destination that accepts an explicit portrait from a paired
    /// client. Portraits are served back through `set_artist_portraits`.
    pub fn set_artist_portrait_writer(&self, writer: Arc<dyn ArtistPortraitWriter>) {
        *self.state.artist_portrait_writer.write().unwrap() = Some(writer);
    }

    /// Install or replace the wide artist-backdrop source.
    pub fn set_artist_backdrops(&self, source: Arc<dyn ArtistBackdropSource>) {
        *self.state.artist_backdrops.write().unwrap() = Some(source);
    }

    /// Install or replace the exported artist-relations JSON path.
    pub fn set_artist_relations_json(&self, path: std::path::PathBuf) {
        *self.state.artist_relations_json.write().unwrap() = Some(path);
    }

    /// Install the recorder that receives completed plays from paired clients.
    pub fn set_play_recorder(&self, recorder: Arc<dyn PlayRecorder>) {
        *self.state.play_recorder.write().unwrap() = Some(recorder);
    }

    /// Install the recorder that receives paired live-session lifecycle events.
    pub fn set_playback_session_recorder(&self, recorder: Arc<dyn PlaybackSessionRecorder>) {
        *self.state.playback_session_recorder.write().unwrap() = Some(recorder);
    }

    /// Currently active paired playback sessions, with stale entries expired.
    pub fn live_playback_sessions(&self) -> Vec<LivePlaybackSession> {
        let mut expired = self.state.prune_live_playback(Instant::now());
        expired.retain(|event| matches!(event, PlaybackSessionEvent::Ended(_)));
        self.state.emit_playback_events(expired);
        let mut sessions: Vec<LivePlaybackSession> = self
            .state
            .live_playback
            .lock()
            .unwrap()
            .values()
            .map(|entry| entry.session.clone())
            .collect();
        sessions.sort_by(|left, right| {
            right
                .updated_at_ms
                .cmp(&left.updated_at_ms)
                .then_with(|| left.session_id.cmp(&right.session_id))
        });
        sessions
    }

    pub fn set_rating_writer(&self, writer: Arc<dyn RatingWriter>) {
        *self.state.rating_writer.write().unwrap() = Some(writer);
    }

    pub fn set_playlist_writer(&self, writer: Arc<dyn PlaylistWriter>) {
        *self.state.playlist_writer.write().unwrap() = Some(writer);
    }

    /// Load and enable the on-disk MusicBrainz credits cache.
    ///
    /// The cache preserves completed answers across host restarts. Provider
    /// errors and busy replies stay uncached so a later retry can succeed.
    pub fn set_credits_cache_path(&self, path: PathBuf) {
        let loaded = load_credits_cache(&path);
        {
            let mut credits = self.state.credits.lock().unwrap();
            for (key, reply) in loaded.entries {
                credits.entry(key).or_insert(reply);
            }
        }
        *self.state.album_artist_checked.lock().unwrap() = loaded.album_artist_checked;
        let now_ms = unix_now_ms();
        *self.state.album_metadata_retry_after.lock().unwrap() = loaded
            .album_retry_after_unix_ms
            .into_iter()
            .filter(|(_, until)| *until > now_ms)
            .collect();
        if loaded.cooldown_until_unix_ms > 0 {
            musicbrainz_restore_cooldown_until_unix_ms(loaded.cooldown_until_unix_ms);
        }
        let artist_path = path
            .parent()
            .map(|parent| parent.join("artist-credits.json"));
        *self.state.artist_credits_path.lock().unwrap() = artist_path;
        *self.state.credits_path.lock().unwrap() = Some(path);
    }

    /// Queue background album metadata for the album containing a catalog id.
    /// No-op until the host has a persistent credits cache configured.
    pub fn prefetch_track_metadata(&self, catalog_id: &str) {
        let track = {
            let library = self.state.library.read().unwrap();
            library
                .catalog
                .tracks
                .iter()
                .find(|track| track.id == catalog_id)
                .cloned()
        };
        if let Some(track) = track {
            request_track_metadata(&self.state, &track);
        }
    }

    /// Rename the advertised library without interrupting streams or pairings.
    pub fn rename_library(&self, name: &str) {
        let mut library = self.state.library.write().unwrap();
        library.catalog.library = name.to_owned();
        library.catalog.revision = library.catalog.revision.saturating_add(1);
    }

    /// Refresh library contents without rotating the pairing code or closing
    /// the listener. Existing authenticated clients keep their access.
    pub fn replace_library(&self, library: SyncLibrary) {
        let mut library = library;
        let mut current = self.state.library.write().unwrap();
        let artwork_changed = library.artwork_signature() != current.artwork_signature();
        library.catalog.revision = current.catalog.revision.saturating_add(1);
        library.catalog.artwork_revision = current.catalog.artwork_revision;
        *current = library;
        drop(current);
        self.state.digests.lock().unwrap().clear();
        self.state.album_metadata_queued.lock().unwrap().clear();
        self.state.album_metadata_done.lock().unwrap().clear();
        if artwork_changed {
            self.clear_artwork();
        }
    }

    /// Drop extracted and resized artwork after an artwork source change.
    /// Ordinary library updates keep these caches; `replace_library` is called
    /// for play counts and other edits that do not alter any image.
    pub fn clear_artwork(&self) {
        {
            let mut library = self.state.library.write().unwrap();
            library.catalog.artwork_revision = library.catalog.artwork_revision.saturating_add(1);
        }
        self.state.artwork.lock().unwrap().clear();
        self.state.artwork_sizes.lock().unwrap().clear();
    }

    /// Per-device offline counts reported by paired clients, keyed by device name.
    pub fn device_downloads(&self) -> HashMap<String, DeviceDownloadSummary> {
        self.state
            .devices_path
            .as_ref()
            .map(|path| {
                load_device_download_summaries(&path.with_file_name("device-downloads.json"))
            })
            .unwrap_or_default()
    }

    /// Saved offline counts remain visible while sharing is stopped.
    pub fn saved_device_downloads() -> HashMap<String, DeviceDownloadSummary> {
        default_devices_path()
            .map(|path| {
                load_device_download_summaries(&path.with_file_name("device-downloads.json"))
            })
            .unwrap_or_default()
    }

    /// Saved pairings remain manageable while sharing is stopped.
    pub fn saved_devices() -> Vec<PairedDevice> {
        default_devices_path()
            .map(|path| {
                load_devices(&path)
                    .into_iter()
                    .map(|(id, name)| PairedDevice { id, name })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn revoke_saved_device(id: &str) -> Result<bool> {
        let path = default_devices_path()
            .ok_or_else(|| anyhow::anyhow!("No configuration directory available"))?;
        let mut tokens = load_devices(&path);
        if tokens.remove(id).is_none() {
            return Ok(false);
        }
        save_devices(&path, &tokens)?;
        Ok(true)
    }

    /// The paired-device names shown in the desktop's network panel. Live
    /// presence is not tracked; this is the persisted pairing list.
    pub fn devices(&self) -> Vec<PairedDevice> {
        let tokens = self.state.tokens.lock().unwrap();
        let mut devices: Vec<PairedDevice> = tokens
            .iter()
            .map(|(hash, name)| PairedDevice {
                id: hash.clone(),
                name: name.clone(),
            })
            .collect();
        devices.sort_by(|left, right| left.name.cmp(&right.name));
        devices
    }

    /// Persist a revocation before changing live access. A failed write leaves
    /// both the running host and the on-disk pairing unchanged.
    pub fn revoke_device(&self, id: &str) -> Result<bool> {
        let mut tokens = self.state.tokens.lock().unwrap();
        if !tokens.contains_key(id) {
            return Ok(false);
        }
        let mut updated = tokens.clone();
        updated.remove(id);
        if let Some(path) = &self.state.devices_path {
            save_devices(path, &updated)?;
        }
        *tokens = updated;
        Ok(true)
    }

    pub fn wait(mut self) {
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Drop for SyncServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // tiny_http owns an accept thread per listener. Dropping each Server
        // sets its close flag and tries to wake that thread by connecting to the
        // bound address; that self-connect fails when the listener is bound to
        // 0.0.0.0 on Windows. Wake the loopback address after each drop so the
        // accept thread can exit and release the port before the next Start.
        for (wake, server) in self.servers.drain(..) {
            if let Some(server) = server.lock().unwrap().take() {
                drop(server);
                let target = if wake.ip().is_unspecified() {
                    std::net::SocketAddr::from(([127, 0, 0, 1], wake.port()))
                } else {
                    wake
                };
                let _ = std::net::TcpStream::connect_timeout(
                    &target,
                    std::time::Duration::from_millis(200),
                );
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        if let Some(thread) = self.beacon.take() {
            let _ = thread.join();
        }
    }
}

fn request_id(request: &Request) -> String {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv("X-Eternal-Request-Id"))
        .map(|header| sanitized_request_id(header.value.as_str()))
        .unwrap_or_else(|| sanitized_request_id(""))
}

fn record_for(
    request: &Request,
    state: &State,
    request_id: &str,
    listener: SocketAddr,
    status: Option<u16>,
    stage: &str,
    detail: &str,
) {
    let path = request.url().split('?').next().unwrap_or("").to_owned();
    let method = request.method().as_str().to_owned();
    let remote = request
        .remote_addr()
        .map(|address| address.to_string())
        .unwrap_or_default();
    state.diagnostics.lock().unwrap().record(NetworkDiagnostic {
        at_ms: diagnostic_now_ms(),
        request_id: request_id.to_owned(),
        listener: listener.to_string(),
        remote,
        method,
        path,
        status,
        stage: stage.to_owned(),
        detail: detail.to_owned(),
    });
}

/// Read at most `limit` bytes. The extra byte distinguishes an oversized body
/// from one that exactly fills the budget, so a declared or streamed length
/// cannot force an unbounded allocation.
fn read_bounded_body(request: &mut Request, limit: usize) -> Result<Vec<u8>, &'static str> {
    let mut body = Vec::new();
    match request
        .as_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut body)
    {
        Ok(_) if body.len() <= limit => Ok(body),
        Ok(_) => Err("too_large"),
        Err(_) => Err("read_failed"),
    }
}

fn handle_request(mut request: Request, state: &State, listener: SocketAddr) {
    let (path, query) = request
        .url()
        .split_once('?')
        .map(|(path, query)| (path.to_owned(), query.to_owned()))
        .unwrap_or_else(|| (request.url().to_owned(), String::new()));
    let request_id = request_id(&request);
    record_for(&request, state, &request_id, listener, None, "request", "");
    let quality = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("quality="))
        .unwrap_or("original");
    let method = request.method().clone();
    if path == "/api/v1/ping" && method == Method::Get {
        let identity = state.identity.read().unwrap().clone();
        respond_json(
            request,
            200,
            &PingResponse {
                service: SERVICE,
                protocol: PROTOCOL,
                version: VERSION,
                capabilities: CAPABILITIES,
                host_id: identity.id,
                routes: identity.routes,
                tls_fingerprint: tls_fingerprint(state),
            },
        );
        return;
    }
    if path == "/api/v1/pair" && method == Method::Post {
        let peer = request.remote_addr().map(|address| address.ip());
        if let Some(ip) = peer {
            let mut attempts = state.pair_attempts.lock().unwrap();
            if !attempts.allowed(ip, Instant::now()) {
                let retry_after = attempts.retry_after_seconds(ip, Instant::now());
                drop(attempts);
                respond_too_many(request, retry_after);
                return;
            }
        }
        let body = match read_bounded_body(&mut request, MAX_PAIR_BODY) {
            Ok(body) => body,
            Err(reason) => {
                if let Some(ip) = peer {
                    state
                        .pair_attempts
                        .lock()
                        .unwrap()
                        .record_failure(ip, Instant::now());
                }
                if reason == "too_large" {
                    respond_text(request, 413, "the pairing request is too large");
                } else {
                    respond_text(request, 400, "the pairing request could not be read");
                }
                return;
            }
        };
        let pair: PairRequest = match serde_json::from_slice(&body) {
            Ok(pair) => pair,
            Err(_) => {
                if let Some(ip) = peer {
                    state
                        .pair_attempts
                        .lock()
                        .unwrap()
                        .record_failure(ip, Instant::now());
                }
                respond_text(request, 400, "the pairing request is not valid JSON");
                return;
            }
        };
        let now = Instant::now();
        {
            let mut pairing = state.pairing.lock().unwrap();
            if let Err(error) = pairing.refresh_if_expired(now) {
                drop(pairing);
                respond_text(
                    request,
                    500,
                    &format!("the pairing code could not be refreshed: {error:#}"),
                );
                return;
            }
            if pair.code.trim() != pairing.value {
                pairing.failures += 1;
                let rotated = pairing.failures >= PAIR_CODE_ROTATE_AFTER_FAILURES;
                if rotated {
                    if let Err(error) = pairing.rotate(now) {
                        eprintln!("[sync] could not rotate the pairing code: {error:#}");
                    }
                }
                drop(pairing);
                if let Some(ip) = peer {
                    state
                        .pair_attempts
                        .lock()
                        .unwrap()
                        .record_failure(ip, Instant::now());
                }
                respond_text(
                    request,
                    401,
                    if rotated {
                        "the pairing code is wrong; the desktop has a new code"
                    } else {
                        "the pairing code is wrong"
                    },
                );
                return;
            }
        }
        if let Some(protocol) = pair.client_protocol {
            if protocol != PROTOCOL {
                respond_text(
                    request,
                    409,
                    &format!(
                        "This desktop speaks sync protocol {PROTOCOL}; the app speaks {protocol}. Update one side before pairing."
                    ),
                );
                return;
            }
        }
        let token = match random_token() {
            Ok(token) => token,
            Err(error) => {
                respond_text(request, 500, &format!("could not issue a token: {error:#}"));
                return;
            }
        };
        let name = if pair.device_name.trim().is_empty() {
            "unnamed device".to_owned()
        } else {
            pair.device_name.trim().to_owned()
        };
        let client_version = if pair.client_version.trim().is_empty() {
            "unknown version".to_owned()
        } else {
            pair.client_version.trim().to_owned()
        };
        eprintln!("[sync] paired {name} (client {client_version})");
        if let Some(ip) = peer {
            state.pair_attempts.lock().unwrap().record_success(ip);
        }
        if let Err(error) = state.pairing.lock().unwrap().rotate(Instant::now()) {
            eprintln!("[sync] could not rotate the pairing code after pairing: {error:#}");
        }
        {
            let mut tokens = state.tokens.lock().unwrap();
            tokens.insert(token_hash(&token), name.clone());
            if let Some(path) = &state.devices_path {
                if let Err(error) = save_devices(path, &tokens) {
                    eprintln!("[sync] could not save paired devices: {error:#}");
                }
            }
        }
        let identity = state.identity.read().unwrap().clone();
        respond_json(
            request,
            200,
            &PairResponse {
                token,
                host_version: VERSION,
                protocol: PROTOCOL,
                capabilities: CAPABILITIES,
                host_id: identity.id,
                route_key: identity.route_key,
                routes: identity.routes,
                tls_fingerprint: tls_fingerprint(state),
            },
        );
        return;
    }
    if path.starts_with("/api/v1/app/") && !dev_host_updates_enabled() {
        respond_text(request, 404, "not found");
        return;
    }
    #[cfg(feature = "dev-host-updates")]
    if dev_host_updates_enabled() && path == "/api/v1/app/android.version" && method == Method::Get
    {
        let apk = configured_apk();
        let apk_configured = apk.as_deref().is_some_and(|path| path.is_file());
        // Gradle writes the current package metadata beside the APK. Read it
        // on each request so a build made while the desktop is already running
        // is advertised without restarting the host.
        let built_version = apk.as_deref().and_then(|path| gradle_apk_version(path));
        let (version_code, version_name) = built_version.unwrap_or_else(|| {
            (
                std::env::var("ETERNAL_APK_VERSION_CODE")
                    .ok()
                    .and_then(|value| value.trim().parse::<u64>().ok())
                    .unwrap_or(0),
                std::env::var("ETERNAL_APK_VERSION_NAME").unwrap_or_default(),
            )
        });
        respond_json(
            request,
            200,
            &serde_json::json!({
                "available": apk_configured && version_code > 0,
                "version_code": version_code,
                "version_name": version_name,
            }),
        );
        return;
    }
    if !authorized(&request, state) {
        record_for(
            &request,
            state,
            &request_id,
            listener,
            Some(401),
            "authorization",
            "missing or invalid bearer token",
        );
        respond_text(request, 401, "pair with the desktop first");
        return;
    }
    #[cfg(feature = "dev-host-updates")]
    if dev_host_updates_enabled() && path == "/api/v1/app/android.apk" && method == Method::Get {
        // Resolve the package the same way the version endpoint does: the
        // explicit `ETERNAL_APK` override first, then the Gradle output in the
        // repository checkout. Requiring only the environment variable meant a
        // shortcut-launched desktop advertised an update and then returned 404
        // for the download itself.
        let Some(path) = configured_apk() else {
            respond_text(
                request,
                404,
                "no Android package is configured on this host",
            );
            return;
        };
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => metadata,
            _ => {
                respond_text(
                    request,
                    404,
                    "no Android package is configured on this host",
                );
                return;
            }
        };
        if metadata.len() > MAX_APK_BYTES {
            respond_text(request, 413, "the Android package is too large to serve");
            return;
        }
        let Ok(file) = File::open(&path) else {
            respond_text(request, 404, "the Android package could not be opened");
            return;
        };
        let response = Response::from_file(file)
            .with_status_code(StatusCode(200))
            .with_header(header(
                "Content-Type",
                "application/vnd.android.package-archive",
            ))
            .with_header(header(
                "Content-Disposition",
                "attachment; filename=\"eternal.apk\"",
            ))
            .with_header(header("Content-Length", &metadata.len().to_string()));
        let _ = request.respond(response);
        return;
    }
    if path == "/api/v1/diagnostics" && method == Method::Get {
        respond_json(request, 200, &state.diagnostics.lock().unwrap().snapshot());
        return;
    }
    if path == "/api/v1/status" && method == Method::Get {
        let library = state.library.read().unwrap();
        let identity = state.identity.read().unwrap().clone();
        respond_json(
            request,
            200,
            &serde_json::json!({
                "revision": library.catalog.revision,
                "artwork_revision": library.catalog.artwork_revision,
                "library": library.catalog.library,
                "computer": library.catalog.computer,
                "host_id": identity.id,
                "route_key": identity.route_key,
                "routes": identity.routes,
                "tls_fingerprint": tls_fingerprint(state),
            }),
        );
        return;
    }
    if path == "/api/v1/catalog" && method == Method::Get {
        let catalog = state.library.read().unwrap().catalog.clone();
        respond_json(request, 200, &catalog);
        return;
    }
    if path == "/api/v1/home/popular-albums" && method == Method::Get {
        let days = match query_parameter(&query, "days") {
            Some(value) => match value.parse::<u32>() {
                Ok(days) if (1..=3_650).contains(&days) => days,
                _ => {
                    respond_text(request, 400, "days must be between 1 and 3650");
                    return;
                }
            },
            None => 30,
        };
        let Some(source) = state.recent_listening.read().unwrap().clone() else {
            respond_json(
                request,
                200,
                &serde_json::json!({
                    "status": "unsupported",
                    "days": days,
                    "tracks": [],
                }),
            );
            return;
        };
        let now = Instant::now();
        let counts = {
            let mut cache = state.recent_listening_cache.lock().unwrap();
            match cache.get(&days) {
                Some((recorded, rows))
                    if now.saturating_duration_since(*recorded) < Duration::from_secs(10) =>
                {
                    rows.clone()
                }
                _ => {
                    let rows = source.recent_entry_plays(days);
                    cache.insert(days, (now, rows.clone()));
                    rows
                }
            }
        };
        let catalog_ids: HashSet<String> = {
            let library = state.library.read().unwrap();
            library
                .catalog
                .tracks
                .iter()
                .map(|track| track.id.clone())
                .collect()
        };
        let tracks = counts
            .into_iter()
            .filter(|(id, plays)| *plays > 0 && catalog_ids.contains(id))
            .map(|(id, plays)| serde_json::json!({"id": id, "plays": plays}))
            .collect::<Vec<_>>();
        respond_json(
            request,
            200,
            &serde_json::json!({
                "status": "ok",
                "days": days,
                "tracks": tracks,
            }),
        );
        return;
    }
    if path == "/api/v1/artist" && method == Method::Get {
        let name = query_parameter(&query, "name").unwrap_or_default();
        if name.trim().is_empty() {
            respond_text(request, 400, "the artist name is required");
            return;
        }
        let source = state.artist_profiles.read().unwrap().clone();
        let reply = match source {
            Some(source) => source.lookup(&name),
            None => ArtistProfileReply {
                status: "disabled".to_owned(),
                message: "Artist information is not configured on this desktop.".to_owned(),
                attribution: String::new(),
                ..ArtistProfileReply::default()
            },
        };
        respond_json(request, 200, &reply);
        return;
    }
    if path == "/api/v1/artist-relations" && method == Method::Get {
        let name = query_parameter(&query, "name").unwrap_or_default();
        let path = state.artist_relations_json.read().unwrap().clone();
        let Some(path) = path else {
            respond_json(
                request,
                200,
                &serde_json::json!({"status":"disabled","relations":[]}),
            );
            return;
        };
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|_| "{\"relations\":[]}".to_owned());
        let mut value: serde_json::Value =
            serde_json::from_str(&text).unwrap_or_else(|_| serde_json::json!({"relations":[]}));
        if !name.trim().is_empty() {
            let needle = name.trim().to_ascii_lowercase();
            if let Some(items) = value.get("relations").and_then(|v| v.as_array()).cloned() {
                let filtered: Vec<serde_json::Value> = items
                    .into_iter()
                    .filter(|item| {
                        let subject = item
                            .get("subject_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_ascii_lowercase();
                        let related = item
                            .get("related_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_ascii_lowercase();
                        subject == needle || related == needle
                    })
                    .collect();
                value = serde_json::json!({"status":"ok","relations":filtered});
            }
        } else if value.get("status").is_none() {
            value["status"] = serde_json::json!("ok");
        }
        respond_json(request, 200, &value);
        return;
    }
    if path == "/api/v1/artist/portrait" && method == Method::Post {
        let name = query_parameter(&query, "name").unwrap_or_default();
        if name.trim().is_empty() {
            respond_text(request, 400, "the artist name is required");
            return;
        }
        let token = request
            .headers()
            .iter()
            .find(|header| header.field.equiv("Authorization"))
            .and_then(|header| header.value.as_str().strip_prefix("Bearer "))
            .map(str::trim)
            .map(token_hash);
        let authorized = token
            .and_then(|hash| state.tokens.lock().unwrap().get(&hash).cloned())
            .is_some();
        if !authorized {
            respond_text(request, 401, "unauthorized");
            return;
        }
        let body = match read_bounded_body(&mut request, MAX_ARTIST_PORTRAIT_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    "the artist portrait could not be read",
                );
                return;
            }
        };
        if body.is_empty() {
            respond_text(request, 400, "the artist portrait is empty");
            return;
        }
        let writer = state.artist_portrait_writer.read().unwrap().clone();
        let Some(writer) = writer else {
            respond_text(request, 503, "artist portrait uploads are not configured");
            return;
        };
        match writer.store(&name, &body) {
            Ok(()) => {
                // Bump both revisions so paired clients refresh the catalog and
                // their host-portrait cache after a new local override.
                if let Ok(mut library) = state.library.write() {
                    library.catalog.revision = library.catalog.revision.saturating_add(1);
                    library.catalog.artwork_revision =
                        library.catalog.artwork_revision.saturating_add(1) & 0x7FFF_FFFF_FFFF_FFFF;
                }
                respond_json(request, 200, &serde_json::json!({ "status": "ok" }))
            }
            Err(error) => respond_text(request, 400, &error),
        }
        return;
    }
    if path == "/api/v1/artist/portrait" && method == Method::Get {
        let name = query_parameter(&query, "name").unwrap_or_default();
        if name.trim().is_empty() {
            respond_text(request, 400, "the artist name is required");
            return;
        }
        let allow_fetch = query_parameter(&query, "cached")
            .map(|value| value != "1" && !value.eq_ignore_ascii_case("true"))
            .unwrap_or(true);
        let source = state.artist_portraits.read().unwrap().clone();
        let portrait = source.and_then(|source| source.lookup(&name, allow_fetch));
        match portrait {
            Some(portrait) => {
                let response = Response::from_data(portrait.bytes.as_ref().clone())
                    .with_status_code(StatusCode(200))
                    .with_header(header("Content-Type", portrait.mime))
                    .with_header(header("X-Eternal-Artwork-Source", &portrait.source))
                    .with_header(header("Cache-Control", "private, max-age=86400"));
                let _ = request.respond(response);
            }
            None => respond_text(request, 404, "no artist portrait is available"),
        }
        return;
    }
    if path == "/api/v1/artist/backdrop" && method == Method::Get {
        let name = query_parameter(&query, "name").unwrap_or_default();
        if name.trim().is_empty() {
            respond_text(request, 400, "the artist name is required");
            return;
        }
        let allow_fetch = query_parameter(&query, "cached")
            .map(|value| value != "1" && !value.eq_ignore_ascii_case("true"))
            .unwrap_or(true);
        let source = state.artist_backdrops.read().unwrap().clone();
        let backdrop = source.and_then(|source| source.lookup(&name, allow_fetch));
        match backdrop {
            Some(backdrop) => {
                let response = Response::from_data(backdrop.bytes.as_ref().clone())
                    .with_status_code(StatusCode(200))
                    .with_header(header("Content-Type", backdrop.mime))
                    .with_header(header("X-Eternal-Artwork-Source", &backdrop.source))
                    .with_header(header("Cache-Control", "private, max-age=86400"));
                let _ = request.respond(response);
            }
            None => respond_text(request, 404, "no artist backdrop is available"),
        }
        return;
    }
    if path == "/api/v1/device-downloads" && method == Method::Post {
        let body = match read_bounded_body(&mut request, MAX_CONTROL_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    "the device download list could not be read",
                );
                return;
            }
        };
        let update: DeviceDownloadsRequest = match serde_json::from_slice(&body) {
            Ok(update) => update,
            Err(_) => {
                respond_text(request, 400, "the device download list is not valid JSON");
                return;
            }
        };
        if update.downloads.len() > 20_000
            || update.subscriptions.len() > 2_000
            || update
                .downloads
                .iter()
                .chain(update.subscriptions.iter())
                .any(|id| id.len() > 256)
        {
            respond_text(request, 400, "the device download list is too large");
            return;
        }
        let token = request
            .headers()
            .iter()
            .find(|header| header.field.equiv("Authorization"))
            .and_then(|header| header.value.as_str().strip_prefix("Bearer "))
            .map(str::trim)
            .map(token_hash);
        let name = token.and_then(|hash| state.tokens.lock().unwrap().get(&hash).cloned());
        let Some(name) = name else {
            respond_text(request, 401, "unauthorized");
            return;
        };
        if let Some(devices) = &state.devices_path {
            let downloads_path = devices.with_file_name("device-downloads.json");
            let mut all: HashMap<String, DeviceDownloads> = std::fs::read(&downloads_path)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            all.insert(
                name.clone(),
                DeviceDownloads {
                    downloads: update
                        .downloads
                        .into_iter()
                        .filter(|id| !id.starts_with("local:"))
                        .collect(),
                    subscriptions: update.subscriptions,
                },
            );
            if let Err(error) = save_device_downloads(&downloads_path, &all) {
                eprintln!("[sync] could not save device downloads: {error:#}");
                respond_text(request, 500, "the device download list could not be saved");
                return;
            }
        }
        respond_json(request, 200, &serde_json::json!({ "status": "ok" }));
        return;
    }
    if path == "/api/v1/play" && method == Method::Post {
        let body = match read_bounded_body(&mut request, MAX_CONTROL_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    if reason == "too_large" {
                        "the play event is too large"
                    } else {
                        "the play event could not be read"
                    },
                );
                return;
            }
        };
        let play: PlayRequest = match serde_json::from_slice(&body) {
            Ok(play) => play,
            Err(_) => {
                respond_text(request, 400, "the play event is not valid JSON");
                return;
            }
        };
        let event_id = match normalized_optional_text(play.event_id.as_deref(), MAX_EVENT_ID_LEN) {
            Ok(value) => value,
            Err(()) => {
                respond_text(request, 400, "the play event identity is invalid");
                return;
            }
        };
        let playback_session_id =
            match normalized_optional_text(play.playback_session_id.as_deref(), MAX_EVENT_ID_LEN) {
                Ok(value) => value,
                Err(()) => {
                    respond_text(request, 400, "the playback session identity is invalid");
                    return;
                }
            };
        let device_id = match normalized_optional_text(play.device_id.as_deref(), MAX_DEVICE_ID_LEN)
        {
            Ok(value) => value,
            Err(()) => {
                respond_text(request, 400, "the play event device is invalid");
                return;
            }
        };
        let requested_library =
            match normalized_optional_text(play.library_id.as_deref(), MAX_EVENT_ID_LEN) {
                Ok(value) => value,
                Err(()) => {
                    respond_text(request, 400, "the play event library is invalid");
                    return;
                }
            };
        let platform = match normalized_optional_text(play.platform.as_deref(), 32) {
            Ok(Some(value)) => match value.as_str() {
                "desktop" | "mobile" | "tv" | "unknown" => Some(value),
                _ => {
                    respond_text(request, 400, "the play event platform is invalid");
                    return;
                }
            },
            Ok(None) => None,
            Err(()) => {
                respond_text(request, 400, "the play event platform is invalid");
                return;
            }
        };
        let local_offset_minutes = match play.local_offset_minutes {
            Some(value) if (-16 * 60..=16 * 60).contains(&value) => Some(value),
            Some(_) => {
                respond_text(request, 400, "the play event local offset is invalid");
                return;
            }
            None => None,
        };
        let audible_ms = match play.audible_ms {
            Some(value) if value <= 7 * 24 * 60 * 60 * 1000 => Some(value),
            Some(_) => {
                respond_text(request, 400, "the play event audible time is invalid");
                return;
            }
            None => None,
        };
        let duration_ms = match play.duration_ms {
            Some(value) if value <= 48 * 60 * 60 * 1000 => Some(value),
            Some(_) => {
                respond_text(request, 400, "the play event duration is invalid");
                return;
            }
            None => None,
        };
        let source_detail = match normalized_optional_text(play.source_detail.as_deref(), 64) {
            Ok(value) => value,
            Err(()) => {
                respond_text(request, 400, "the play event source is invalid");
                return;
            }
        };
        let app_version = match normalized_optional_text(play.app_version.as_deref(), 64) {
            Ok(value) => value,
            Err(()) => {
                respond_text(request, 400, "the play event app version is invalid");
                return;
            }
        };
        let (catalog_library, track_id, catalog_track) = {
            let library = state.library.read().unwrap();
            let library_name = library.catalog.library.clone();
            let track_id = library
                .sources
                .get(&play.track_id)
                .and_then(|source| source.track_id);
            let catalog_track = library
                .catalog
                .tracks
                .iter()
                .find(|track| track.id == play.track_id)
                .cloned();
            (library_name, track_id, catalog_track)
        };
        if let Some(requested) = requested_library {
            if requested != catalog_library {
                respond_text(
                    request,
                    409,
                    "the play event belongs to a different library",
                );
                return;
            }
        }
        let Some(track_id) = track_id else {
            respond_text(request, 404, "unknown track");
            return;
        };
        let recorder = state.play_recorder.read().unwrap().clone();
        let Some(recorder) = recorder else {
            respond_text(
                request,
                503,
                "play recording is not configured on this host",
            );
            return;
        };
        let now = diagnostic_now_ms();
        let played_at = play
            .played_at
            .filter(|value| valid_client_timestamp(*value, now));
        if let Some(event_id) = &event_id {
            let host_id = state.identity.read().unwrap().id.clone();
            // Event identity is global per host/library. Two genuine listens
            // always carry different client-generated IDs, while a retry or a
            // conflicting payload under one ID must stay a single listen.
            let key = format!("{host_id}\0{catalog_library}\0{event_id}");
            if !state.seen_play_events.lock().unwrap().insert(key) {
                respond_text(request, 202, "play already recorded");
                return;
            }
        }
        recorder.record(PlayEvent {
            catalog_id: play.track_id,
            track_id: Some(track_id),
            event_id,
            playback_session_id,
            played_at,
            device_id,
            library_id: catalog_library,
            platform,
            local_offset_minutes,
            audible_ms,
            duration_ms,
            source_detail,
            app_version,
        });
        if let Some(track) = catalog_track.as_ref() {
            request_track_metadata(state, track);
        }
        respond_text(request, 202, "play recorded");
        return;
    }
    if path == "/api/v1/playback/start" && method == Method::Post {
        let Some((owner_hash, owner_name)) = authenticated_presence_owner(&request, state) else {
            respond_text(request, 401, "pair with the desktop first");
            return;
        };
        let body = match read_bounded_body(&mut request, MAX_CONTROL_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    if reason == "too_large" {
                        "the playback session is too large"
                    } else {
                        "the playback session could not be read"
                    },
                );
                return;
            }
        };
        let start: PlaybackStartRequest = match serde_json::from_slice(&body) {
            Ok(start) => start,
            Err(_) => {
                respond_text(request, 400, "the playback session is not valid JSON");
                return;
            }
        };
        let session_id =
            match normalized_optional_text(Some(start.session_id.as_str()), MAX_EVENT_ID_LEN) {
                Ok(Some(value)) => value,
                _ => {
                    respond_text(request, 400, "the playback session identity is invalid");
                    return;
                }
            };
        let catalog_id =
            match normalized_optional_text(Some(start.track_id.as_str()), MAX_EVENT_ID_LEN) {
                Ok(Some(value)) => value,
                _ => {
                    respond_text(request, 400, "the playback track identity is invalid");
                    return;
                }
            };
        let requested_library =
            match normalized_optional_text(start.library_id.as_deref(), MAX_EVENT_ID_LEN) {
                Ok(value) => value,
                Err(()) => {
                    respond_text(request, 400, "the playback library is invalid");
                    return;
                }
            };
        let device_id =
            match normalized_optional_text(start.device_id.as_deref(), MAX_DEVICE_ID_LEN) {
                Ok(value) => value,
                Err(()) => {
                    respond_text(request, 400, "the playback device is invalid");
                    return;
                }
            };
        let platform = match normalized_optional_text(start.platform.as_deref(), 32) {
            Ok(Some(value)) => match value.as_str() {
                "desktop" | "mobile" | "tv" | "unknown" => Some(value),
                _ => {
                    respond_text(request, 400, "the playback platform is invalid");
                    return;
                }
            },
            Ok(None) => None,
            Err(()) => {
                respond_text(request, 400, "the playback platform is invalid");
                return;
            }
        };
        if start
            .local_offset_minutes
            .is_some_and(|value| !(-16 * 60..=16 * 60).contains(&value))
        {
            respond_text(request, 400, "the playback local offset is invalid");
            return;
        }
        if start
            .duration_ms
            .is_some_and(|value| value > 48 * 60 * 60 * 1000)
        {
            respond_text(request, 400, "the playback duration is invalid");
            return;
        }
        let source_detail = match normalized_optional_text(start.source_detail.as_deref(), 64) {
            Ok(value) => value,
            Err(()) => {
                respond_text(request, 400, "the playback source is invalid");
                return;
            }
        };
        let app_version = match normalized_optional_text(start.app_version.as_deref(), 64) {
            Ok(value) => value,
            Err(()) => {
                respond_text(request, 400, "the playback app version is invalid");
                return;
            }
        };
        let now_ms = diagnostic_now_ms();
        let played_at = start
            .played_at
            .filter(|value| valid_client_timestamp(*value, now_ms));
        if start.played_at.is_some() && played_at.is_none() {
            respond_text(request, 400, "the playback start time is invalid");
            return;
        }
        let (library_name, track_id, catalog_track) = {
            let library = state.library.read().unwrap();
            let track_id = library
                .sources
                .get(&catalog_id)
                .and_then(|source| source.track_id);
            let catalog_track = library
                .catalog
                .tracks
                .iter()
                .find(|track| track.id == catalog_id)
                .cloned();
            (library.catalog.library.clone(), track_id, catalog_track)
        };
        if requested_library
            .as_deref()
            .is_some_and(|library| library != library_name)
        {
            respond_text(
                request,
                409,
                "the playback session belongs to a different library",
            );
            return;
        }
        let Some(catalog_track) = catalog_track else {
            respond_text(request, 404, "unknown track");
            return;
        };
        let Some(track_id) = track_id else {
            respond_text(request, 404, "unknown track");
            return;
        };
        let now = Instant::now();
        let mut events = state.prune_live_playback(now);
        let key = playback_presence_key(&owner_hash, &session_id);
        let mut conflict = false;
        let mut already_active = false;
        {
            let mut map = state.live_playback.lock().unwrap();
            if let Some(existing) = map.get_mut(&key) {
                if existing.catalog_id == catalog_id {
                    existing.last_seen = now;
                    existing.last_seen_ms = now_ms;
                    existing.session.updated_at_ms = now_ms;
                    existing.session.state = "playing".to_owned();
                    already_active = true;
                } else {
                    conflict = true;
                }
            } else {
                let other_keys: Vec<String> = map
                    .iter()
                    .filter(|(other_key, entry)| {
                        entry.owner_hash == owner_hash && other_key.as_str() != key.as_str()
                    })
                    .map(|(other_key, _)| other_key.clone())
                    .collect();
                for other_key in other_keys {
                    if let Some(entry) = map.remove(&other_key) {
                        let ended_at_ms = entry.last_seen_ms;
                        events.push(playback_end_event(entry, ended_at_ms, "advanced"));
                    }
                }
                let artist = if catalog_track.display_artist.trim().is_empty() {
                    catalog_track.artist.clone()
                } else {
                    catalog_track.display_artist.clone()
                };
                let started_at_ms = played_at.unwrap_or(now_ms);
                let live = LivePlaybackSession {
                    session_id: session_id.clone(),
                    device_id: device_id.clone(),
                    device_name: owner_name.clone(),
                    track_id: catalog_id.clone(),
                    title: catalog_track.title.clone(),
                    artist,
                    album: catalog_track.album.clone(),
                    library_id: library_name.clone(),
                    platform: platform.clone().unwrap_or_else(|| "unknown".to_owned()),
                    state: "playing".to_owned(),
                    position_ms: 0,
                    audible_ms: 0,
                    duration_ms: start.duration_ms.or(catalog_track.duration_ms),
                    started_at_ms: Some(started_at_ms),
                    updated_at_ms: now_ms,
                    local_offset_minutes: start.local_offset_minutes,
                    source_detail: source_detail.clone(),
                    app_version: app_version.clone(),
                };
                events.push(PlaybackSessionEvent::Started(PlaybackSessionStart {
                    session_id: session_id.clone(),
                    catalog_id: catalog_id.clone(),
                    track_id: Some(track_id),
                    device_id: device_id.clone(),
                    device_name: owner_name.clone(),
                    started_at_ms: Some(started_at_ms),
                    platform: platform.clone(),
                    local_offset_minutes: start.local_offset_minutes,
                    source_detail: source_detail.clone(),
                    app_version: app_version.clone(),
                }));
                map.insert(
                    key,
                    LivePlaybackEntry {
                        owner_hash: owner_hash.clone(),
                        session: live,
                        track_id: Some(track_id),
                        catalog_id,
                        last_seen: now,
                        last_seen_ms: now_ms,
                    },
                );
            }
        }
        state.emit_playback_events(events);
        if conflict {
            respond_text(
                request,
                409,
                "the playback session is already active for another track",
            );
            return;
        }
        request_track_metadata(state, &catalog_track);
        respond_json(
            request,
            202,
            &serde_json::json!({
                "status": if already_active { "already-playing" } else { "playing" },
                "session_id": session_id,
            }),
        );
        return;
    }
    if path == "/api/v1/playback/heartbeat" && method == Method::Post {
        let Some((owner_hash, _)) = authenticated_presence_owner(&request, state) else {
            respond_text(request, 401, "pair with the desktop first");
            return;
        };
        let body = match read_bounded_body(&mut request, MAX_CONTROL_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    if reason == "too_large" {
                        "the playback heartbeat is too large"
                    } else {
                        "the playback heartbeat could not be read"
                    },
                );
                return;
            }
        };
        let heartbeat: PlaybackHeartbeatRequest = match serde_json::from_slice(&body) {
            Ok(heartbeat) => heartbeat,
            Err(_) => {
                respond_text(request, 400, "the playback heartbeat is not valid JSON");
                return;
            }
        };
        let session_id =
            match normalized_optional_text(Some(heartbeat.session_id.as_str()), MAX_EVENT_ID_LEN) {
                Ok(Some(value)) => value,
                _ => {
                    respond_text(request, 400, "the playback session identity is invalid");
                    return;
                }
            };
        let state_value = match heartbeat.state.as_deref() {
            None => None,
            Some("playing") => Some("playing"),
            Some("paused") => Some("paused"),
            Some(_) => {
                respond_text(request, 400, "the playback state is invalid");
                return;
            }
        };
        if heartbeat
            .position_ms
            .is_some_and(|value| value > 48 * 60 * 60 * 1000)
            || heartbeat
                .audible_ms
                .is_some_and(|value| value > 7 * 24 * 60 * 60 * 1000)
        {
            respond_text(request, 400, "the playback heartbeat position is invalid");
            return;
        }
        let now = Instant::now();
        let now_ms = diagnostic_now_ms();
        let expired = state.prune_live_playback(now);
        state.emit_playback_events(expired);
        let key = playback_presence_key(&owner_hash, &session_id);
        let updated = {
            let mut map = state.live_playback.lock().unwrap();
            if let Some(entry) = map.get_mut(&key) {
                if let Some(state_value) = state_value {
                    entry.session.state = state_value.to_owned();
                }
                if let Some(position) = heartbeat.position_ms {
                    entry.session.position_ms = position;
                }
                if let Some(audible) = heartbeat.audible_ms {
                    entry.session.audible_ms = audible;
                }
                entry.last_seen = now;
                entry.last_seen_ms = now_ms;
                entry.session.updated_at_ms = now_ms;
                true
            } else {
                false
            }
        };
        if !updated {
            respond_text(request, 404, "the playback session is not active");
            return;
        }
        respond_json(
            request,
            202,
            &serde_json::json!({ "status": "ok", "session_id": session_id }),
        );
        return;
    }
    if path == "/api/v1/playback/end" && method == Method::Post {
        let Some((owner_hash, _)) = authenticated_presence_owner(&request, state) else {
            respond_text(request, 401, "pair with the desktop first");
            return;
        };
        let body = match read_bounded_body(&mut request, MAX_CONTROL_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    if reason == "too_large" {
                        "the playback end is too large"
                    } else {
                        "the playback end could not be read"
                    },
                );
                return;
            }
        };
        let ended: PlaybackEndRequest = match serde_json::from_slice(&body) {
            Ok(ended) => ended,
            Err(_) => {
                respond_text(request, 400, "the playback end is not valid JSON");
                return;
            }
        };
        let session_id =
            match normalized_optional_text(Some(ended.session_id.as_str()), MAX_EVENT_ID_LEN) {
                Ok(Some(value)) => value,
                _ => {
                    respond_text(request, 400, "the playback session identity is invalid");
                    return;
                }
            };
        let now_ms = diagnostic_now_ms();
        let ended_at = ended
            .ended_at
            .filter(|value| valid_client_timestamp(*value, now_ms));
        if ended.ended_at.is_some() && ended_at.is_none() {
            respond_text(request, 400, "the playback end time is invalid");
            return;
        }
        if ended
            .position_ms
            .is_some_and(|value| value > 48 * 60 * 60 * 1000)
            || ended
                .audible_ms
                .is_some_and(|value| value > 7 * 24 * 60 * 60 * 1000)
        {
            respond_text(request, 400, "the playback end position is invalid");
            return;
        }
        let end_reason = match ended.end_reason.as_deref() {
            None => "stopped",
            Some("completed") => "completed",
            Some("skipped") => "skipped",
            Some("stopped") => "stopped",
            Some("advanced") => "advanced",
            Some("interrupted") => "interrupted",
            Some("unknown") => "unknown",
            Some(_) => {
                respond_text(request, 400, "the playback end reason is invalid");
                return;
            }
        };
        let now = Instant::now();
        let mut events = state.prune_live_playback(now);
        let key = playback_presence_key(&owner_hash, &session_id);
        let removed = state.live_playback.lock().unwrap().remove(&key);
        let Some(entry) = removed else {
            state.emit_playback_events(events);
            respond_text(request, 404, "the playback session is not active");
            return;
        };
        let ended_at_ms = ended_at.unwrap_or(now_ms);
        let position_ms = ended.position_ms.or(Some(entry.session.position_ms));
        let audible_ms = ended.audible_ms.or(Some(entry.session.audible_ms));
        events.push(PlaybackSessionEvent::Ended(PlaybackSessionEnd {
            session_id: entry.session.session_id,
            catalog_id: Some(entry.catalog_id),
            track_id: entry.track_id,
            device_id: entry.session.device_id,
            device_name: entry.session.device_name,
            ended_at_ms: Some(ended_at_ms),
            position_ms,
            audible_ms,
            end_reason: end_reason.to_owned(),
        }));
        state.emit_playback_events(events);
        respond_json(
            request,
            202,
            &serde_json::json!({ "status": "ended", "session_id": session_id }),
        );
        return;
    }
    if path == "/api/v1/now-playing" && method == Method::Get {
        let sessions = {
            let mut expired = state.prune_live_playback(Instant::now());
            expired.retain(|event| matches!(event, PlaybackSessionEvent::Ended(_)));
            state.emit_playback_events(expired);
            let mut sessions: Vec<LivePlaybackSession> = state
                .live_playback
                .lock()
                .unwrap()
                .values()
                .map(|entry| entry.session.clone())
                .collect();
            sessions.sort_by(|left, right| {
                right
                    .updated_at_ms
                    .cmp(&left.updated_at_ms)
                    .then_with(|| left.session_id.cmp(&right.session_id))
            });
            sessions
        };
        respond_json(request, 200, &serde_json::json!({ "sessions": sessions }));
        return;
    }
    if path == "/api/v1/mix/next" && method == Method::Post {
        let body = match read_bounded_body(&mut request, MAX_CONTROL_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    if reason == "too_large" {
                        "the mix request is too large"
                    } else {
                        "the mix request could not be read"
                    },
                );
                return;
            }
        };
        let mix: MixNextRequest = match serde_json::from_slice(&body) {
            Ok(mix) => mix,
            Err(_) => {
                respond_text(request, 400, "the mix request is not valid JSON");
                return;
            }
        };
        if mix.count > 100 || mix.seed_track_ids.len() > 100 || mix.exclude_track_ids.len() > 5_000
        {
            respond_text(request, 400, "the mix request is too large");
            return;
        }
        let normalize_ids = |ids: &[String]| -> Result<Vec<String>, ()> {
            let mut normalized = Vec::with_capacity(ids.len());
            for id in ids {
                match normalized_optional_text(Some(id.as_str()), MAX_EVENT_ID_LEN) {
                    Ok(Some(value)) => normalized.push(value),
                    _ => return Err(()),
                }
            }
            Ok(normalized)
        };
        let seed_catalog_ids = match normalize_ids(&mix.seed_track_ids) {
            Ok(ids) => ids,
            Err(()) => {
                respond_text(request, 400, "a mix seed track is invalid");
                return;
            }
        };
        let exclude_catalog_ids = match normalize_ids(&mix.exclude_track_ids) {
            Ok(ids) => ids,
            Err(()) => {
                respond_text(request, 400, "a mix excluded track is invalid");
                return;
            }
        };
        let (mix_tracks, catalog_to_track, track_to_catalog) = {
            let library = state.library.read().unwrap();
            let mut mix_tracks = Vec::with_capacity(library.catalog.tracks.len());
            let mut catalog_to_track = HashMap::new();
            let mut track_to_catalog = HashMap::new();
            for catalog_track in &library.catalog.tracks {
                let Some(track_id) = library
                    .sources
                    .get(&catalog_track.id)
                    .and_then(|source| source.track_id)
                else {
                    continue;
                };
                let artist = if catalog_track.artist.trim().is_empty() {
                    catalog_track.display_artist.clone()
                } else {
                    catalog_track.artist.clone()
                };
                let explicit = catalog_track.explicit == Some(true)
                    || (catalog_track.explicit.is_none()
                        && eternal_core::explicit::known_explicit_title_artist(
                            &catalog_track.title,
                            &catalog_track.artist,
                        ));
                mix_tracks.push(eternal_core::MixTrack {
                    track_id: track_id.0,
                    artist,
                    album: catalog_track.album.clone(),
                    genre: catalog_track.genre.clone(),
                    year: catalog_track.year,
                    rating: catalog_track.rating,
                    play_count: catalog_track.play_count.unwrap_or(0),
                    skip_count: 0,
                    explicit,
                    available: true,
                });
                catalog_to_track.insert(catalog_track.id.clone(), track_id.0);
                track_to_catalog.insert(track_id.0, catalog_track.id.clone());
            }
            (mix_tracks, catalog_to_track, track_to_catalog)
        };
        let seed_tracks = seed_catalog_ids
            .iter()
            .filter_map(|id| catalog_to_track.get(id).copied())
            .collect::<Vec<_>>();
        let exclude = exclude_catalog_ids
            .iter()
            .filter_map(|id| catalog_to_track.get(id).copied())
            .collect::<Vec<_>>();
        let picks = eternal_core::select_mix(
            &mix_tracks,
            &eternal_core::MixRequest {
                seed_tracks,
                count: mix.count,
                exclude,
                exclude_explicit: mix.exclude_explicit,
                seed: if mix.seed == 0 {
                    diagnostic_now_ms()
                } else {
                    mix.seed
                },
            },
        );
        let track_ids = picks
            .iter()
            .filter_map(|pick| track_to_catalog.get(&pick.track_id).cloned())
            .collect::<Vec<_>>();
        let response_picks = picks
            .iter()
            .filter_map(|pick| {
                track_to_catalog.get(&pick.track_id).map(|catalog_id| {
                    serde_json::json!({
                        "track_id": catalog_id,
                        "score": pick.score,
                        "reasons": pick.reasons,
                    })
                })
            })
            .collect::<Vec<_>>();
        respond_json(
            request,
            200,
            &serde_json::json!({
                "track_ids": track_ids,
                "picks": response_picks,
            }),
        );
        return;
    }
    if path == "/api/v1/rating" && method == Method::Post {
        let body = match read_bounded_body(&mut request, MAX_CONTROL_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    if reason == "too_large" {
                        "the rating request is too large"
                    } else {
                        "the rating request could not be read"
                    },
                );
                return;
            }
        };
        let rating_request: RatingRequest = match serde_json::from_slice(&body) {
            Ok(rating) => rating,
            Err(_) => {
                respond_text(request, 400, "the rating request is not valid JSON");
                return;
            }
        };
        let rating = match rating_request.rating {
            None | Some(0) => None,
            Some(value) if value <= 100 => Some(value),
            Some(_) => {
                respond_text(request, 400, "rating must be between 0 and 100");
                return;
            }
        };
        let device_id = match normalized_optional_text(
            rating_request.device_id.as_deref(),
            MAX_DEVICE_ID_LEN,
        ) {
            Ok(value) => value,
            Err(()) => {
                respond_text(request, 400, "the rating event device is invalid");
                return;
            }
        };
        let track_id = state
            .library
            .read()
            .unwrap()
            .sources
            .get(&rating_request.track_id)
            .and_then(|source| source.track_id);
        let Some(track_id) = track_id else {
            respond_text(request, 404, "unknown track");
            return;
        };
        let writer = state.rating_writer.read().unwrap().clone();
        let Some(writer) = writer else {
            respond_text(
                request,
                503,
                "rating editing is not configured on this host",
            );
            return;
        };
        let existing_updated_at = state
            .library
            .read()
            .unwrap()
            .catalog
            .tracks
            .iter()
            .find(|track| track.id == rating_request.track_id)
            .and_then(|track| track.rating_updated_at);
        let now = diagnostic_now_ms();
        // Timestamp-less or invalid-timestamp clients receive host-now. Keep
        // that fallback strictly newer than the stored timestamp so two quick
        // requests in the same millisecond cannot silently drop the second edit.
        let fallback_now = existing_updated_at
            .map(|previous| now.max(previous.saturating_add(1)))
            .unwrap_or(now);
        let updated_at = rating_request
            .updated_at
            .filter(|value| valid_client_timestamp(*value, now))
            .unwrap_or(fallback_now);
        let applied = state.library.write().unwrap().apply_rating(
            &rating_request.track_id,
            rating,
            updated_at,
        );
        match applied {
            None => {
                respond_text(request, 404, "unknown track");
                return;
            }
            Some(false) => {
                respond_text(request, 202, "rating already current");
                return;
            }
            Some(true) => {}
        }
        writer.set_rating(RatingEvent {
            catalog_id: rating_request.track_id.clone(),
            track_id: Some(track_id),
            rating,
            updated_at,
            device_id,
        });
        respond_text(request, 202, "rating recorded");
        return;
    }
    if path == "/api/v1/playlist" && method == Method::Post {
        let body = match read_bounded_body(&mut request, MAX_PLAYLIST_BODY) {
            Ok(body) => body,
            Err(reason) => {
                respond_text(
                    request,
                    if reason == "too_large" { 413 } else { 400 },
                    if reason == "too_large" {
                        "the playlist request is too large"
                    } else {
                        "the playlist request could not be read"
                    },
                );
                return;
            }
        };
        let create: CreatePlaylistRequest = match serde_json::from_slice(&body) {
            Ok(create) => create,
            Err(_) => {
                respond_text(request, 400, "the playlist request is not valid JSON");
                return;
            }
        };
        let name = create.name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            respond_text(
                request,
                400,
                "a playlist name of 1 to 80 characters is required",
            );
            return;
        }
        let (tracks, missing) = {
            let library = state.library.read().unwrap();
            resolve_catalog_tracks(&library, &create.track_ids)
        };
        if !missing.is_empty() {
            respond_text(request, 404, "one or more tracks are not in this catalog");
            return;
        }
        let writer = state.playlist_writer.read().unwrap().clone();
        let Some(writer) = writer else {
            respond_text(
                request,
                503,
                "playlist editing is not configured on this host",
            );
            return;
        };
        writer.apply(PlaylistChange::Create {
            name: name.to_owned(),
            tracks,
        });
        respond_text(request, 202, "playlist creation queued");
        return;
    }
    if let Some(rest) = path.strip_prefix("/api/v1/playlist/") {
        if let Some(catalog_playlist_id) = rest.strip_suffix("/tracks") {
            if method != Method::Post && method != Method::Delete {
                respond_text(request, 405, "that playlist operation is not supported");
                return;
            }
            let body = match read_bounded_body(&mut request, MAX_PLAYLIST_BODY) {
                Ok(body) => body,
                Err(reason) => {
                    respond_text(
                        request,
                        if reason == "too_large" { 413 } else { 400 },
                        if reason == "too_large" {
                            "the playlist request is too large"
                        } else {
                            "the playlist request could not be read"
                        },
                    );
                    return;
                }
            };
            let change: PlaylistTracksRequest = match serde_json::from_slice(&body) {
                Ok(change) => change,
                Err(_) => {
                    respond_text(request, 400, "the playlist request is not valid JSON");
                    return;
                }
            };
            let (playlist, tracks, missing) = {
                let library = state.library.read().unwrap();
                let playlist = library.playlist_sources.get(catalog_playlist_id).copied();
                let (tracks, missing) = resolve_catalog_tracks(&library, &change.track_ids);
                (playlist, tracks, missing)
            };
            let Some(playlist) = playlist else {
                respond_text(request, 404, "that playlist is not in this catalog");
                return;
            };
            if !missing.is_empty() {
                respond_text(request, 404, "one or more tracks are not in this catalog");
                return;
            }
            let writer = state.playlist_writer.read().unwrap().clone();
            let Some(writer) = writer else {
                respond_text(
                    request,
                    503,
                    "playlist editing is not configured on this host",
                );
                return;
            };
            if method == Method::Post {
                writer.apply(PlaylistChange::AddTracks { playlist, tracks });
                respond_text(request, 202, "tracks queued for the playlist");
            } else {
                writer.apply(PlaylistChange::RemoveTracks { playlist, tracks });
                respond_text(request, 202, "tracks queued for removal from the playlist");
            }
            return;
        }
    }
    if let Some(id) = path.strip_prefix("/api/v1/credits/") {
        serve_credits(request, state, id);
        return;
    }
    if let Some(id) = path.strip_prefix("/api/v1/lyrics/") {
        serve_lyrics(request, state, id);
        return;
    }
    if let Some(id) = path.strip_prefix("/api/v1/stream/") {
        serve_track(request, state, id, false, quality, &request_id, listener);
        return;
    }
    if let Some(id) = path.strip_prefix("/api/v1/download/") {
        serve_track(request, state, id, true, quality, &request_id, listener);
        return;
    }
    if let Some(id) = path.strip_prefix("/api/v1/art/") {
        serve_artwork(request, state, id);
        return;
    }
    respond_text(request, 404, "not found");
}

fn resolve_catalog_tracks(
    library: &SyncLibrary,
    ids: &[String],
) -> (Vec<eternal_core::TrackId>, Vec<String>) {
    let mut tracks = Vec::new();
    let mut missing = Vec::new();
    for id in ids {
        match library.sources.get(id).and_then(|source| source.track_id) {
            Some(track) => {
                if !tracks.contains(&track) {
                    tracks.push(track);
                }
            }
            None => missing.push(id.clone()),
        }
    }
    (tracks, missing)
}

fn serve_lyrics(request: Request, state: &State, id: &str) {
    let (track, source) = {
        let library = state.library.read().unwrap();
        let track = library
            .catalog
            .tracks
            .iter()
            .find(|track| track.id == id)
            .cloned();
        let source = library.sources.get(id).cloned();
        (track, source)
    };
    let Some(track) = track else {
        respond_text(request, 404, "that track is not in this catalog");
        return;
    };
    let Some(source) = source else {
        respond_json(request, 200, &not_found_lyrics());
        return;
    };

    if let Some(path) = eternal_core::lyrics::lyricsfile_for(&source.path) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Some(document) = eternal_core::lyrics::parse_lyricsfile(
                "local-lyricsfile",
                "Local lyricsfile",
                &text,
            ) {
                if !document.is_empty() {
                    respond_json(
                        request,
                        200,
                        &LyricsReply {
                            status: if document.instrumental {
                                "instrumental".to_owned()
                            } else {
                                "found".to_owned()
                            },
                            document: Some(document),
                            retry_after_seconds: None,
                        },
                    );
                    return;
                }
            }
        }
    }
    if let Some(path) = eternal_core::lyrics::sidecar_for(&source.path) {
        let small_enough = std::fs::metadata(&path)
            .map(|metadata| metadata.len() <= LRCLIB_MAX_BYTES)
            .unwrap_or(false);
        if small_enough {
            if let Ok(text) = std::fs::read_to_string(&path) {
                let document = eternal_core::lyrics::parse_lrc("local-lrc", "Local lyrics", &text);
                if !document.is_empty() {
                    respond_json(
                        request,
                        200,
                        &LyricsReply {
                            status: if document.instrumental {
                                "instrumental".to_owned()
                            } else {
                                "found".to_owned()
                            },
                            document: Some(document),
                            retry_after_seconds: None,
                        },
                    );
                    return;
                }
            }
        }
    }

    if let Some(cached) = state.lyrics.lock().unwrap().get(id).cloned() {
        respond_json(request, 200, &cached);
        return;
    }

    let mut reply = fetch_lrclib(
        &track,
        &lrclib_base_url(),
        LRCLIB_USER_AGENT,
        LRCLIB_MAX_BYTES,
    );
    if let Some(document) = reply.document.as_mut() {
        if let Some(path) = eternal_core::lyrics::coding_for(&source.path) {
            let small_enough = std::fs::metadata(&path)
                .map(|metadata| metadata.len() <= LRCLIB_MAX_BYTES)
                .unwrap_or(false);
            if small_enough {
                match eternal_core::lyrics::read_lyrics_coding(&path) {
                    Ok(coding) => {
                        if let Err(error) =
                            eternal_core::lyrics::apply_lyrics_coding(document, &coding)
                        {
                            eprintln!("[sync] ignored lyrics coding {}: {error:#}", path.display());
                        }
                    }
                    Err(error) => {
                        eprintln!(
                            "[sync] could not read lyrics coding {}: {error:#}",
                            path.display()
                        );
                    }
                }
            }
        }
    }
    // Only successful answers are cacheable. A provider miss can change when
    // metadata is corrected or the provider adds the track; caching "not_found"
    // for the lifetime of the host made a later correct lookup impossible.
    if should_cache_lyrics(&reply) {
        state
            .lyrics
            .lock()
            .unwrap()
            .insert(id.to_owned(), reply.clone());
    }
    respond_json(request, 200, &reply);
}

const MUSICBRAINZ_USER_AGENT: &str =
    "Eternal/0.1.0 (https://github.com/LeakTechnologies/Eternal-Music)";
const MUSICBRAINZ_TIMEOUT_SECS: u64 = 30;
const MUSICBRAINZ_MAX_BYTES: u64 = 2 * 1024 * 1024;
const MUSICBRAINZ_BUSY_DEFAULT_SECS: u64 = 60;
const MUSICBRAINZ_BUSY_MAX_SECS: u64 = 900;

struct MusicBrainzGateState {
    last_request: Option<std::time::Instant>,
    blocked_until: Option<std::time::Instant>,
    consecutive_busy: u32,
}

static MUSICBRAINZ_GATE: std::sync::OnceLock<Mutex<MusicBrainzGateState>> =
    std::sync::OnceLock::new();

static MUSICBRAINZ_REQUEST_LOCK: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();

fn musicbrainz_gate() -> &'static Mutex<MusicBrainzGateState> {
    MUSICBRAINZ_GATE.get_or_init(|| {
        Mutex::new(MusicBrainzGateState {
            last_request: None,
            blocked_until: None,
            consecutive_busy: 0,
        })
    })
}

fn musicbrainz_request_lock() -> &'static Mutex<()> {
    MUSICBRAINZ_REQUEST_LOCK.get_or_init(|| Mutex::new(()))
}

fn musicbrainz_busy_message(seconds: u64) -> String {
    if seconds >= 60 {
        "MusicBrainz is busy right now; try again in a minute.".to_owned()
    } else {
        format!("MusicBrainz is busy right now; try again in {seconds} seconds.")
    }
}

/// Remaining seconds on the host-wide MusicBrainz 429/503 cooldown.
pub fn musicbrainz_cooldown_remaining_secs() -> Option<u64> {
    let gate = musicbrainz_gate()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let until = gate.blocked_until?;
    let now = std::time::Instant::now();
    if until <= now {
        return None;
    }
    Some((until - now).as_secs().max(1))
}

fn musicbrainz_set_cooldown_secs(seconds: u64) {
    let seconds = seconds.clamp(1, MUSICBRAINZ_BUSY_MAX_SECS);
    let until = std::time::Instant::now() + Duration::from_secs(seconds);
    let mut gate = musicbrainz_gate()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if gate.blocked_until.is_none_or(|current| until > current) {
        gate.blocked_until = Some(until);
    }
    eprintln!("[sync] MusicBrainz busy; cooling down for {seconds}s");
}

/// Persistable Unix-millisecond deadline for the current cooldown (0 when clear).
pub fn musicbrainz_cooldown_until_unix_ms() -> u64 {
    let Some(remaining) = musicbrainz_cooldown_remaining_secs() else {
        return 0;
    };
    let now = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    now.saturating_add(remaining.saturating_mul(1_000))
}

/// Restore a previously persisted cooldown after a host restart.
pub fn musicbrainz_restore_cooldown_until_unix_ms(until_ms: u64) {
    if until_ms == 0 {
        return;
    }
    let now_ms = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    if until_ms <= now_ms {
        return;
    }
    let seconds = (until_ms - now_ms)
        .div_ceil(1_000)
        .clamp(1, MUSICBRAINZ_BUSY_MAX_SECS);
    musicbrainz_set_cooldown_secs(seconds);
}

fn musicbrainz_retry_after_seconds(header: Option<&str>) -> u64 {
    header
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(MUSICBRAINZ_BUSY_DEFAULT_SECS)
        .clamp(MUSICBRAINZ_BUSY_DEFAULT_SECS, MUSICBRAINZ_BUSY_MAX_SECS)
}

fn parse_retry_after_seconds(response: &ureq::Response) -> u64 {
    musicbrainz_retry_after_seconds(response.header("Retry-After"))
}

fn musicbrainz_record_busy(requested_secs: u64) -> u64 {
    let requested = requested_secs.clamp(MUSICBRAINZ_BUSY_DEFAULT_SECS, MUSICBRAINZ_BUSY_MAX_SECS);
    let mut gate = musicbrainz_gate()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    gate.consecutive_busy = gate.consecutive_busy.saturating_add(1);
    let multiplier = 1u64 << (gate.consecutive_busy.saturating_sub(1).min(4));
    let seconds = requested
        .saturating_mul(multiplier)
        .min(MUSICBRAINZ_BUSY_MAX_SECS);
    let until = std::time::Instant::now() + Duration::from_secs(seconds);
    if gate.blocked_until.is_none_or(|current| until > current) {
        gate.blocked_until = Some(until);
    }
    drop(gate);
    eprintln!("[sync] MusicBrainz busy; cooling down for {seconds}s");
    seconds
}

pub fn musicbrainz_get(path: &str) -> Result<serde_json::Value, String> {
    if let Some(remaining) = musicbrainz_cooldown_remaining_secs() {
        return Err(musicbrainz_busy_message(remaining));
    }
    let _request_guard = musicbrainz_request_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let interval = Duration::from_millis(1_200);
    loop {
        let wait = {
            let mut gate = musicbrainz_gate()
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let now = std::time::Instant::now();
            if let Some(until) = gate.blocked_until {
                if until > now {
                    return Err(musicbrainz_busy_message((until - now).as_secs().max(1)));
                }
                gate.blocked_until = None;
            }
            match gate.last_request {
                Some(previous) if previous.elapsed() < interval => {
                    Some(interval - previous.elapsed())
                }
                _ => {
                    gate.last_request = Some(now);
                    None
                }
            }
        };
        match wait {
            Some(duration) => std::thread::sleep(duration),
            None => break,
        }
    }
    let url = format!(
        "{}{}",
        std::env::var("ETERNAL_MUSICBRAINZ_BASE_URL")
            .ok()
            .map(|value| value.trim().trim_end_matches('/').to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "https://musicbrainz.org".to_owned()),
        path
    );
    let mut last_error = String::new();
    for attempt in 0..3 {
        let response = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(MUSICBRAINZ_TIMEOUT_SECS))
            .timeout_write(Duration::from_secs(10))
            .build()
            .get(&url)
            .set("User-Agent", MUSICBRAINZ_USER_AGENT)
            .call();
        match response {
            Ok(response) => {
                let mut body = String::new();
                response
                    .into_reader()
                    .take(MUSICBRAINZ_MAX_BYTES)
                    .read_to_string(&mut body)
                    .map_err(|error| format!("MusicBrainz response could not be read: {error}"))?;
                let parsed: Result<serde_json::Value, String> = serde_json::from_str(&body)
                    .map_err(|error| format!("MusicBrainz response was not JSON: {error}"));
                if parsed.is_ok() {
                    let mut gate = musicbrainz_gate()
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    gate.consecutive_busy = 0;
                }
                return parsed;
            }
            Err(ureq::Error::Status(code, response)) if code == 429 || code == 503 => {
                let seconds = musicbrainz_record_busy(parse_retry_after_seconds(&response));
                return Err(musicbrainz_busy_message(seconds));
            }
            Err(error) => {
                last_error = format!("MusicBrainz request failed: {error}");
                if attempt < 2 {
                    std::thread::sleep(Duration::from_millis(1_000 * (attempt as u64 + 1)));
                }
            }
        }
    }
    Err(last_error)
}

/// One library track offered to the album-credit resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumCreditTrack {
    pub raw_artist: String,
    pub title: String,
    pub track_number: Option<u32>,
    pub duration_ms: Option<u64>,
}

/// One resolved artist-credit cache entry for a library track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCreditEntry {
    pub key: String,
    pub credits: eternal_core::artist_credits::ArtistCredits,
}

/// Resolve performer credits for a whole local album from MusicBrainz.
///
/// The returned entries are keyed to the *local* raw artist, title and album
/// (`artist_credit_key`) so they can be merged into `artist-credits.json`
/// without changing media tags. `Ok(None)` means no release matched all local
/// tracks unambiguously; provider failures are returned as `Err`.
pub fn resolve_album_artist_credits(
    artist: &str,
    album: &str,
    tracks: &[AlbumCreditTrack],
) -> Result<Option<Vec<ResolvedCreditEntry>>, String> {
    let artist = artist.trim();
    let album = album.trim();
    if artist.is_empty() || album.is_empty() || tracks.is_empty() {
        return Ok(None);
    }
    if tracks
        .iter()
        .any(|track| track.title.trim().is_empty() || track.raw_artist.trim().is_empty())
    {
        return Ok(None);
    }
    let base_album = album_base_title(album);
    let query = format!(
        "release:\"{}\" AND artist:\"{}\"",
        album.replace('"', " "),
        artist.replace('"', " ")
    );
    let path = format!(
        "/ws/2/release/?query={}&fmt=json&limit=25",
        query_value(&query)
    );
    let value = musicbrainz_get(&path)?;
    let releases = value
        .get("releases")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    if releases.is_empty() {
        return Ok(None);
    }
    let base_key = credit_title_key(&base_album);
    let mut candidates: Vec<(i32, usize, serde_json::Value)> = releases
        .into_iter()
        .enumerate()
        .filter_map(|(index, release)| {
            let title = credit_text(&release, "title");
            if credit_title_key(&album_base_title(&title)) != base_key {
                return None;
            }
            if !credit_release_matches_artist(&release, artist) {
                return None;
            }
            let score = credit_release_score(&release, tracks.len());
            Some((score, index, release))
        })
        .collect();
    candidates.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    for (_, _, candidate) in candidates.into_iter().take(3) {
        let release_id = credit_text(&candidate, "id");
        if release_id.is_empty()
            || !release_id
                .chars()
                .all(|character| character.is_ascii_hexdigit() || character == '-')
        {
            continue;
        }
        let detail_path =
            format!("/ws/2/release/{release_id}?fmt=json&inc=recordings+artist-credits");
        let detail = musicbrainz_get(&detail_path)?;
        let remote = release_credit_tracks(&detail);
        let Some(mapping) = match_release_credit_tracks(tracks, &remote) else {
            continue;
        };
        let mut entries = Vec::with_capacity(tracks.len());
        let mut complete = true;
        for (local, remote_index) in mapping.into_iter().enumerate() {
            let Some(artist_credit) = remote
                .get(remote_index)
                .and_then(|track| track.artist_credit.as_ref())
            else {
                complete = false;
                break;
            };
            let Some(credits) =
                resolved_musicbrainz_credits(&tracks[local].raw_artist, artist_credit)
            else {
                complete = false;
                break;
            };
            let key = artist_credit_key(&tracks[local].raw_artist, &tracks[local].title, album);
            entries.push(ResolvedCreditEntry { key, credits });
        }
        if complete && entries.len() == tracks.len() {
            return Ok(Some(entries));
        }
    }
    Ok(None)
}

/// Resolve the release date for a whole local album from MusicBrainz.
///
/// Uses the same unambiguous release-track mapping as performer credits so an
/// edition or unrelated compilation cannot supply an unrelated date. `Ok(None)`
/// means no release matched or the matched release carried no parseable date.
pub fn resolve_album_release_date(
    artist: &str,
    album: &str,
    tracks: &[AlbumCreditTrack],
) -> Result<Option<String>, String> {
    let artist = artist.trim();
    let album = album.trim();
    if artist.is_empty() || album.is_empty() || tracks.is_empty() {
        return Ok(None);
    }
    if tracks
        .iter()
        .any(|track| track.title.trim().is_empty() || track.raw_artist.trim().is_empty())
    {
        return Ok(None);
    }
    let base_album = album_base_title(album);
    let query = format!(
        "release:\"{}\" AND artist:\"{}\"",
        album.replace('"', " "),
        artist.replace('"', " ")
    );
    let path = format!(
        "/ws/2/release/?query={}&fmt=json&limit=25",
        query_value(&query)
    );
    let value = musicbrainz_get(&path)?;
    let releases = value
        .get("releases")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    if releases.is_empty() {
        return Ok(None);
    }
    let base_key = credit_title_key(&base_album);
    let mut candidates: Vec<(i32, usize, serde_json::Value)> = releases
        .into_iter()
        .enumerate()
        .filter_map(|(index, release)| {
            let title = credit_text(&release, "title");
            if credit_title_key(&album_base_title(&title)) != base_key {
                return None;
            }
            if !credit_release_matches_artist(&release, artist) {
                return None;
            }
            let score = credit_release_score(&release, tracks.len());
            Some((score, index, release))
        })
        .collect();
    candidates.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    for (_, _, candidate) in candidates.into_iter().take(3) {
        let release_id = credit_text(&candidate, "id");
        if release_id.is_empty()
            || !release_id
                .chars()
                .all(|character| character.is_ascii_hexdigit() || character == '-')
        {
            continue;
        }
        let detail_path =
            format!("/ws/2/release/{release_id}?fmt=json&inc=recordings+artist-credits");
        let detail = musicbrainz_get(&detail_path)?;
        let remote = release_credit_tracks(&detail);
        if match_release_credit_tracks(tracks, &remote).is_none() {
            continue;
        }
        let detail_date = credit_text(&detail, "date");
        let candidate_date = credit_text(&candidate, "date");
        let raw_date = if detail_date.is_empty() {
            candidate_date
        } else {
            detail_date
        };
        return Ok(eternal_core::freshness::normalize_release_date(&raw_date));
    }
    Ok(None)
}

#[derive(Debug, Clone)]
struct RemoteCreditTrack {
    title: String,
    track_number: Option<u32>,
    duration_ms: Option<u64>,
    artist_credit: Option<serde_json::Value>,
}

fn release_credit_tracks(release: &serde_json::Value) -> Vec<RemoteCreditTrack> {
    let mut tracks = Vec::new();
    let media = release
        .get("media")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten();
    for medium in media {
        let medium_tracks = medium
            .get("tracks")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten();
        for track in medium_tracks {
            let track_number = track
                .get("position")
                .and_then(serde_json::Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .or_else(|| {
                    track
                        .get("number")
                        .and_then(serde_json::Value::as_str)
                        .and_then(|number| number.parse::<u32>().ok())
                });
            tracks.push(RemoteCreditTrack {
                title: credit_text(track, "title"),
                track_number,
                duration_ms: track.get("length").and_then(serde_json::Value::as_u64),
                artist_credit: track.get("artist-credit").cloned(),
            });
        }
    }
    tracks
}

fn credit_title_key(value: &str) -> String {
    let mut key = String::new();
    let mut pending_space = false;
    for character in value.trim().to_lowercase().chars() {
        if character.is_alphanumeric() {
            if pending_space && !key.is_empty() {
                key.push(' ');
            }
            pending_space = false;
            key.push(character);
        } else {
            pending_space = true;
        }
    }
    key
}

fn credit_release_matches_artist(release: &serde_json::Value, artist: &str) -> bool {
    let local = artist_tokens(artist);
    if local.is_empty() {
        return true;
    }
    credit_artist_match_names(release)
        .iter()
        .any(|name| !artist_tokens(name).is_disjoint(&local))
}

fn credit_release_track_count(release: &serde_json::Value) -> usize {
    release
        .get("track-count")
        .and_then(serde_json::Value::as_u64)
        .map(|count| count as usize)
        .or_else(|| {
            release
                .get("media")
                .and_then(serde_json::Value::as_array)
                .map(|media| {
                    media
                        .iter()
                        .filter_map(|medium| {
                            medium
                                .get("track-count")
                                .or_else(|| medium.get("track_count"))
                                .and_then(serde_json::Value::as_u64)
                        })
                        .map(|count| count as usize)
                        .sum()
                })
        })
        .unwrap_or(0)
}

fn credit_release_score(release: &serde_json::Value, local_tracks: usize) -> i32 {
    let mut score = 0;
    let count = credit_release_track_count(release);
    if count == local_tracks {
        score += 60;
    } else if count > 0 {
        let difference = count.abs_diff(local_tracks);
        score -= i32::try_from(difference).unwrap_or(100).saturating_mul(10);
    }
    if release
        .get("status")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|status| status.eq_ignore_ascii_case("official"))
    {
        score += 10;
    }
    if release
        .get("score")
        .and_then(serde_json::Value::as_u64)
        .is_some_and(|score| score >= 100)
    {
        score += 5;
    }
    score
}

fn match_release_credit_tracks(
    local: &[AlbumCreditTrack],
    remote: &[RemoteCreditTrack],
) -> Option<Vec<usize>> {
    let mut pairs: Vec<(i32, usize, usize)> = Vec::new();
    for (local_index, local_track) in local.iter().enumerate() {
        let wanted = credit_title_key(&local_track.title);
        if wanted.is_empty() {
            continue;
        }
        for (remote_index, remote_track) in remote.iter().enumerate() {
            if credit_title_key(&remote_track.title) != wanted {
                continue;
            }
            let mut score = 100;
            if local_track.track_number.is_some()
                && local_track.track_number == remote_track.track_number
            {
                score += 30;
            }
            if let (Some(local_ms), Some(remote_ms)) =
                (local_track.duration_ms, remote_track.duration_ms)
            {
                let difference = local_ms.abs_diff(remote_ms);
                if difference <= 2_000 {
                    score += 10;
                } else if difference > 10_000 {
                    score -= 20;
                }
            }
            pairs.push((score, local_index, remote_index));
        }
    }
    pairs.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.cmp(&right.1))
            .then_with(|| left.2.cmp(&right.2))
    });
    let mut mapping = vec![usize::MAX; local.len()];
    let mut used_remote = vec![false; remote.len()];
    for (_, local_index, remote_index) in pairs {
        if mapping[local_index] != usize::MAX || used_remote[remote_index] {
            continue;
        }
        mapping[local_index] = remote_index;
        used_remote[remote_index] = true;
    }
    mapping
        .iter()
        .all(|remote_index| *remote_index != usize::MAX)
        .then_some(mapping)
}

fn resolved_musicbrainz_credits(
    raw_artist: &str,
    value: &serde_json::Value,
) -> Option<eternal_core::artist_credits::ArtistCredits> {
    use eternal_core::artist_credits::CreditRole;
    let mut credits =
        eternal_core::artist_credits::ArtistCredits::from_musicbrainz(raw_artist, value)?;
    let mut featured = false;
    for index in 0..credits.credits.len() {
        if index > 0 {
            let previous_join = credits.credits[index - 1].join_phrase.to_lowercase();
            if previous_join.contains("feat") || previous_join.contains("ft") {
                featured = true;
            }
        }
        credits.credits[index].role = if featured {
            CreditRole::Featured
        } else {
            CreditRole::Main
        };
    }
    let mut credits = credits.normalized_roles();
    if !credits.display_credit.is_empty() && credits.display_credit != credits.raw_artist {
        credits.scrobble_artist = Some(credits.display_credit.clone());
    }
    Some(credits)
}

fn credit_text(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn credit_artists(recording: &serde_json::Value) -> Vec<String> {
    recording
        .get("artist-credit")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|credit| {
            credit
                .get("name")
                .and_then(serde_json::Value::as_str)
                .or_else(|| {
                    credit
                        .get("artist")
                        .and_then(|artist| artist.get("name"))
                        .and_then(serde_json::Value::as_str)
                })
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
        })
        .collect()
}

/// Names MusicBrainz uses for the credited artist, including the sort name.
///
/// A local tag may carry a Latin short name while MusicBrainz credits the
/// native-script name; the sort name is often the shared alias (`dlb` versus
/// `длб`). Matching only the printed credit would miss that recording.
fn credit_artist_match_names(recording: &serde_json::Value) -> Vec<String> {
    recording
        .get("artist-credit")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|credit| {
            let mut names = Vec::new();
            if let Some(name) = credit.get("name").and_then(serde_json::Value::as_str) {
                names.push(name.trim().to_owned());
            }
            if let Some(artist) = credit.get("artist") {
                for key in ["name", "sort-name"] {
                    if let Some(name) = artist.get(key).and_then(serde_json::Value::as_str) {
                        names.push(name.trim().to_owned());
                    }
                }
            }
            names
        })
        .filter(|name| !name.is_empty())
        .collect()
}

fn recording_matches_artist(recording: &serde_json::Value, artist: &str) -> bool {
    let local = artist_tokens(artist);
    if local.is_empty() {
        return true;
    }
    credit_artist_match_names(recording)
        .iter()
        .any(|name| !artist_tokens(name).is_disjoint(&local))
}

fn best_credit_recording(
    recordings: &[serde_json::Value],
    track: &CatalogTrack,
) -> Option<serde_json::Value> {
    recordings
        .iter()
        .filter(|recording| {
            credit_text(recording, "title")
                .trim()
                .eq_ignore_ascii_case(track.title.trim())
        })
        .filter(|recording| recording_matches_artist(recording, &track.artist))
        .max_by_key(|recording| {
            (
                credit_release_matches(recording, track),
                std::cmp::Reverse(credit_duration_distance(recording, track)),
            )
        })
        .cloned()
}

fn search_credit_recordings(query: &str) -> Result<Vec<serde_json::Value>, String> {
    let path = format!(
        "/ws/2/recording/?query={}&fmt=json&limit=8&inc=artist-credits+releases+artist-rels+work-rels",
        query_value(query)
    );
    let value = musicbrainz_get(&path)?;
    Ok(value
        .get("recordings")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default())
}

fn credit_release_matches(recording: &serde_json::Value, track: &CatalogTrack) -> bool {
    recording
        .get("releases")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|release| release.get("title").and_then(serde_json::Value::as_str))
        .any(|title| album_base_title(title) == album_base_title(&track.album))
}

fn credit_duration_distance(recording: &serde_json::Value, track: &CatalogTrack) -> u64 {
    let provider = recording.get("length").and_then(serde_json::Value::as_u64);
    match (provider, track.duration_ms) {
        (Some(provider), Some(local)) => provider.abs_diff(local),
        _ => u64::MAX,
    }
}

/// Expand the release-country codes MusicBrainz returns into a reader-facing
/// label. Unknown codes remain visible as the code rather than being dropped.
fn country_name(code: &str) -> String {
    let code = code.trim().to_ascii_uppercase();
    match code.as_str() {
        "XW" => "Worldwide",
        "XE" => "Europe",
        "US" => "United States",
        "GB" => "United Kingdom",
        "KR" => "South Korea",
        "KP" => "North Korea",
        "JP" => "Japan",
        "CN" => "China",
        "TW" => "Taiwan",
        "HK" => "Hong Kong",
        "SG" => "Singapore",
        "MY" => "Malaysia",
        "TH" => "Thailand",
        "VN" => "Vietnam",
        "ID" => "Indonesia",
        "PH" => "Philippines",
        "IN" => "India",
        "AU" => "Australia",
        "NZ" => "New Zealand",
        "CA" => "Canada",
        "MX" => "Mexico",
        "BR" => "Brazil",
        "AR" => "Argentina",
        "CL" => "Chile",
        "CO" => "Colombia",
        "PE" => "Peru",
        "ZA" => "South Africa",
        "NG" => "Nigeria",
        "KE" => "Kenya",
        "EG" => "Egypt",
        "SA" => "Saudi Arabia",
        "AE" => "United Arab Emirates",
        "IL" => "Israel",
        "TR" => "Türkiye",
        "RU" => "Russia",
        "UA" => "Ukraine",
        "PL" => "Poland",
        "CZ" => "Czechia",
        "AT" => "Austria",
        "CH" => "Switzerland",
        "DE" => "Germany",
        "FR" => "France",
        "NL" => "Netherlands",
        "BE" => "Belgium",
        "IE" => "Ireland",
        "ES" => "Spain",
        "PT" => "Portugal",
        "IT" => "Italy",
        "GR" => "Greece",
        "SE" => "Sweden",
        "NO" => "Norway",
        "DK" => "Denmark",
        "FI" => "Finland",
        "IS" => "Iceland",
        "EE" => "Estonia",
        "LV" => "Latvia",
        "LT" => "Lithuania",
        _ => "",
    }
    .to_owned()
}

/// Add recording, work or release artist relationships to the credit list.
/// MusicBrainz marks the relationship type on the relation and puts the
/// performer/producer/writer name in its nested artist object.
fn append_artist_relations(reply: &mut TrackCreditsReply, relations: &[serde_json::Value]) {
    for relation in relations {
        if relation
            .get("target-type")
            .and_then(serde_json::Value::as_str)
            != Some("artist")
        {
            continue;
        }
        let Some(name) = relation
            .get("artist")
            .and_then(|artist| artist.get("name"))
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        let role = credit_text(relation, "type").replace('-', " ");
        if role.is_empty() || name.trim().is_empty() {
            continue;
        }
        reply.credits.push(TrackCredit {
            role,
            name: name.trim().to_owned(),
            detail: relation
                .get("attributes")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        });
    }
}

/// Read the version Gradle recorded beside a built APK.
///
/// `output-metadata.json` is written by the Android Gradle plugin and is
/// authoritative for that APK. Environment values are only a fallback for
/// packaged or relocated builds.
/// Find the APK a development host should publish.
///
/// `ETERNAL_APK` remains the explicit override. A desktop launched from the
/// repository or its `target/debug` directory finds the current Gradle debug
/// package without needing `run.ps1`, so a shortcut launch still offers phone
/// updates.
/// Development-only host update endpoints are compiled in only with the
/// `dev-host-updates` feature and are still off unless this runtime flag is set.
/// Public builds must never expose local APK discovery or serving.
fn dev_host_updates_enabled() -> bool {
    if !cfg!(feature = "dev-host-updates") {
        return false;
    }
    std::env::var("ETERNAL_DEV_HOST_UPDATES")
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

#[cfg(feature = "dev-host-updates")]
fn configured_apk() -> Option<std::path::PathBuf> {
    if let Some(path) = std::env::var_os("ETERNAL_APK").map(std::path::PathBuf::from) {
        if path.is_file() {
            return Some(path);
        }
    }
    let relative = Path::new("android/app/build/outputs/apk/debug/app-debug.apk");
    let mut roots = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(root) = exe.parent().and_then(Path::parent).and_then(Path::parent) {
            roots.push(root.to_path_buf());
        }
    }
    apk_from_roots(&roots, relative)
}

#[cfg(feature = "dev-host-updates")]
fn apk_from_roots(roots: &[std::path::PathBuf], relative: &Path) -> Option<std::path::PathBuf> {
    roots
        .iter()
        .map(|root| root.join(relative))
        .find(|path| path.is_file())
}

#[cfg(feature = "dev-host-updates")]
fn gradle_apk_version(apk: &Path) -> Option<(u64, String)> {
    let metadata = apk.parent()?.join("output-metadata.json");
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(metadata).ok()?).ok()?;
    let element = value.get("elements")?.as_array()?.first()?;
    let code = element.get("versionCode")?.as_u64()?;
    let name = element
        .get("versionName")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    (code > 0).then_some((code, name))
}

fn unavailable_credits(message: String) -> TrackCreditsReply {
    TrackCreditsReply {
        status: "unavailable".to_owned(),
        message,
        attribution: "MusicBrainz".to_owned(),
        ..Default::default()
    }
}

#[derive(Default)]
struct CreditFetchMemo {
    works: HashMap<String, Result<Option<serde_json::Value>, String>>,
    releases: HashMap<String, Result<Option<serde_json::Value>, String>>,
}

impl CreditFetchMemo {
    fn work(&mut self, id: &str) -> Result<Option<serde_json::Value>, String> {
        if let Some(cached) = self.works.get(id) {
            return cached.clone();
        }
        let fetched =
            musicbrainz_get(&format!("/ws/2/work/{id}?inc=artist-rels&fmt=json")).map(Some);
        self.works.insert(id.to_owned(), fetched.clone());
        fetched
    }

    fn release(&mut self, id: &str) -> Result<Option<serde_json::Value>, String> {
        if let Some(cached) = self.releases.get(id) {
            return cached.clone();
        }
        let fetched = musicbrainz_get(&format!(
            "/ws/2/release/{id}?inc=labels+release-groups+artist-rels&fmt=json"
        ))
        .map(Some);
        self.releases.insert(id.to_owned(), fetched.clone());
        fetched
    }
}

fn fetch_track_credits_with_memo(
    track: &CatalogTrack,
    memo: &mut CreditFetchMemo,
) -> TrackCreditsReply {
    let artist = track.artist.trim();
    if artist.is_empty() || track.title.trim().is_empty() {
        return TrackCreditsReply {
            status: "not_found".to_owned(),
            message: "A title and artist are required for MusicBrainz credits.".to_owned(),
            attribution: "MusicBrainz".to_owned(),
            ..Default::default()
        };
    }
    let query = format!(
        "recording:\"{}\" AND artist:\"{}\"",
        track.title.trim(),
        artist
    );
    let mut recordings = match search_credit_recordings(&query) {
        Ok(recordings) => recordings,
        Err(error) => {
            return TrackCreditsReply {
                status: "unavailable".to_owned(),
                message: error,
                attribution: "MusicBrainz".to_owned(),
                ..Default::default()
            }
        }
    };
    let mut best = best_credit_recording(&recordings, track);
    if best.is_none() && !artist.is_empty() {
        // MusicBrainz searches the printed artist name. Local tags often keep
        // a Latin alias while the provider credits the native-script name, so
        // an artist-qualified query can return zero even though the recording
        // exists. Retry by title and let the sort-name alias match decide.
        let title_query = format!("recording:\"{}\"", track.title.trim());
        match search_credit_recordings(&title_query) {
            Ok(title_recordings) => {
                recordings = title_recordings;
                best = best_credit_recording(&recordings, track);
            }
            Err(error) if musicbrainz_cooldown_remaining_secs().is_some() => {
                return unavailable_credits(error);
            }
            Err(_) => {}
        }
    }
    let Some(recording) = best else {
        return TrackCreditsReply {
            status: "not_found".to_owned(),
            message: "MusicBrainz has no matching recording.".to_owned(),
            attribution: "MusicBrainz".to_owned(),
            ..Default::default()
        };
    };
    let recording_id = credit_text(&recording, "id");
    let performers = credit_artists(&recording);
    let releases = recording
        .get("releases")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let release = releases
        .iter()
        .find(|release| {
            release
                .get("title")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|title| album_base_title(title) == album_base_title(&track.album))
        })
        .or_else(|| releases.first());
    let release_id = release
        .and_then(|release| release.get("id"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut reply = TrackCreditsReply {
        status: "found".to_owned(),
        recording_id: (!recording_id.is_empty()).then_some(recording_id),
        release_id: (!release_id.is_empty()).then_some(release_id.clone()),
        release_title: release
            .and_then(|release| release.get("title"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        release_date: release
            .and_then(|release| release.get("date"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        country: release
            .and_then(|release| release.get("country"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        country_name: country_name(
            release
                .and_then(|release| release.get("country"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default(),
        ),
        barcode: release
            .and_then(|release| release.get("barcode"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        release_type: release
            .and_then(|release| release.get("release-group"))
            .and_then(|group| group.get("primary-type"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        performers,
        attribution: "MusicBrainz".to_owned(),
        ..Default::default()
    };
    if let Some(relations) = recording
        .get("relations")
        .and_then(serde_json::Value::as_array)
    {
        append_artist_relations(&mut reply, relations);
    }
    if let Some(work_id) = recording
        .get("relations")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .find(|relation| {
            relation
                .get("target-type")
                .and_then(serde_json::Value::as_str)
                == Some("work")
        })
        .and_then(|relation| relation.get("work"))
        .and_then(|work| work.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        match memo.work(work_id) {
            Ok(Some(work)) => {
                if let Some(relations) = work.get("relations").and_then(serde_json::Value::as_array)
                {
                    append_artist_relations(&mut reply, relations);
                }
            }
            Ok(None) => {}
            Err(error) => return unavailable_credits(error),
        }
    }
    if let Some(release_id) = reply.release_id.clone() {
        match memo.release(&release_id) {
            Err(error) => return unavailable_credits(error),
            Ok(None) => {}
            Ok(Some(release)) => {
                if let Some(relations) = release
                    .get("relations")
                    .and_then(serde_json::Value::as_array)
                {
                    append_artist_relations(&mut reply, relations);
                }
                if reply.release_title.is_empty() {
                    reply.release_title = credit_text(&release, "title");
                }
                if reply.release_date.is_empty() {
                    reply.release_date = credit_text(&release, "date");
                }
                if reply.country.is_empty() {
                    reply.country = credit_text(&release, "country");
                }
                if reply.country_name.is_empty() {
                    reply.country_name = country_name(&reply.country);
                }
                if reply.barcode.is_empty() {
                    reply.barcode = credit_text(&release, "barcode");
                }
                if reply.label.is_empty() {
                    reply.label = release
                        .get("label-info")
                        .and_then(serde_json::Value::as_array)
                        .and_then(|labels| labels.first())
                        .and_then(|info| info.get("label"))
                        .and_then(|label| label.get("name"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                }
                if reply.release_type.is_empty() {
                    reply.release_type = release
                        .get("release-group")
                        .and_then(|group| group.get("primary-type"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                }
            }
        }
    }
    reply.credits.sort_by(|left, right| {
        left.role
            .cmp(&right.role)
            .then_with(|| left.name.cmp(&right.name))
    });
    reply
        .credits
        .dedup_by(|left, right| left.role == right.role && left.name == right.name);
    reply
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CreditsCache {
    /// Bumped when the provider expansion changes; older entries are ignored
    /// so a sparse cached answer does not hide newly available relations.
    #[serde(default)]
    version: u32,
    #[serde(default)]
    entries: HashMap<String, TrackCreditsReply>,
    /// Albums whose performer-credit enrichment was checked (including a
    /// definitive no-match) so first-play jobs do not ask MusicBrainz again.
    #[serde(default)]
    album_artist_checked: HashSet<String>,
    /// Host-wide 429/503 cooldown deadline, preserved across restarts.
    #[serde(default)]
    cooldown_until_unix_ms: u64,
    /// Per-album retry deadline after a transient provider failure.
    #[serde(default)]
    album_retry_after_unix_ms: HashMap<String, u64>,
}

const CREDITS_CACHE_VERSION: u32 = 3;

#[derive(Debug, Default)]
struct LoadedCreditsCache {
    entries: HashMap<String, TrackCreditsReply>,
    album_artist_checked: HashSet<String>,
    cooldown_until_unix_ms: u64,
    album_retry_after_unix_ms: HashMap<String, u64>,
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn credit_cache_key(track: &CatalogTrack) -> String {
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
        track.id,
        track.title.trim().to_lowercase(),
        track.artist.trim().to_lowercase(),
        track.album.trim().to_lowercase(),
        track.duration_ms.unwrap_or(0),
    )
}

fn album_metadata_key(track: &CatalogTrack) -> String {
    let artist = if track.album_artist.trim().is_empty() {
        track.artist.trim()
    } else {
        track.album_artist.trim()
    };
    format!(
        "{}\u{1f}{}",
        artist.to_lowercase(),
        track.album.trim().to_lowercase()
    )
}

fn load_credits_cache(path: &Path) -> LoadedCreditsCache {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<CreditsCache>(&bytes).ok())
        .filter(|cache| cache.version == CREDITS_CACHE_VERSION)
        .map(|cache| LoadedCreditsCache {
            entries: cache.entries,
            album_artist_checked: cache.album_artist_checked,
            cooldown_until_unix_ms: cache.cooldown_until_unix_ms,
            album_retry_after_unix_ms: cache.album_retry_after_unix_ms,
        })
        .unwrap_or_default()
}

fn save_credits_cache(state: &State) {
    let Some(path) = state.credits_path.lock().unwrap().clone() else {
        return;
    };
    let entries = state.credits.lock().unwrap().clone();
    let album_artist_checked = state.album_artist_checked.lock().unwrap().clone();
    let album_retry_after_unix_ms = state.album_metadata_retry_after.lock().unwrap().clone();
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec_pretty(&CreditsCache {
        version: CREDITS_CACHE_VERSION,
        entries,
        album_artist_checked,
        cooldown_until_unix_ms: musicbrainz_cooldown_until_unix_ms(),
        album_retry_after_unix_ms,
    }) else {
        return;
    };
    let temporary = path.with_extension("json.tmp");
    if std::fs::write(&temporary, bytes).is_ok() {
        let _ = std::fs::rename(&temporary, &path);
    }
}

/// Queue one bounded album metadata job the first time a track from that
/// album is played or streamed. Repeated requests for the same album collapse
/// onto one in-flight job and completed albums are not queued again.
const ALBUM_METADATA_FAILURE_RETRY_SECS: u64 = 300;

fn catalog_album_tracks(state: &State, album_key: &str) -> Vec<CatalogTrack> {
    let library = state.library.read().unwrap();
    library
        .catalog
        .tracks
        .iter()
        .filter(|track| album_metadata_key(track) == album_key)
        .cloned()
        .collect()
}

fn artist_credit_cache_has_album(path: &Path, tracks: &[CatalogTrack]) -> bool {
    if tracks.is_empty() {
        return false;
    }
    let cached = load_artist_credit_overrides(path);
    !cached.is_empty()
        && tracks.iter().all(|track| {
            cached.contains_key(&artist_credit_key(
                track.artist.trim(),
                track.title.trim(),
                track.album.trim(),
            ))
        })
}

fn album_artist_credits_cached(state: &State, album_key: &str, tracks: &[CatalogTrack]) -> bool {
    if state
        .album_artist_checked
        .lock()
        .unwrap()
        .contains(album_key)
    {
        return true;
    }
    let Some(path) = state.artist_credits_path.lock().unwrap().clone() else {
        return true;
    };
    artist_credit_cache_has_album(&path, tracks)
}

fn album_metadata_locally_complete(
    state: &State,
    album_key: &str,
    tracks: &[CatalogTrack],
) -> bool {
    if tracks.is_empty() {
        return false;
    }
    let all_track_credits_cached = {
        let credits = state.credits.lock().unwrap();
        tracks
            .iter()
            .all(|track| credits.contains_key(&credit_cache_key(track)))
    };
    all_track_credits_cached && album_artist_credits_cached(state, album_key, tracks)
}

/// Queue one bounded album metadata job the first time a track from that
/// album is played or streamed. Repeated requests for the same album collapse
/// onto one in-flight job and completed or fully cached albums are not queued
/// again.
fn request_track_metadata(state: &State, track: &CatalogTrack) {
    if state.credits_path.lock().unwrap().is_none() {
        return;
    }
    if track.artist.trim().is_empty()
        || track.title.trim().is_empty()
        || track.album.trim().is_empty()
    {
        return;
    }
    let album_key = album_metadata_key(track);
    if state
        .album_metadata_done
        .lock()
        .unwrap()
        .contains(&album_key)
    {
        return;
    }
    let album_tracks = catalog_album_tracks(state, &album_key);
    if !album_tracks.is_empty() && album_metadata_locally_complete(state, &album_key, &album_tracks)
    {
        let inserted_checked = state
            .album_artist_checked
            .lock()
            .unwrap()
            .insert(album_key.clone());
        state
            .album_metadata_done
            .lock()
            .unwrap()
            .insert(album_key.clone());
        let removed_retry = state
            .album_metadata_retry_after
            .lock()
            .unwrap()
            .remove(&album_key)
            .is_some();
        if inserted_checked || removed_retry {
            save_credits_cache(state);
        }
        return;
    }
    let now_ms = unix_now_ms();
    if state
        .album_metadata_retry_after
        .lock()
        .unwrap()
        .get(&album_key)
        .is_some_and(|until| *until > now_ms)
    {
        return;
    }
    if musicbrainz_cooldown_remaining_secs().is_some() {
        return;
    }
    let Some(sender) = state.album_metadata_tx.lock().unwrap().clone() else {
        return;
    };
    if !state
        .album_metadata_queued
        .lock()
        .unwrap()
        .insert(album_key.clone())
    {
        return;
    }
    if sender
        .send(MetadataJob {
            album_key: album_key.clone(),
            track_id: track.id.clone(),
        })
        .is_err()
    {
        state
            .album_metadata_queued
            .lock()
            .unwrap()
            .remove(&album_key);
    }
}

enum AlbumMetadataOutcome {
    Done,
    Busy(u64),
    Failed,
    Missing,
}

fn merge_artist_credits_file(path: &Path, entries: &[ResolvedCreditEntry]) -> Result<bool, String> {
    let mut root = if path.is_file() {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|error| format!("{} is not JSON: {error}", path.display()))?;
        if !value.is_object() || value.get("version").and_then(serde_json::Value::as_u64) != Some(1)
        {
            serde_json::json!({ "version": 1, "entries": {}, "overrides": {} })
        } else {
            value
        }
    } else {
        serde_json::json!({ "version": 1, "entries": {}, "overrides": {} })
    };
    let object = root
        .as_object_mut()
        .ok_or_else(|| "artist credits cache root is not an object".to_owned())?;
    object
        .entry("entries".to_owned())
        .or_insert_with(|| serde_json::json!({}));
    object
        .entry("overrides".to_owned())
        .or_insert_with(|| serde_json::json!({}));
    if !object
        .get("entries")
        .is_some_and(serde_json::Value::is_object)
    {
        object.insert("entries".to_owned(), serde_json::json!({}));
    }
    if !object
        .get("overrides")
        .is_some_and(serde_json::Value::is_object)
    {
        object.insert("overrides".to_owned(), serde_json::json!({}));
    }
    let overrides = object
        .get("overrides")
        .and_then(serde_json::Value::as_object)
        .cloned()
        .unwrap_or_default();
    let entries_map = object
        .get_mut("entries")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| "artist credits entries is not an object".to_owned())?;
    let mut changed = false;
    for entry in entries {
        if overrides.contains_key(&entry.key) || entries_map.contains_key(&entry.key) {
            continue;
        }
        let value = serde_json::to_value(&entry.credits)
            .map_err(|error| format!("could not encode resolved credits: {error}"))?;
        entries_map.insert(entry.key.clone(), value);
        changed = true;
    }
    if !changed {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(&root)
        .map_err(|error| format!("could not encode artist credits: {error}"))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("could not write {}: {error}", temporary.display()))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("could not replace {}: {error}", path.display()))?;
    Ok(true)
}

fn run_album_metadata_job(state: &State, job: &MetadataJob) -> AlbumMetadataOutcome {
    let album_tracks = {
        let library = state.library.read().unwrap();
        let Some(anchor) = library
            .catalog
            .tracks
            .iter()
            .find(|track| track.id == job.track_id)
        else {
            return AlbumMetadataOutcome::Missing;
        };
        let key = album_metadata_key(anchor);
        library
            .catalog
            .tracks
            .iter()
            .filter(|track| album_metadata_key(track) == key)
            .cloned()
            .collect::<Vec<_>>()
    };
    let Some(anchor) = album_tracks.first().cloned() else {
        return AlbumMetadataOutcome::Missing;
    };
    if album_metadata_locally_complete(state, &job.album_key, &album_tracks) {
        let inserted = state
            .album_artist_checked
            .lock()
            .unwrap()
            .insert(job.album_key.clone());
        if inserted {
            save_credits_cache(state);
        }
        return AlbumMetadataOutcome::Done;
    }
    if let Some(remaining) = musicbrainz_cooldown_remaining_secs() {
        save_credits_cache(state);
        return AlbumMetadataOutcome::Busy(remaining);
    }
    let artist = if anchor.album_artist.trim().is_empty() {
        anchor.artist.trim().to_owned()
    } else {
        anchor.album_artist.trim().to_owned()
    };
    let album = anchor.album.trim().to_owned();
    let mut changed = false;

    let artist_credits_path = state.artist_credits_path.lock().unwrap().clone();
    if let Some(path) = artist_credits_path {
        let mut checked = state
            .album_artist_checked
            .lock()
            .unwrap()
            .contains(&job.album_key);
        if !checked && artist_credit_cache_has_album(&path, &album_tracks) {
            state
                .album_artist_checked
                .lock()
                .unwrap()
                .insert(job.album_key.clone());
            checked = true;
            changed = true;
        }
        if !checked && !artist.is_empty() && !album.is_empty() {
            let inputs = album_tracks
                .iter()
                .map(|track| AlbumCreditTrack {
                    raw_artist: track.artist.trim().to_owned(),
                    title: track.title.trim().to_owned(),
                    track_number: track.track_number,
                    duration_ms: track.duration_ms,
                })
                .collect::<Vec<_>>();
            if !inputs.is_empty()
                && inputs
                    .iter()
                    .all(|track| !track.raw_artist.is_empty() && !track.title.is_empty())
            {
                match resolve_album_artist_credits(&artist, &album, &inputs) {
                    Ok(entries) => {
                        if let Some(entries) = entries {
                            if let Err(error) = merge_artist_credits_file(&path, &entries) {
                                eprintln!("[sync] artist credits not saved: {error}");
                            }
                        }
                        state
                            .album_artist_checked
                            .lock()
                            .unwrap()
                            .insert(job.album_key.clone());
                        changed = true;
                    }
                    Err(error) => {
                        if let Some(remaining) = musicbrainz_cooldown_remaining_secs() {
                            save_credits_cache(state);
                            return AlbumMetadataOutcome::Busy(remaining);
                        }
                        eprintln!("[sync] performer credits lookup failed: {error}");
                        save_credits_cache(state);
                        return AlbumMetadataOutcome::Failed;
                    }
                }
            }
        }
    }

    let mut memo = CreditFetchMemo::default();
    for track in &album_tracks {
        let key = credit_cache_key(track);
        if state.credits.lock().unwrap().contains_key(&key) {
            continue;
        }
        let reply = fetch_track_credits_with_memo(track, &mut memo);
        if reply.status == "unavailable" {
            save_credits_cache(state);
            if let Some(remaining) = musicbrainz_cooldown_remaining_secs() {
                return AlbumMetadataOutcome::Busy(remaining);
            }
            eprintln!("[sync] track credits lookup unavailable: {}", reply.message);
            return AlbumMetadataOutcome::Failed;
        }
        state.credits.lock().unwrap().insert(key, reply);
        changed = true;
    }
    if changed {
        save_credits_cache(state);
    }
    AlbumMetadataOutcome::Done
}

fn metadata_worker_loop(
    state: Arc<State>,
    stop: Arc<AtomicBool>,
    receiver: mpsc::Receiver<MetadataJob>,
) {
    let mut pending: VecDeque<(MetadataJob, Instant)> = VecDeque::new();
    while !stop.load(Ordering::Acquire) {
        while let Ok(job) = receiver.try_recv() {
            if !pending
                .iter()
                .any(|(queued, _)| queued.album_key == job.album_key)
            {
                pending.push_back((job, Instant::now()));
            }
        }
        let now = Instant::now();
        if let Some(index) = pending.iter().position(|(_, ready)| *ready <= now) {
            let (job, _) = pending.remove(index).unwrap();
            match run_album_metadata_job(&state, &job) {
                AlbumMetadataOutcome::Done => {
                    state
                        .album_metadata_queued
                        .lock()
                        .unwrap()
                        .remove(&job.album_key);
                    state
                        .album_metadata_done
                        .lock()
                        .unwrap()
                        .insert(job.album_key.clone());
                    let removed_retry = state
                        .album_metadata_retry_after
                        .lock()
                        .unwrap()
                        .remove(&job.album_key)
                        .is_some();
                    if removed_retry {
                        save_credits_cache(&state);
                    }
                }
                AlbumMetadataOutcome::Busy(_seconds) => {
                    state
                        .album_metadata_queued
                        .lock()
                        .unwrap()
                        .remove(&job.album_key);
                }
                AlbumMetadataOutcome::Failed => {
                    state
                        .album_metadata_queued
                        .lock()
                        .unwrap()
                        .remove(&job.album_key);
                    state.album_metadata_retry_after.lock().unwrap().insert(
                        job.album_key.clone(),
                        unix_now_ms().saturating_add(ALBUM_METADATA_FAILURE_RETRY_SECS * 1_000),
                    );
                    save_credits_cache(&state);
                }
                AlbumMetadataOutcome::Missing => {
                    state
                        .album_metadata_queued
                        .lock()
                        .unwrap()
                        .remove(&job.album_key);
                }
            }
            continue;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn serve_credits(request: Request, state: &State, id: &str) {
    let track = {
        let library = state.library.read().unwrap();
        library
            .catalog
            .tracks
            .iter()
            .find(|track| track.id == id)
            .cloned()
    };
    let Some(track) = track else {
        respond_text(request, 404, "that track is not in this catalog");
        return;
    };
    let key = credit_cache_key(&track);
    if let Some(cached) = state.credits.lock().unwrap().get(&key).cloned() {
        respond_json(request, 200, &cached);
        return;
    }
    let album_key = album_metadata_key(&track);
    request_track_metadata(state, &track);
    let retry_waiting = state
        .album_metadata_retry_after
        .lock()
        .unwrap()
        .get(&album_key)
        .copied()
        .is_some_and(|until| until > unix_now_ms());
    if retry_waiting && musicbrainz_cooldown_remaining_secs().is_none() {
        respond_json(
            request,
            200,
            &unavailable_credits(
                "MusicBrainz could not be reached; credits will retry later.".to_owned(),
            ),
        );
        return;
    }
    let message = if musicbrainz_cooldown_remaining_secs().is_some() {
        "MusicBrainz is busy; credits will refresh automatically."
    } else if state.credits_path.lock().unwrap().is_none() {
        "MusicBrainz credits are unavailable on this host."
    } else {
        "MusicBrainz credits are being fetched for this album\u{2026}"
    };
    respond_json(
        request,
        200,
        &TrackCreditsReply {
            status: "pending".to_owned(),
            message: message.to_owned(),
            attribution: "MusicBrainz".to_owned(),
            ..Default::default()
        },
    );
}

#[derive(Debug, Deserialize)]
struct LrclibRecord {
    #[serde(default)]
    id: Option<i64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default, rename = "trackName")]
    track_name: Option<String>,
    #[serde(default, rename = "artistName")]
    artist_name: Option<String>,
    #[serde(default, rename = "albumName")]
    album_name: Option<String>,
    #[serde(default, rename = "plainLyrics")]
    plain_lyrics: Option<String>,
    #[serde(default, rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(default)]
    lyricsfile: Option<String>,
}

#[derive(Debug)]
enum LrclibHttp {
    Ok(String),
    NotFound,
    Retry(Option<u64>),
    Unavailable,
}

fn lrclib_base_url() -> String {
    std::env::var("ETERNAL_LRCLIB_BASE_URL")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| LRCLIB_DEFAULT_BASE_URL.to_owned())
}

fn lrclib_artist_candidates(track: &CatalogTrack) -> Vec<String> {
    let mut artists = Vec::new();
    for value in [&track.artist, &track.album_artist] {
        let value = value.trim();
        if value.is_empty()
            || artists
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(value))
        {
            continue;
        }
        artists.push(value.to_owned());
    }
    artists
}

fn lrclib_params(track: &CatalogTrack, artist: &str) -> String {
    let mut params = lrclib_search_params(track, artist);
    if let Some(duration) = track.duration_ms.filter(|value| *value > 0) {
        params.push_str(&format!("&duration={}", (duration + 500) / 1000));
    }
    params
}

fn lrclib_search_params(track: &CatalogTrack, artist: &str) -> String {
    let mut params = format!(
        "track_name={}&artist_name={}",
        query_value(&track.title),
        query_value(artist)
    );
    let album = album_base_title(&track.album);
    if !album.is_empty() {
        params.push_str(&format!("&album_name={}", query_value(&album)));
    }
    params
}

/// Provider albums usually use the standard release title while a local file
/// may be tagged as a deluxe, expanded, special or bonus edition. Keep the
/// edition-specific part for display, but match against the base release.
fn album_base_title(value: &str) -> String {
    let mut base = value.trim().to_owned();
    loop {
        let trimmed = base.trim_end();
        let Some((open, close)) = trimmed.chars().last().and_then(|last| match last {
            ')' => Some(('(', ')')),
            ']' => Some(('[', ']')),
            _ => None,
        }) else {
            break;
        };
        let Some(start) = trimmed.rfind(open) else {
            break;
        };
        let suffix = trimmed[start + 1..trimmed.len() - 1].to_ascii_lowercase();
        let edition = [
            "deluxe",
            "expanded",
            "special",
            "bonus",
            "remaster",
            "anniversary",
            "japanese",
            "target",
            "exclusive",
        ]
        .iter()
        .any(|word| suffix.contains(word));
        if !edition {
            break;
        }
        base = trimmed[..start]
            .trim_end()
            .trim_end_matches('-')
            .trim_end()
            .to_owned();
        if base.is_empty() {
            break;
        }
        let _ = close;
    }
    base
}

fn fetch_lrclib(track: &CatalogTrack, base_url: &str, user_agent: &str, limit: u64) -> LyricsReply {
    let mut best: Option<LrclibRecord> = None;
    let mut retry_after: Option<Option<u64>> = None;
    for artist in lrclib_artist_candidates(track) {
        let path = format!("/api/get?{}", lrclib_params(track, &artist));
        match lrclib_get(base_url, &path, user_agent, limit) {
            LrclibHttp::Ok(body) => {
                let Some(record) = parse_lrclib_record(&body) else {
                    continue;
                };
                if !record_matches_track(&record, track) {
                    continue;
                }
                if best
                    .as_ref()
                    .map(|current| record_better(&record, current, track))
                    .unwrap_or(true)
                {
                    best = Some(record);
                }
            }
            LrclibHttp::NotFound => {}
            LrclibHttp::Retry(seconds) => retry_after = Some(seconds),
            LrclibHttp::Unavailable => {}
        }
    }
    if let Some(record) = best {
        return record_to_reply(record);
    }
    if let Some(seconds) = retry_after {
        return unavailable_with_retry(seconds);
    }
    match search_lrclib(track, base_url, user_agent, limit) {
        Ok(Some(record)) => record_to_reply(record),
        Ok(None) => not_found_lyrics(),
        Err(seconds) => unavailable_with_retry(seconds),
    }
}

/// Fetch a known provider record directly. This is kept for provider-record
/// refresh and manual matching; the normal lookup path uses metadata first.
#[allow(dead_code)]
fn fetch_lrclib_by_id(id: i64, base_url: &str, user_agent: &str, limit: u64) -> LyricsReply {
    match lrclib_get(base_url, &format!("/api/get/{id}"), user_agent, limit) {
        LrclibHttp::Ok(body) => parse_lrclib_record(&body)
            .map(record_to_reply)
            .unwrap_or_else(unavailable_lyrics),
        LrclibHttp::NotFound => not_found_lyrics(),
        LrclibHttp::Retry(seconds) => unavailable_with_retry(seconds),
        LrclibHttp::Unavailable => unavailable_lyrics(),
    }
}

fn search_lrclib(
    track: &CatalogTrack,
    base_url: &str,
    user_agent: &str,
    limit: u64,
) -> std::result::Result<Option<LrclibRecord>, Option<u64>> {
    let path = format!(
        "/api/search?{}",
        lrclib_search_params(track, track.artist.trim())
    );
    let body = match lrclib_get(base_url, &path, user_agent, limit) {
        LrclibHttp::Ok(body) => body,
        LrclibHttp::NotFound => return Ok(None),
        LrclibHttp::Retry(seconds) => return Err(seconds),
        LrclibHttp::Unavailable => return Err(None),
    };
    let records: Vec<LrclibRecord> = serde_json::from_str(&body).map_err(|_| None)?;
    let mut matches: Vec<LrclibRecord> = records
        .into_iter()
        .filter(|record| record_matches_track(record, track))
        .collect();
    // Ambiguous results are never selected automatically.
    Ok((matches.len() == 1).then(|| matches.remove(0)))
}

fn record_matches_track(record: &LrclibRecord, track: &CatalogTrack) -> bool {
    let title_matches = record
        .track_name
        .as_deref()
        .map(|value| same_text(value, &track.title))
        .unwrap_or(false);
    let album_matches = record
        .album_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(|value| album_base_title(value) == album_base_title(&track.album))
        .unwrap_or(true);
    let artist_score = artist_match_score(record, track);
    title_matches
        && album_matches
        && duration_matches(record.duration, track.duration_ms)
        && (artist_score.0 > 0 || (track.artist.trim().is_empty() && artist_score.1 > 0))
}

fn record_better(candidate: &LrclibRecord, current: &LrclibRecord, track: &CatalogTrack) -> bool {
    let candidate_score = artist_match_score(candidate, track);
    let current_score = artist_match_score(current, track);
    if candidate_score.0 != current_score.0 {
        return candidate_score.0 > current_score.0;
    }
    if candidate_score.1 != current_score.1 {
        return candidate_score.1 > current_score.1;
    }
    let candidate_album = record_album_matches(candidate, track);
    let current_album = record_album_matches(current, track);
    if candidate_album != current_album {
        return candidate_album;
    }
    duration_distance(candidate.duration, track.duration_ms)
        < duration_distance(current.duration, track.duration_ms)
}

fn record_album_matches(record: &LrclibRecord, track: &CatalogTrack) -> bool {
    record
        .album_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(|value| album_base_title(value) == album_base_title(&track.album))
        .unwrap_or(false)
}

fn artist_match_score(record: &LrclibRecord, track: &CatalogTrack) -> (usize, usize) {
    let Some(candidate) = record.artist_name.as_deref() else {
        return (0, 0);
    };
    let candidate = artist_tokens(candidate);
    let artist_hits = artist_tokens(&track.artist)
        .intersection(&candidate)
        .count();
    let album_hits = artist_tokens(&track.album_artist)
        .intersection(&candidate)
        .count();
    (artist_hits, album_hits)
}

fn artist_tokens(value: &str) -> HashSet<String> {
    value
        .split(|character| matches!(character, ',' | ';' | '/' | '&'))
        .map(|part| part.trim().to_lowercase())
        .filter(|part| !part.is_empty())
        .collect()
}

fn duration_distance(provider_seconds: Option<f64>, local_ms: Option<u64>) -> u64 {
    let (Some(provider_seconds), Some(local_ms)) = (provider_seconds, local_ms) else {
        return u64::MAX;
    };
    (provider_seconds * 1000.0 - local_ms as f64).abs().round() as u64
}

fn same_text(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

const LYRICS_DURATION_TOLERANCE_MS: f64 = 6_000.0;

fn duration_matches(provider_seconds: Option<f64>, local_ms: Option<u64>) -> bool {
    let (Some(provider_seconds), Some(local_ms)) = (provider_seconds, local_ms) else {
        return true;
    };
    (provider_seconds * 1000.0 - local_ms as f64).abs() <= LYRICS_DURATION_TOLERANCE_MS
}

fn parse_lrclib_record(body: &str) -> Option<LrclibRecord> {
    serde_json::from_str(body).ok()
}

fn record_to_reply(record: LrclibRecord) -> LyricsReply {
    let duration_ms = record
        .duration
        .map(|seconds| (seconds.max(0.0) * 1000.0) as u64);
    if record.instrumental {
        return LyricsReply {
            status: "instrumental".to_owned(),
            document: Some(eternal_core::lyrics::LyricsDocument {
                source: "lrclib".to_owned(),
                instrumental: true,
                provider_id: record.id,
                attribution: "LRCLIB".to_owned(),
                duration_ms,
                ..eternal_core::lyrics::LyricsDocument::default()
            }),
            retry_after_seconds: None,
        };
    }

    // Lyricsfile is the richest representation. Parse it even when the
    // provider reports no word sync: line-level annotations may still exist.
    let mut document = record
        .lyricsfile
        .as_deref()
        .and_then(|file| eternal_core::lyrics::parse_lyricsfile("lrclib", "LRCLIB", file));
    if document.is_none() {
        document = if let Some(synced) = record.synced_lyrics.as_deref() {
            Some(eternal_core::lyrics::parse_lrc("lrclib", "LRCLIB", synced))
        } else {
            record
                .plain_lyrics
                .as_deref()
                .map(|plain| eternal_core::lyrics::plain_document("lrclib", "LRCLIB", plain))
        };
    }
    let Some(mut document) = document else {
        return not_found_lyrics();
    };
    if document.is_empty() {
        return not_found_lyrics();
    }
    document.provider_id = record.id;
    document.duration_ms = duration_ms;
    LyricsReply {
        status: "found".to_owned(),
        document: Some(document),
        retry_after_seconds: None,
    }
}

fn lrclib_get(base_url: &str, path: &str, user_agent: &str, limit: u64) -> LrclibHttp {
    let url = format!("{base_url}{path}");
    let response = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(LRCLIB_TIMEOUT_SECS))
        .build()
        .get(&url)
        .set("User-Agent", user_agent)
        .call();
    match response {
        Ok(response) => read_lrclib_body(response, limit),
        Err(ureq::Error::Status(404, _)) => LrclibHttp::NotFound,
        Err(ureq::Error::Status(code, response)) if code == 429 || code >= 500 => {
            LrclibHttp::Retry(retry_after_seconds(&response))
        }
        Err(_) => LrclibHttp::Unavailable,
    }
}

fn read_lrclib_body(response: ureq::Response, limit: u64) -> LrclibHttp {
    let mut body = String::new();
    if response
        .into_reader()
        .take(limit)
        .read_to_string(&mut body)
        .is_err()
    {
        return LrclibHttp::Unavailable;
    }
    LrclibHttp::Ok(body)
}

fn retry_after_seconds(response: &ureq::Response) -> Option<u64> {
    response
        .header("Retry-After")
        .and_then(|value| value.trim().parse::<u64>().ok())
}

fn should_cache_lyrics(reply: &LyricsReply) -> bool {
    matches!(reply.status.as_str(), "found" | "instrumental")
}

fn not_found_lyrics() -> LyricsReply {
    LyricsReply {
        status: "not_found".to_owned(),
        document: None,
        retry_after_seconds: None,
    }
}

fn unavailable_with_retry(seconds: Option<u64>) -> LyricsReply {
    LyricsReply {
        status: "unavailable".to_owned(),
        document: None,
        retry_after_seconds: seconds,
    }
}

fn unavailable_lyrics() -> LyricsReply {
    LyricsReply {
        status: "unavailable".to_owned(),
        document: None,
        retry_after_seconds: None,
    }
}

fn query_value(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(*byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn serve_artwork(request: Request, state: &State, id: &str) {
    let query = request
        .url()
        .split_once('?')
        .map(|(_, query)| query)
        .unwrap_or_default();
    let width = query_parameter(query, "w")
        .and_then(|value| value.parse::<u32>().ok())
        .map(|value| value.clamp(64, 1600));
    let source = state.library.read().unwrap().sources.get(id).cloned();
    let Some(source) = source else {
        respond_text(request, 404, "this track has no artwork");
        return;
    };
    let artwork_key = artwork_cache_key(&source);
    let artwork = if let Some(width) = width.filter(|width| *width <= 512) {
        // Browsing cards ask for a small derivative. Extract that size directly
        // instead of producing a 1600 px image and decoding it again. Keep the
        // full-size cache untouched for the player's 1536 px request.
        let size_key = format!("{artwork_key}@{width}");
        let cached = state.artwork_sizes.lock().unwrap().get(&size_key).cloned();
        cached.unwrap_or_else(|| {
            let full = state.artwork.lock().unwrap().get(&artwork_key).cloned();
            let resized = full
                .flatten()
                .and_then(|artwork| resize_artwork(&artwork.bytes, width))
                .or_else(|| load_artwork_at(&source, Some(width)));
            state
                .artwork_sizes
                .lock()
                .unwrap()
                .insert(size_key, resized.clone());
            resized
        })
    } else {
        let cached = state.artwork.lock().unwrap().get(&artwork_key).cloned();
        let full = cached.unwrap_or_else(|| {
            let loaded = load_artwork_at(&source, None);
            state
                .artwork
                .lock()
                .unwrap()
                .insert(artwork_key.clone(), loaded.clone());
            loaded
        });
        match (full, width) {
            (None, _) => None,
            (Some(artwork), None) => Some(artwork),
            (Some(artwork), Some(width)) => {
                let size_key = format!("{artwork_key}@{width}");
                let cached = state.artwork_sizes.lock().unwrap().get(&size_key).cloned();
                cached.unwrap_or_else(|| {
                    let resized = resize_artwork(&artwork.bytes, width);
                    state
                        .artwork_sizes
                        .lock()
                        .unwrap()
                        .insert(size_key, resized.clone());
                    resized
                })
            }
        }
    };
    match artwork {
        Some(artwork) => {
            let etag = artwork_etag(&artwork.bytes);
            let response = Response::from_data(artwork.bytes.as_ref().clone())
                .with_status_code(StatusCode(200))
                .with_header(header("Content-Type", artwork.mime))
                .with_header(header(
                    "Cache-Control",
                    "private, max-age=31536000, immutable",
                ))
                .with_header(header("ETag", &etag));
            let _ = request.respond(response);
        }
        None => respond_text(request, 404, "this track has no artwork"),
    }
}

fn resize_artwork(bytes: &[u8], width: u32) -> Option<Artwork> {
    if bytes.len() > 32 * 1024 * 1024 {
        return None;
    }
    let image = image::load_from_memory(bytes).ok()?;
    let resized = image.thumbnail(width, u32::MAX);
    let rgb = resized.to_rgb8();
    let mut output = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output, 82)
        .encode_image(&rgb)
        .ok()?;
    Some(Artwork {
        bytes: Arc::new(output),
        mime: "image/jpeg",
    })
}

fn artwork_etag(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let hex = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("\"{hex}\"")
}

/// One cache entry per actual cover, not per track. Albums and folders share a
/// cover path, so requesting ten rows of one album does not run ten extractions.
fn artwork_cache_key(source: &Source) -> String {
    if let Some(path) = &source.album_artwork {
        return format!("album:{}", path.display());
    }
    if let Some(path) = &source.artwork {
        return format!("folder:{}", path.display());
    }
    format!("track:{}", source.path.display())
}

/// Prefer a folder cover the scan already found; otherwise take the first
/// embedded picture. The latter needs ffmpeg, and its absence is a missing
/// cover rather than a failed catalog.
#[cfg(test)]
fn load_artwork(source: &Source) -> Option<Artwork> {
    load_artwork_at(source, None)
}

fn load_artwork_at(source: &Source, width: Option<u32>) -> Option<Artwork> {
    // The album's primary cover is authoritative for every track in the album.
    // This is what keeps a split-folder release consistent when one source file
    // carries a different embedded picture.
    if let Some(path) = &source.album_artwork {
        if let Ok(bytes) = std::fs::read(path) {
            return artwork_from_bytes(bytes, image_mime(path), width);
        }
    }
    // A manually replaced cover is embedded in the music file, so compare the
    // file and folder-cover timestamps. An edited file wins over a stale loose
    // cover; otherwise the cheaper folder cover remains the first choice.
    let embedded_is_newer = source
        .artwork
        .as_ref()
        .and_then(|folder| {
            let file = std::fs::metadata(&source.path).ok()?.modified().ok()?;
            let cover = std::fs::metadata(folder).ok()?.modified().ok()?;
            Some(file > cover)
        })
        .unwrap_or(true);
    let embedded = if embedded_is_newer {
        extract_embedded_artwork(&source.path, width)
    } else {
        None
    };
    if let Some(artwork) = embedded {
        return Some(artwork);
    }
    if let Some(path) = &source.artwork {
        if let Ok(bytes) = std::fs::read(path) {
            return artwork_from_bytes(bytes, image_mime(path), width);
        }
    }
    extract_embedded_artwork(&source.path, width)
}

fn artwork_from_bytes(bytes: Vec<u8>, mime: &'static str, width: Option<u32>) -> Option<Artwork> {
    match width {
        Some(width) => resize_artwork(&bytes, width),
        None => Some(Artwork {
            bytes: Arc::new(bytes),
            mime,
        }),
    }
}

fn extract_embedded_artwork(path: &Path, width: Option<u32>) -> Option<Artwork> {
    let ffmpeg = std::env::var_os("ETERNAL_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    // The full player requests a 1536 px bitmap. Browsing cards request a small
    // derivative, which is produced directly instead of writing 1600 px and
    // decoding it again.
    let scale = width
        .map(|width| format!("scale='min({width},iw)':-2"))
        .unwrap_or_else(|| "scale='min(1600,iw)':-2".to_owned());
    let mut command = std::process::Command::new(ffmpeg);
    command
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-c:v",
            "mjpeg",
            "-q:v",
            "3",
            "-f",
            "image2pipe",
            "pipe:1",
        ])
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }
    Some(Artwork {
        bytes: Arc::new(output.stdout),
        mime: "image/jpeg",
    })
}

fn image_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    }
}

/// Read one query parameter, decoding percent escapes and `+` as spaces.
///
/// The sync protocol keeps query values simple; this is not a general URL
/// parser and deliberately leaves malformed escapes as their source text.
fn query_parameter(query: &str, wanted: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == wanted).then(|| percent_decode(value))
    })
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                match u8::from_str_radix(
                    std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or(""),
                    16,
                ) {
                    Ok(byte) => {
                        decoded.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        decoded.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn authorized(request: &Request, state: &State) -> bool {
    authenticated_presence_owner(request, state).is_some()
}

fn authenticated_presence_owner(request: &Request, state: &State) -> Option<(String, String)> {
    let token = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Authorization"))
        .and_then(|header| header.value.as_str().strip_prefix("Bearer "))
        .map(str::trim)?;
    let hash = token_hash(token);
    let name = state.tokens.lock().unwrap().get(&hash).cloned()?;
    Some((hash, name))
}

enum RangeRequest {
    Full,
    Partial { start: u64, end: u64 },
    Invalid,
}

fn parse_range(value: Option<&str>, size: u64) -> RangeRequest {
    let Some(value) = value else {
        return RangeRequest::Full;
    };
    let Some(spec) = value.trim().strip_prefix("bytes=") else {
        return RangeRequest::Invalid;
    };
    if spec.contains(',') {
        return RangeRequest::Invalid;
    }
    let Some((first, last)) = spec.split_once('-') else {
        return RangeRequest::Invalid;
    };
    let first = first.trim();
    let last = last.trim();
    if first.is_empty() {
        let Ok(suffix) = last.parse::<u64>() else {
            return RangeRequest::Invalid;
        };
        if suffix == 0 || size == 0 {
            return RangeRequest::Invalid;
        }
        let start = size.saturating_sub(suffix);
        return RangeRequest::Partial {
            start,
            end: size - 1,
        };
    }
    let Ok(start) = first.parse::<u64>() else {
        return RangeRequest::Invalid;
    };
    if start >= size {
        return RangeRequest::Invalid;
    }
    let end = if last.is_empty() {
        size - 1
    } else {
        match last.parse::<u64>() {
            Ok(end) if end >= start => end.min(size - 1),
            _ => return RangeRequest::Invalid,
        }
    };
    RangeRequest::Partial { start, end }
}

/// A download filename header that is valid ASCII even when the source file
/// uses a typographic character. The RFC 6266 extended value carries the real
/// UTF-8 name; the quoted fallback keeps old clients working.
fn content_disposition(name: &str) -> String {
    let fallback: String = name
        .chars()
        .map(|character| {
            if character.is_ascii()
                && !character.is_ascii_control()
                && character != '"'
                && character != '\\'
            {
                character
            } else {
                '_'
            }
        })
        .collect();
    let mut encoded = String::new();
    for byte in name.as_bytes() {
        let allowed = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'!' | b'#' | b'$' | b'&' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~'
            );
        if allowed {
            encoded.push(char::from(*byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

fn serve_track(
    request: Request,
    state: &State,
    id: &str,
    download: bool,
    quality: &str,
    request_id: &str,
    listener: SocketAddr,
) {
    let (source, catalog_track) = {
        let library = state.library.read().unwrap();
        (
            library.sources.get(id).cloned(),
            library
                .catalog
                .tracks
                .iter()
                .find(|track| track.id == id)
                .cloned(),
        )
    };
    let Some(source) = source else {
        record_for(
            &request,
            state,
            request_id,
            listener,
            Some(404),
            "media",
            "unknown track",
        );
        respond_text(request, 404, "that track is not in this catalog");
        return;
    };
    if let Some(track) = catalog_track.as_ref() {
        request_track_metadata(state, track);
    }
    if source
        .path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("flac"))
    {
        if let Err(error) = eternal_core::encode::ensure_flac_seektable(&source.path) {
            eprintln!(
                "[sync] could not add a FLAC seek table to {}: {error:#}",
                source.path.display()
            );
        }
    }
    let (path, size, mime) = match quality {
        "" | "original" => (source.path, source.size, source.mime),
        "mobile" => match mobile_copy(&source, state) {
            Ok(path) => match std::fs::metadata(&path) {
                Ok(metadata) => (path, metadata.len(), "audio/mp4".to_owned()),
                Err(error) => {
                    record_for(
                        &request,
                        state,
                        request_id,
                        listener,
                        Some(500),
                        "media",
                        "could not size the mobile stream",
                    );
                    respond_text(
                        request,
                        500,
                        &format!("could not size the mobile stream: {error}"),
                    );
                    return;
                }
            },
            Err(error) => {
                record_for(
                    &request,
                    state,
                    request_id,
                    listener,
                    Some(500),
                    "media",
                    "could not prepare the mobile stream",
                );
                respond_text(
                    request,
                    500,
                    &format!("could not prepare the mobile stream: {error:#}"),
                );
                return;
            }
        },
        other => {
            record_for(
                &request,
                state,
                request_id,
                listener,
                Some(400),
                "media",
                "unknown quality",
            );
            respond_text(request, 400, &format!("unknown quality \"{other}\""));
            return;
        }
    };
    let range_header = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Range"))
        .map(|header| header.value.as_str().to_owned());
    let range = parse_range(range_header.as_deref(), size);
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(error) => {
            record_for(
                &request,
                state,
                request_id,
                listener,
                Some(500),
                "media",
                "could not open the track",
            );
            respond_text(request, 500, &format!("could not read the track: {error}"));
            return;
        }
    };
    let mut headers = vec![
        header("Content-Type", &mime),
        header("Accept-Ranges", "bytes"),
        header("Cache-Control", "no-store"),
    ];
    if download {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("track");
        headers.push(header("Content-Disposition", &content_disposition(name)));
        if let Some(digest) = digest_for(state, &format!("{id}:{quality}"), &path) {
            headers.push(header("X-Eternal-Sha256", &digest));
        }
    }
    match range {
        RangeRequest::Invalid => {
            record_for(
                &request,
                state,
                request_id,
                listener,
                Some(416),
                "media-range",
                "invalid range",
            );
            headers.push(header("Content-Range", &format!("bytes */{size}")));
            let response = Response::from_data(Vec::new())
                .with_status_code(StatusCode(416))
                .with_header(header("Content-Length", "0"));
            let _ = request.respond(with_headers(response, headers));
        }
        RangeRequest::Full => {
            let Ok(length) = usize::try_from(size) else {
                record_for(
                    &request,
                    state,
                    request_id,
                    listener,
                    Some(413),
                    "media",
                    "track exceeds platform size limit",
                );
                respond_text(request, 413, "track exceeds this platform's size limit");
                return;
            };
            record_for(
                &request,
                state,
                request_id,
                listener,
                Some(200),
                "media",
                "full response",
            );
            // tiny-http otherwise falls back to chunked transfer encoding,
            // which hides the total length from Media3. ExoPlayer needs that
            // length to build the FLAC binary-search seek map for files that
            // do not carry a SEEKTABLE. State the length explicitly on both
            // the full and partial responses.
            headers.push(header("Content-Length", &length.to_string()));
            let body = TransferReader {
                inner: file.take(size),
                stopping: state.stopping.clone(),
            };
            let response = Response::new(StatusCode(200), headers, body, Some(length), None)
                .with_chunked_threshold(usize::MAX);
            let _ = request.respond(response);
        }
        RangeRequest::Partial { start, end } => {
            if file.seek(SeekFrom::Start(start)).is_err() {
                record_for(
                    &request,
                    state,
                    request_id,
                    listener,
                    Some(500),
                    "media-range",
                    "seek failed",
                );
                respond_text(request, 500, "could not seek the track");
                return;
            }
            let length = end - start + 1;
            let Ok(body_length) = usize::try_from(length) else {
                record_for(
                    &request,
                    state,
                    request_id,
                    listener,
                    Some(413),
                    "media-range",
                    "range exceeds platform size limit",
                );
                respond_text(request, 413, "range exceeds this platform's size limit");
                return;
            };
            record_for(
                &request,
                state,
                request_id,
                listener,
                Some(206),
                "media-range",
                &format!("bytes {start}-{end}/{size}"),
            );
            headers.push(header(
                "Content-Range",
                &format!("bytes {start}-{end}/{size}"),
            ));
            headers.push(header("Content-Length", &body_length.to_string()));
            let body = TransferReader {
                inner: file.take(length),
                stopping: state.stopping.clone(),
            };
            let response = Response::new(StatusCode(206), headers, body, Some(body_length), None)
                .with_chunked_threshold(usize::MAX);
            let _ = request.respond(response);
        }
    }
}

/// Bound memory to the HTTP copy buffer and abort future reads on host stop.
struct TransferReader<R> {
    inner: R,
    stopping: Arc<AtomicBool>,
}
impl<R: Read> Read for TransferReader<R> {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        if self.stopping.load(Ordering::Acquire) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                "library sharing stopped",
            ));
        }
        self.inner.read(bytes)
    }
}

fn mobile_cache_key(path: &Path, size: u64, modified: u128) -> String {
    token_hash(&format!("{}\0{size}\0{modified}", path.to_string_lossy()))
}

/// A small, cached AAC copy for `quality=mobile`. The source is untouched and
/// the original remains the default; the first request pays the transcode.
fn mobile_copy(source: &Source, state: &State) -> Result<PathBuf> {
    let cache = std::env::temp_dir().join("eternal-stream-cache");
    std::fs::create_dir_all(&cache).context("creating the stream cache")?;
    let metadata = std::fs::metadata(&source.path).context("reading the stream source")?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|time| time.as_nanos())
        .unwrap_or(0);
    let output = cache.join(format!(
        "{}.m4a",
        mobile_cache_key(&source.path, metadata.len(), modified)
    ));
    let job = state
        .transcodes
        .lock()
        .unwrap()
        .entry(output.clone())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone();
    let _job = job.lock().unwrap();
    if state.stopping.load(Ordering::Acquire) {
        bail!("library sharing stopped");
    }
    if output.is_file() {
        return Ok(output);
    }
    let temporary = output.with_extension(format!("{}.tmp.m4a", random_token()?));
    let ffmpeg = std::env::var_os("ETERNAL_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let mut command = std::process::Command::new(ffmpeg);
    command
        .args(["-v", "error", "-y", "-i"])
        .arg(&source.path)
        .args([
            "-vn",
            "-c:a",
            "aac",
            "-b:a",
            "256k",
            "-movflags",
            "+faststart",
        ])
        .arg(&temporary)
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .context("running ffmpeg for the mobile stream")?;
    let status = loop {
        if state.stopping.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&temporary);
            bail!("library sharing stopped");
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&temporary);
                return Err(error).context("waiting for stream conversion");
            }
        }
    };
    if !status.success() {
        let _ = std::fs::remove_file(&temporary);
        anyhow::bail!("ffmpeg could not transcode this track");
    }
    if let Err(error) = std::fs::rename(&temporary, &output) {
        let _ = std::fs::remove_file(&temporary);
        if !output.is_file() {
            return Err(error).context("publishing the mobile stream");
        }
    }
    Ok(output)
}

fn digest_for(state: &State, id: &str, path: &Path) -> Option<String> {
    if let Some(digest) = state.digests.lock().unwrap().get(id) {
        return Some(digest.clone());
    }
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    state
        .digests
        .lock()
        .unwrap()
        .insert(id.to_owned(), digest.clone());
    Some(digest)
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("static response header")
}

fn with_headers<R: Read>(response: Response<R>, headers: Vec<Header>) -> Response<R> {
    headers
        .into_iter()
        .fold(response, |response, header| response.with_header(header))
}

fn respond_json<T: Serialize>(request: Request, status: u16, value: &T) {
    match serde_json::to_vec(value) {
        Ok(body) => {
            let response = Response::from_data(body)
                .with_status_code(StatusCode(status))
                .with_header(header("Content-Type", "application/json"));
            let _ = request.respond(response);
        }
        Err(error) => respond_text(
            request,
            500,
            &format!("could not encode the response: {error}"),
        ),
    }
}

fn respond_text(request: Request, status: u16, message: &str) {
    let response = Response::from_string(message)
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", "text/plain; charset=utf-8"));
    let _ = request.respond(response);
}

fn respond_too_many(request: Request, retry_after_seconds: u64) {
    let response = Response::from_string("too many pairing attempts; try again later")
        .with_status_code(StatusCode(429))
        .with_header(header("Content-Type", "text/plain; charset=utf-8"))
        .with_header(header("Retry-After", &retry_after_seconds.to_string()));
    let _ = request.respond(response);
}

fn token_hash(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn tls_fingerprint(state: &State) -> String {
    state
        .tls
        .as_ref()
        .map(|identity| identity.fingerprint().to_owned())
        .unwrap_or_default()
}

fn default_devices_path() -> Option<PathBuf> {
    default_config_dir().map(|directory| directory.join("sync-devices.json"))
}
fn load_devices(path: &Path) -> HashMap<String, String> {
    let Ok(bytes) = std::fs::read(path) else {
        return HashMap::new();
    };
    match serde_json::from_slice::<Vec<DeviceRecord>>(&bytes) {
        Ok(records) => records
            .into_iter()
            .map(|record| (record.token_sha256, record.name))
            .collect(),
        Err(error) => {
            eprintln!("[sync] could not read {}: {error}", path.display());
            HashMap::new()
        }
    }
}
fn load_device_download_summaries(path: &Path) -> HashMap<String, DeviceDownloadSummary> {
    let all: HashMap<String, DeviceDownloads> = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    all.into_iter()
        .map(|(name, usage)| {
            (
                name,
                DeviceDownloadSummary {
                    downloads: usage.downloads.len(),
                    subscriptions: usage.subscriptions.len(),
                },
            )
        })
        .collect()
}

fn save_device_downloads(path: &Path, devices: &HashMap<String, DeviceDownloads>) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(devices)?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

fn save_devices(path: &Path, tokens: &HashMap<String, String>) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let records: Vec<DeviceRecord> = tokens
        .iter()
        .map(|(hash, name)| DeviceRecord {
            name: name.clone(),
            token_sha256: hash.clone(),
        })
        .collect();
    let bytes = serde_json::to_vec_pretty(&records)?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}
fn random_bytes() -> Result<[u8; 32]> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| anyhow::anyhow!("no OS randomness: {error}"))?;
    Ok(bytes)
}

fn random_token() -> Result<String> {
    Ok(random_bytes()?
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn random_code() -> Result<String> {
    let bytes = random_bytes()?;
    let value = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) % 1_000_000;
    Ok(format!("{value:06}"))
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Desktop".to_owned())
}

/// Authenticate the route metadata a paired client sees in the LAN beacon.
/// The key is delivered only during pairing; the beacon itself is public.
fn route_signature(route_key: &str, host_id: &str, routes: &[String]) -> String {
    let mut message =
        Vec::with_capacity(host_id.len() + routes.iter().map(String::len).sum::<usize>());
    message.extend_from_slice(host_id.as_bytes());
    for route in routes {
        message.push(b'\n');
        message.extend_from_slice(route.as_bytes());
    }
    let mut key = [0u8; 64];
    if route_key.len() > 64 {
        key[..32].copy_from_slice(&Sha256::digest(route_key.as_bytes()));
    } else {
        key[..route_key.len()].copy_from_slice(route_key.as_bytes());
    }
    let mut inner = Sha256::new();
    for byte in key {
        inner.update([byte ^ 0x36]);
    }
    inner.update(&message);
    let inner = inner.finalize();
    let mut outer = Sha256::new();
    for byte in key {
        outer.update([byte ^ 0x5c]);
    }
    outer.update(inner);
    outer
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn start_beacon(
    address: SocketAddr,
    state: Arc<State>,
    stop: Arc<AtomicBool>,
) -> Option<JoinHandle<()>> {
    if address.ip().is_loopback() {
        return None;
    }
    let host = if address.ip().is_unspecified() {
        local_ipv4()?.to_string()
    } else {
        address.ip().to_string()
    };
    let machine = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Eternal".to_owned());
    thread::Builder::new()
        .name("eternal-beacon".to_owned())
        .spawn(move || {
            let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else {
                return;
            };
            let _ = socket.set_broadcast(true);
            while !stop.load(Ordering::Acquire) {
                let identity = state.identity.read().unwrap().clone();
                let routes_sig =
                    route_signature(&identity.route_key, &identity.id, &identity.routes);
                let payload = serde_json::json!({
                    "service": SERVICE,
                    "protocol": PROTOCOL,
                    "name": format!("Eternal on {machine}"),
                    "host": host,
                    "port": address.port(),
                    "library": state.library.read().unwrap().catalog.library,
                    "pairing": "required",
                    "host_id": identity.id,
                    "routes": identity.routes,
                    "routes_sig": routes_sig,
                    "tls_fingerprint": tls_fingerprint(&state),
                })
                .to_string();
                let _ = socket.send_to(payload.as_bytes(), ("255.255.255.255", DISCOVERY_PORT));
                thread::sleep(Duration::from_secs(2));
            }
        })
        .ok()
}

/// The IPv4 address a phone on the same LAN should use, without sending
/// packets. `None` when the host has no default route.
pub fn local_ipv4() -> Option<std::net::Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(address) => Some(address),
        std::net::IpAddr::V6(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn library() -> SyncLibrary {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "eternal-sync-test-{}-{}.flac",
            std::process::id(),
            random_token().unwrap()
        ));
        std::fs::write(&path, b"abcdefgh").unwrap();
        let cover = path.with_extension("cover.jpg");
        std::fs::write(&cover, b"fake jpeg").unwrap();
        let id = "track-1".to_owned();
        let catalog = Catalog {
            service: SERVICE.to_owned(),
            protocol: PROTOCOL,
            version: VERSION.to_owned(),
            revision: 1,
            library: "Test".to_owned(),
            computer: "Test desktop".to_owned(),
            playlists: Vec::new(),
            artwork_revision: 0,
            tracks: vec![CatalogTrack {
                id: id.clone(),
                title: "Whiplash".to_owned(),
                artist: "aespa".to_owned(),
                display_artist: "aespa".to_owned(),
                artist_credits: eternal_core::artist_credits::ArtistCredits::from_local("aespa"),
                album: "Whiplash".to_owned(),
                album_artist: String::new(),
                genre: None,
                year: None,
                release_date: None,
                date_added: None,
                explicit: None,
                display_album_artist: String::new(),
                album_artist_credits: eternal_core::artist_credits::ArtistCredits::default(),
                track_number: Some(1),
                disc_number: Some(1),
                duration_ms: Some(1000),
                size_bytes: 8,
                format: "FLAC".to_owned(),
                bit_depth: Some(16),
                sample_rate_hz: Some(44_100),
                bit_rate_kbps: Some(1_411),
                channels: Some(2),
                play_count: None,
                rating: None,
                album_rating: None,
                rating_updated_at: None,
                composer: None,
                alternate_titles: Vec::new(),
            }],
        };
        SyncLibrary {
            catalog,
            sources: HashMap::from([(
                id,
                Source {
                    path,
                    size: 8,
                    mime: "audio/flac".to_owned(),
                    artwork: Some(cover),
                    album_artwork: None,
                    track_id: Some(eternal_core::TrackId(7)),
                },
            )]),
            playlist_sources: HashMap::new(),
        }
    }

    #[test]
    fn structured_credits_preserve_raw_values_and_serialize_overrides() {
        use eternal_core::artist_credits::{ArtistCredit, ArtistCredits};

        let mut library = library();
        let track = &mut library.catalog.tracks[0];
        track.title = "Raiva".to_owned();
        track.artist = "Trikk;MEUTE".to_owned();
        track.album = "Harmonia".to_owned();
        track.album_artist = "Trikk".to_owned();
        track.display_album_artist = "Trikk".to_owned();
        track.artist_credits = ArtistCredits::from_local("Trikk;MEUTE");
        track.display_artist = track.artist_credits.display_credit.clone();
        assert_eq!(track.display_artist, "Trikk \u{00b7} MEUTE");

        let resolved = ArtistCredits::from_resolved(
            "Trikk;MEUTE",
            vec![
                ArtistCredit {
                    name: "Trikk".to_owned(),
                    credited_name: "Trikk".to_owned(),
                    artist_mbid: Some("e54ff6a7-88f3-41c7-b2d3-0247ddf4a283".to_owned()),
                    join_phrase: " & ".to_owned(),
                    role: eternal_core::artist_credits::CreditRole::Unspecified,
                    source: eternal_core::artist_credits::CreditSource::MusicBrainz,
                },
                ArtistCredit {
                    name: "MEUTE".to_owned(),
                    credited_name: "MEUTE".to_owned(),
                    artist_mbid: Some("51692530-fb26-4626-9ca1-703aac6f2bc4".to_owned()),
                    join_phrase: String::new(),
                    role: eternal_core::artist_credits::CreditRole::Unspecified,
                    source: eternal_core::artist_credits::CreditSource::MusicBrainz,
                },
            ],
        );
        let key = artist_credit_key(" Trikk;MEUTE ", " Raiva ", " Harmonia ");
        library.apply_artist_credit_overrides(&HashMap::from([(key, resolved)]));

        assert!(library.catalog.revision > 1);
        assert!(library.catalog.revision <= i64::MAX as u64);
        let track = &library.catalog.tracks[0];
        assert_eq!(track.artist, "Trikk;MEUTE");
        assert_eq!(track.artist_credits.raw_artist, "Trikk;MEUTE");
        assert_eq!(track.display_artist, "Trikk & MEUTE");
        assert_eq!(track.artist_credits.credits.len(), 2);
        assert_eq!(
            track.artist_credits.credits[1].artist_mbid.as_deref(),
            Some("51692530-fb26-4626-9ca1-703aac6f2bc4")
        );

        let json = serde_json::to_value(track).unwrap();
        assert_eq!(json["display_artist"], "Trikk & MEUTE");
        assert_eq!(json["artist_credits"]["raw_artist"], "Trikk;MEUTE");
        assert_eq!(json["artist_credits"]["credits"][0]["join_phrase"], " & ");
        let round_trip: CatalogTrack = serde_json::from_value(json).unwrap();
        assert_eq!(round_trip, *track);
    }

    #[test]
    fn musicbrainz_album_credit_roles_preserve_featured_join_phrases() {
        let artist_credit = serde_json::json!([
            {"name": "LISA", "joinphrase": " feat. ", "artist": {"id": "30aeb57f-bb16-47fa-86ca-79fc57b4d12c", "name": "LISA"}},
            {"name": "Doja Cat", "joinphrase": " & ", "artist": {"id": "5df62a88-cac9-490a-b62c-c7c88f4020f4", "name": "Doja Cat"}},
            {"name": "RAYE", "joinphrase": "", "artist": {"id": "8be564c3-dfba-440b-af8c-4ffbceeef45e", "name": "RAYE"}}
        ]);
        let resolved = resolved_musicbrainz_credits("Lisa", &artist_credit).expect("credits");
        assert_eq!(resolved.raw_artist, "Lisa");
        assert_eq!(resolved.display_credit, "LISA feat. Doja Cat & RAYE");
        assert_eq!(
            resolved.scrobble_artist.as_deref(),
            Some("LISA feat. Doja Cat & RAYE")
        );
        assert_eq!(
            resolved
                .credits
                .iter()
                .map(|credit| credit.role)
                .collect::<Vec<_>>(),
            vec![
                eternal_core::artist_credits::CreditRole::Main,
                eternal_core::artist_credits::CreditRole::Featured,
                eternal_core::artist_credits::CreditRole::Featured,
            ]
        );
        assert_eq!(resolved.credits[0].join_phrase, " feat. ");
        assert_eq!(resolved.credits[1].join_phrase, " & ");

        let solo = serde_json::json!([
            {"name": "LISA", "joinphrase": "", "artist": {"id": "30aeb57f-bb16-47fa-86ca-79fc57b4d12c", "name": "LISA"}}
        ]);
        let solo = resolved_musicbrainz_credits("Lisa", &solo).expect("solo credits");
        assert_eq!(solo.display_credit, "LISA");
        assert_eq!(
            solo.credits[0].role,
            eternal_core::artist_credits::CreditRole::Main
        );
    }

    #[test]
    fn album_credit_matching_tolerates_case_and_typographic_apostrophes() {
        let local = vec![
            AlbumCreditTrack {
                raw_artist: "Lisa".into(),
                title: "When I'm With You".into(),
                track_number: Some(9),
                duration_ms: Some(200_000),
            },
            AlbumCreditTrack {
                raw_artist: "Lisa".into(),
                title: "Badgrrrl".into(),
                track_number: Some(10),
                duration_ms: Some(180_000),
            },
            AlbumCreditTrack {
                raw_artist: "Lisa".into(),
                title: "FXCK UP THE WORLD (Vixi Solo Version)".into(),
                track_number: Some(14),
                duration_ms: Some(190_000),
            },
        ];
        let remote = vec![
            RemoteCreditTrack {
                title: "When I\u{2019}m With You".into(),
                track_number: Some(1),
                duration_ms: Some(201_000),
                artist_credit: None,
            },
            RemoteCreditTrack {
                title: "BADGRRRL".into(),
                track_number: Some(10),
                duration_ms: Some(180_500),
                artist_credit: None,
            },
            RemoteCreditTrack {
                title: "FXCK UP THE WORLD (Vixi solo version)".into(),
                track_number: Some(14),
                duration_ms: Some(189_000),
                artist_credit: None,
            },
        ];
        let mapping = match_release_credit_tracks(&local, &remote).expect("all titles match");
        assert_eq!(mapping, vec![0, 1, 2]);
        assert_eq!(
            credit_release_score(
                &serde_json::json!({"track-count": 15, "score": 100, "status": "Official"}),
                15
            ),
            75
        );
        assert!(
            credit_release_score(
                &serde_json::json!({"track-count": 12, "score": 100, "status": "Official"}),
                15
            ) < 75
        );
        assert_eq!(
            credit_title_key("Alter Ego (Deluxe Edition)"),
            "alter ego deluxe edition"
        );
    }

    #[test]
    fn accented_featured_credit_key_uses_the_same_lowercase_form_as_the_sidecar() {
        assert_eq!(
            artist_credit_key(
                "LISA;feat. ROSALÍA",
                "New Woman",
                "Alter Ego (Deluxe Edition)",
            ),
            "lisa;feat. rosal\u{00ed}a\u{001f}new woman\u{001f}alter ego (deluxe edition)",
        );
        let credits = eternal_core::artist_credits::ArtistCredits::from_local("LISA;feat. ROSALÍA");
        assert_eq!(credits.display_credit, "LISA feat. ROSALÍA");
        assert_eq!(credits.credits.len(), 2);
        assert_eq!(credits.credits[1].name, "ROSALÍA");
        assert_eq!(
            credits.credits[1].role,
            eternal_core::artist_credits::CreditRole::Featured,
        );
    }

    #[test]
    fn catalog_carries_album_artist_credits_and_joint_comma_ownership() {
        let path = std::env::temp_dir().join(format!(
            "eternal-sync-joint-{}-{}.flac",
            std::process::id(),
            random_token().unwrap()
        ));
        std::fs::write(&path, b"abcdefgh").unwrap();
        let mut core = eternal_core::Library::new();
        core.add_track(eternal_core::Track {
            track_id: eternal_core::TrackId(1),
            path: Some(path.to_string_lossy().into_owned()),
            name: Some("ICONIC BY MISTAKE".into()),
            artist: Some("LE SSERAFIM;ILLit;KATSEYE".into()),
            album: Some("ICONIC BY MISTAKE".into()),
            album_artist: Some("LE SSERAFIM, ILLit, KATSEYE".into()),
            duration_ms: Some(177_983),
            ..Default::default()
        });
        let catalog = SyncLibrary::from_library(&core, "Test");
        let track = &catalog.catalog.tracks[0];
        assert_eq!(
            track.display_artist,
            "LE SSERAFIM \u{00b7} ILLit \u{00b7} KATSEYE"
        );
        assert_eq!(
            track.display_album_artist,
            "LE SSERAFIM \u{00b7} ILLit \u{00b7} KATSEYE"
        );
        assert_eq!(
            track
                .artist_credits
                .credits
                .iter()
                .map(|credit| credit.role)
                .collect::<Vec<_>>(),
            vec![
                eternal_core::artist_credits::CreditRole::Collaborator,
                eternal_core::artist_credits::CreditRole::Collaborator,
                eternal_core::artist_credits::CreditRole::Collaborator,
            ]
        );
        assert_eq!(
            track
                .album_artist_credits
                .credits
                .iter()
                .map(|credit| credit.name.as_str())
                .collect::<Vec<_>>(),
            vec!["LE SSERAFIM", "ILLit", "KATSEYE"]
        );
        let json = serde_json::to_value(track).unwrap();
        assert!(json.get("album_artist_credits").is_some());
        let mut legacy = json;
        legacy
            .as_object_mut()
            .unwrap()
            .remove("album_artist_credits");
        let round_trip: CatalogTrack = serde_json::from_value(legacy).unwrap();
        assert!(round_trip.album_artist_credits.credits.is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn explicit_classification_serializes_and_defaults_to_unknown() {
        let mut library = library();
        library.catalog.tracks[0].explicit = Some(true);
        let json = serde_json::to_value(&library.catalog.tracks[0]).unwrap();
        assert_eq!(json["explicit"], true);

        let mut legacy = json.clone();
        legacy.as_object_mut().unwrap().remove("explicit");
        let round_trip: CatalogTrack = serde_json::from_value(legacy).unwrap();
        assert_eq!(round_trip.explicit, None);
    }

    #[test]
    fn commas_are_not_split_without_an_authoritative_override() {
        let credits = eternal_core::artist_credits::ArtistCredits::from_local("INJI, Eddie Zuko");
        assert_eq!(credits.credits.len(), 1);
        assert_eq!(credits.display_credit, "INJI, Eddie Zuko");
    }

    #[test]
    fn rename_keeps_pairings_and_changes_advertised_catalog() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert("fixture".into(), "Phone".into());
        let before = server.catalog();
        let denied = request(server.address(), "GET", "/api/v1/status", &[], b"");
        assert_eq!(denied.status, 401);
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert(token_hash("status-fixture"), "Probe".into());
        let status = request(
            server.address(),
            "GET",
            "/api/v1/status",
            &[("Authorization", "Bearer status-fixture")],
            b"",
        );
        assert_eq!(status.status, 200);
        let status: serde_json::Value = serde_json::from_slice(&status.body).unwrap();
        assert_eq!(status["library"], before.library);
        server.revoke_device(&token_hash("status-fixture")).unwrap();
        server.rename_library("Eternal Library");
        assert_eq!(server.catalog().library, "Eternal Library");
        assert_eq!(server.catalog().tracks.len(), before.tracks.len());
        assert_eq!(server.devices().len(), 1);
        server.replace_library(library());
        assert_eq!(server.devices().len(), 1);
        assert_eq!(server.pairing_code(), "123456");
    }

    #[test]
    fn revocation_only_removes_the_requested_pairing() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert("fixture".into(), "Phone".into());
        assert!(!server.revoke_device("missing").unwrap());
        assert!(server.revoke_device("fixture").unwrap());
        assert!(server.devices().is_empty());
    }

    #[test]
    fn persistence_failure_does_not_revoke_live_access() {
        let fixture = library();
        let invalid_path = fixture
            .sources
            .values()
            .next()
            .unwrap()
            .path
            .join("devices.json");
        let server = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            fixture,
            Some("123456".into()),
            Some(invalid_path),
        )
        .unwrap();
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert("fixture".into(), "Phone".into());
        assert!(server.revoke_device("fixture").is_err());
        assert_eq!(server.devices().len(), 1);
    }

    #[test]
    fn status_remains_responsive_with_all_media_workers_streaming() {
        let mut fixture = library();
        let source = fixture.sources.values_mut().next().unwrap();
        let path = source.path.clone();
        let size = 64 * 1024 * 1024;
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(size)
            .unwrap();
        source.size = size;
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, fixture, Some("123456".into()), None)
                .unwrap();
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert(token_hash("parallel"), "Fixture".into());
        let mut stalled = Vec::new();
        for _ in 0..4 {
            let mut stream = TcpStream::connect(server.address()).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            stream.write_all(b"GET /api/v1/stream/track-1 HTTP/1.1\r\nHost: fixture\r\nAuthorization: Bearer parallel\r\nConnection: close\r\n\r\n").unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                head.push(byte[0]);
                assert!(head.len() < 8192);
            }
            assert!(String::from_utf8_lossy(&head).starts_with("HTTP/1.1 200"));
            stalled.push(stream);
        }
        let started = std::time::Instant::now();
        let status = request(
            server.address(),
            "GET",
            "/api/v1/status",
            &[("Authorization", "Bearer parallel")],
            b"",
        );
        assert_eq!(status.status, 200);
        assert!(started.elapsed() < Duration::from_secs(2));
        let started = std::time::Instant::now();
        let address = server.address();
        drop(server);
        assert!(started.elapsed() < Duration::from_secs(2));
        drop(
            TcpListener::bind(address)
                .expect("Stop releases the port before stalled peers disconnect"),
        );
        for stream in stalled {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        for _ in 0..50 {
            if std::fs::remove_file(&path).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("generated stream fixture remained open after shutdown");
    }

    #[test]
    fn stream_cache_names_distinguish_same_filename_size_and_source_updates() {
        let a = Path::new("library-a/song.flac");
        let b = Path::new("library-b/song.flac");
        assert_ne!(mobile_cache_key(a, 42, 1), mobile_cache_key(b, 42, 1));
        assert_ne!(mobile_cache_key(a, 42, 1), mobile_cache_key(a, 42, 2));
        assert_eq!(mobile_cache_key(a, 42, 1), mobile_cache_key(a, 42, 1));
    }

    #[derive(Deserialize)]
    struct PairReply {
        token: String,
        host_version: String,
        protocol: u32,
        capabilities: Vec<String>,
        tls_fingerprint: String,
    }
    struct Reply {
        status: u16,
        headers: HashMap<String, String>,
        body: Vec<u8>,
    }

    fn request(
        address: SocketAddr,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Reply {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut text = format!(
            "{method} {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (name, value) in headers {
            text.push_str(&format!("{name}: {value}\r\n"));
        }
        text.push_str("\r\n");
        stream.write_all(text.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        let split = bytes
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .unwrap();
        let head = String::from_utf8_lossy(&bytes[..split]).into_owned();
        let body_start = split + 4;
        let mut lines = head.lines();
        let status = lines
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let mut headers = HashMap::new();
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
            }
        }
        Reply {
            status,
            headers,
            body: bytes[body_start..].to_vec(),
        }
    }

    struct FixtureProfiles;

    impl ArtistProfileSource for FixtureProfiles {
        fn lookup(&self, artist: &str) -> ArtistProfileReply {
            ArtistProfileReply {
                status: "found".to_owned(),
                profile: Some(ArtistProfile {
                    provider: "External artist provider".to_owned(),
                    name: artist.to_owned(),
                    url: "https://example.invalid/artist/Latyrx".to_owned(),
                    bio: "Profile fixture".to_owned(),
                    tags: vec!["hip-hop".to_owned()],
                    similar: vec!["Blackalicious".to_owned()],
                    events: Vec::new(),
                    image_url: None,
                    fetched_at_epoch_seconds: 1,
                }),
                message: String::new(),
                attribution: "Artist information from an external provider".to_owned(),
                stale: false,
            }
        }
    }

    struct FixtureRecorder(Arc<Mutex<Vec<PlayEvent>>>);

    impl PlayRecorder for FixtureRecorder {
        fn record(&self, event: PlayEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    struct FixtureSessionRecorder(Arc<Mutex<Vec<PlaybackSessionEvent>>>);

    impl PlaybackSessionRecorder for FixtureSessionRecorder {
        fn record(&self, event: PlaybackSessionEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    struct FixtureRatingWriter(Arc<Mutex<Vec<RatingEvent>>>);

    impl RatingWriter for FixtureRatingWriter {
        fn set_rating(&self, event: RatingEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    fn authorize(server: &SyncServer, token: &str) {
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert(token_hash(token), "Probe".into());
    }

    struct FixtureBackdrops;

    impl ArtistBackdropSource for FixtureBackdrops {
        fn lookup(&self, artist: &str, allow_fetch: bool) -> Option<ArtistBackdrop> {
            (allow_fetch && artist.eq_ignore_ascii_case("Latyrx")).then(|| ArtistBackdrop {
                bytes: Arc::new(vec![0xFF, 0xD8, 0xFF, 0x02]),
                mime: "image/jpeg",
                source: "TheAudioDB".to_owned(),
            })
        }
    }

    struct FixturePortraits;

    impl ArtistPortraitSource for FixturePortraits {
        fn lookup(&self, artist: &str, allow_fetch: bool) -> Option<ArtistPortrait> {
            (allow_fetch && artist.eq_ignore_ascii_case("Latyrx")).then(|| ArtistPortrait {
                bytes: Arc::new(vec![0xFF, 0xD8, 0xFF, 0x01]),
                mime: "image/jpeg",
                source: "fixture".to_owned(),
            })
        }
    }

    struct FixturePortraitWriter(Arc<Mutex<Vec<(String, Vec<u8>)>>>);

    impl ArtistPortraitWriter for FixturePortraitWriter {
        fn store(&self, artist: &str, bytes: &[u8]) -> Result<(), String> {
            self.0
                .lock()
                .unwrap()
                .push((artist.to_owned(), bytes.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn an_authenticated_client_can_store_an_artist_portrait() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        let token = "artist-portrait-upload-token";
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert(token_hash(token), "Probe".into());
        let stored = Arc::new(Mutex::new(Vec::new()));
        server.set_artist_portrait_writer(Arc::new(FixturePortraitWriter(stored.clone())));
        let address = server.address();
        let denied = request(
            address,
            "POST",
            "/api/v1/artist/portrait?name=Latyrx",
            &[("Content-Type", "image/jpeg")],
            &[0xFF, 0xD8, 0xFF, 0x01],
        );
        assert_eq!(denied.status, 401);

        let accepted = request(
            address,
            "POST",
            "/api/v1/artist/portrait?name=Latyrx",
            &[
                ("Authorization", "Bearer artist-portrait-upload-token"),
                ("Content-Type", "image/jpeg"),
            ],
            &[0xFF, 0xD8, 0xFF, 0x01],
        );
        assert_eq!(accepted.status, 200);
        assert_eq!(
            stored.lock().unwrap().as_slice(),
            &[("Latyrx".to_owned(), vec![0xFF, 0xD8, 0xFF, 0x01])]
        );

        let missing_name = request(
            address,
            "POST",
            "/api/v1/artist/portrait",
            &[("Authorization", "Bearer artist-portrait-upload-token")],
            &[0xFF, 0xD8, 0xFF, 0x01],
        );
        assert_eq!(missing_name.status, 400);
    }

    #[test]
    fn artist_profile_is_authenticated_and_preserves_the_query() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        let token = "artist-profile-token";
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert(token_hash(token), "Probe".into());
        let address = server.address();
        let denied = request(address, "GET", "/api/v1/artist?name=Latyrx", &[], b"");
        assert_eq!(denied.status, 401);

        let disabled = request(
            address,
            "GET",
            "/api/v1/artist?name=Latyrx",
            &[("Authorization", "Bearer artist-profile-token")],
            b"",
        );
        assert_eq!(disabled.status, 200);
        let disabled: ArtistProfileReply = serde_json::from_slice(&disabled.body).unwrap();
        assert_eq!(disabled.status, "disabled");

        server.set_artist_profiles(Arc::new(FixtureProfiles));
        let reply = request(
            address,
            "GET",
            "/api/v1/artist?name=Lady%20Don%27t%20Tek%20No",
            &[("Authorization", "Bearer artist-profile-token")],
            b"",
        );
        assert_eq!(reply.status, 200);
        let reply: ArtistProfileReply = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(reply.status, "found");
        assert_eq!(reply.profile.unwrap().name, "Lady Don't Tek No");
        assert_eq!(
            reply.attribution,
            "Artist information from an external provider"
        );
    }

    #[test]
    fn artist_portrait_is_authenticated_and_served_as_image_bytes() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        let token = "artist-portrait-token";
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert(token_hash(token), "Probe".into());
        let address = server.address();
        let denied = request(
            address,
            "GET",
            "/api/v1/artist/portrait?name=Latyrx",
            &[],
            b"",
        );
        assert_eq!(denied.status, 401);

        server.set_artist_portraits(Arc::new(FixturePortraits));
        let portrait = request(
            address,
            "GET",
            "/api/v1/artist/portrait?name=Latyrx",
            &[("Authorization", "Bearer artist-portrait-token")],
            b"",
        );
        assert_eq!(portrait.status, 200);
        assert_eq!(
            portrait.headers.get("content-type").map(String::as_str),
            Some("image/jpeg")
        );
        assert_eq!(portrait.body, vec![0xFF, 0xD8, 0xFF, 0x01]);

        let cached_only = request(
            address,
            "GET",
            "/api/v1/artist/portrait?name=Latyrx&cached=1",
            &[("Authorization", "Bearer artist-portrait-token")],
            b"",
        );
        assert_eq!(cached_only.status, 404);

        let missing = request(
            address,
            "GET",
            "/api/v1/artist/portrait?name=Nobody",
            &[("Authorization", "Bearer artist-portrait-token")],
            b"",
        );
        assert_eq!(missing.status, 404);
    }

    #[test]
    fn artist_backdrop_is_authenticated_and_source_tagged() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        let token = "artist-backdrop-token";
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert(token_hash(token), "Probe".into());
        let address = server.address();
        let denied = request(
            address,
            "GET",
            "/api/v1/artist/backdrop?name=Latyrx",
            &[],
            b"",
        );
        assert_eq!(denied.status, 401);

        server.set_artist_backdrops(Arc::new(FixtureBackdrops));
        let backdrop = request(
            address,
            "GET",
            "/api/v1/artist/backdrop?name=Latyrx",
            &[("Authorization", "Bearer artist-backdrop-token")],
            b"",
        );
        assert_eq!(backdrop.status, 200);
        assert_eq!(
            backdrop
                .headers
                .get("x-eternal-artwork-source")
                .map(String::as_str),
            Some("TheAudioDB")
        );
        assert_eq!(backdrop.body, vec![0xFF, 0xD8, 0xFF, 0x02]);
    }

    #[test]
    fn a_client_play_is_authenticated_and_forwarded_to_the_desktop_recorder() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        let token = "play-token";
        server
            .state
            .tokens
            .lock()
            .unwrap()
            .insert(token_hash(token), "Probe".into());
        let events = Arc::new(Mutex::new(Vec::new()));
        server.set_play_recorder(Arc::new(FixtureRecorder(events.clone())));
        let address = server.address();
        let denied = request(
            address,
            "POST",
            "/api/v1/play",
            &[],
            br#"{"track_id":"track-1"}"#,
        );
        assert_eq!(denied.status, 401);
        let accepted = request(
            address,
            "POST",
            "/api/v1/play",
            &[("Authorization", "Bearer play-token")],
            br#"{"track_id":"track-1"}"#,
        );
        assert_eq!(accepted.status, 202);
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].catalog_id, "track-1");
        assert_eq!(events[0].track_id, Some(eternal_core::TrackId(7)));
        assert_eq!(events[0].event_id, None);
        assert_eq!(events[0].played_at, None);
        assert_eq!(events[0].device_id, None);
        assert_eq!(events[0].library_id, "Test");
    }

    #[test]
    fn paired_live_session_lifecycle_is_authenticated_scoped_and_expires_without_a_listen() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        authorize(&server, "presence-token");
        authorize(&server, "other-token");
        let sessions = Arc::new(Mutex::new(Vec::new()));
        server.set_playback_session_recorder(Arc::new(FixtureSessionRecorder(sessions.clone())));
        let plays = Arc::new(Mutex::new(Vec::new()));
        server.set_play_recorder(Arc::new(FixtureRecorder(plays.clone())));
        let address = server.address();
        let auth = [("Authorization", "Bearer presence-token")];
        let start_body = br#"{"session_id":"session-1","track_id":"track-1","played_at":1700000000000,"device_id":"phone-a","library_id":"Test","platform":"mobile","local_offset_minutes":-300,"duration_ms":180000,"source_detail":"downloaded","app_version":"0.1.300"}"#;
        let denied = request(address, "POST", "/api/v1/playback/start", &[], start_body);
        assert_eq!(denied.status, 401);
        let started = request(address, "POST", "/api/v1/playback/start", &auth, start_body);
        assert_eq!(started.status, 202);
        let retried = request(address, "POST", "/api/v1/playback/start", &auth, start_body);
        assert_eq!(retried.status, 202);
        let now_playing = request(address, "GET", "/api/v1/now-playing", &auth, b"");
        assert_eq!(now_playing.status, 200);
        let now_playing: serde_json::Value = serde_json::from_slice(&now_playing.body).unwrap();
        let active = now_playing["sessions"].as_array().unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0]["session_id"], "session-1");
        assert_eq!(active[0]["device_name"], "Probe");
        assert_eq!(active[0]["platform"], "mobile");
        assert_eq!(active[0]["state"], "playing");

        let wrong_device = request(
            address,
            "POST",
            "/api/v1/playback/heartbeat",
            &[("Authorization", "Bearer other-token")],
            br#"{"session_id":"session-1","state":"paused"}"#,
        );
        assert_eq!(wrong_device.status, 404);
        let heartbeat = request(
            address,
            "POST",
            "/api/v1/playback/heartbeat",
            &auth,
            br#"{"session_id":"session-1","state":"paused","position_ms":12345,"audible_ms":10000}"#,
        );
        assert_eq!(heartbeat.status, 202);
        let now_playing = request(address, "GET", "/api/v1/now-playing", &auth, b"");
        let now_playing: serde_json::Value = serde_json::from_slice(&now_playing.body).unwrap();
        assert_eq!(now_playing["sessions"][0]["state"], "paused");
        assert_eq!(now_playing["sessions"][0]["position_ms"], 12_345);
        assert_eq!(now_playing["sessions"][0]["audible_ms"], 10_000);

        let completed = request(
            address,
            "POST",
            "/api/v1/play",
            &auth,
            br#"{"track_id":"track-1","event_id":"event-live","playback_session_id":"session-1","played_at":1700000150000,"device_id":"phone-a","library_id":"Test","platform":"mobile","local_offset_minutes":-300,"audible_ms":145000,"duration_ms":180000,"source_detail":"downloaded","app_version":"0.1.300"}"#,
        );
        assert_eq!(completed.status, 202);
        {
            let plays = plays.lock().unwrap();
            assert_eq!(plays.len(), 1);
            assert_eq!(plays[0].event_id.as_deref(), Some("event-live"));
            assert_eq!(plays[0].playback_session_id.as_deref(), Some("session-1"));
            assert_eq!(plays[0].device_id.as_deref(), Some("phone-a"));
            assert_eq!(plays[0].played_at, Some(1_700_000_150_000));
            assert_eq!(plays[0].platform.as_deref(), Some("mobile"));
            assert_eq!(plays[0].local_offset_minutes, Some(-300));
            assert_eq!(plays[0].audible_ms, Some(145_000));
            assert_eq!(plays[0].duration_ms, Some(180_000));
            assert_eq!(plays[0].source_detail.as_deref(), Some("downloaded"));
            assert_eq!(plays[0].app_version.as_deref(), Some("0.1.300"));
        }
        let ended = request(
            address,
            "POST",
            "/api/v1/playback/end",
            &auth,
            br#"{"session_id":"session-1","ended_at":1700000150000,"position_ms":150000,"audible_ms":145000,"end_reason":"completed"}"#,
        );
        assert_eq!(ended.status, 202);
        let missing = request(
            address,
            "POST",
            "/api/v1/playback/end",
            &auth,
            br#"{"session_id":"session-1","end_reason":"completed"}"#,
        );
        assert_eq!(missing.status, 404);
        let now_playing = request(address, "GET", "/api/v1/now-playing", &auth, b"");
        let now_playing: serde_json::Value = serde_json::from_slice(&now_playing.body).unwrap();
        assert!(now_playing["sessions"].as_array().unwrap().is_empty());
        {
            let sessions = sessions.lock().unwrap();
            assert_eq!(
                sessions
                    .iter()
                    .filter(|event| matches!(event, PlaybackSessionEvent::Started(_)))
                    .count(),
                1
            );
            let end = sessions
                .iter()
                .find(|event| matches!(event, PlaybackSessionEvent::Ended(_)))
                .expect("the end event is forwarded");
            match end {
                PlaybackSessionEvent::Ended(end) => {
                    assert_eq!(end.session_id, "session-1");
                    assert_eq!(end.track_id, Some(eternal_core::TrackId(7)));
                    assert_eq!(end.end_reason, "completed");
                    assert_eq!(end.audible_ms, Some(145_000));
                }
                _ => unreachable!(),
            }
        }

        let invalid = request(
            address,
            "POST",
            "/api/v1/playback/start",
            &auth,
            br#"{"session_id":"session-2","track_id":"track-1","platform":"watch"}"#,
        );
        assert_eq!(invalid.status, 400);
        let wrong_library = request(
            address,
            "POST",
            "/api/v1/playback/start",
            &auth,
            br#"{"session_id":"session-2","track_id":"track-1","library_id":"Other"}"#,
        );
        assert_eq!(wrong_library.status, 409);
        let oversized = vec![b' '; MAX_CONTROL_BODY + 1];
        let too_large = request(address, "POST", "/api/v1/playback/start", &auth, &oversized);
        assert_eq!(too_large.status, 413);

        let restarted = request(address, "POST", "/api/v1/playback/start", &auth, start_body);
        assert_eq!(restarted.status, 202);
        {
            let mut live = server.state.live_playback.lock().unwrap();
            let entry = live.values_mut().next().expect("one active session");
            entry.last_seen = Instant::now() - LIVE_PLAYBACK_TTL - Duration::from_secs(1);
            entry.last_seen_ms = diagnostic_now_ms().saturating_sub(60_000);
        }
        let expired = request(address, "GET", "/api/v1/now-playing", &auth, b"");
        assert_eq!(expired.status, 200);
        let expired: serde_json::Value = serde_json::from_slice(&expired.body).unwrap();
        assert!(expired["sessions"].as_array().unwrap().is_empty());
        assert_eq!(plays.lock().unwrap().len(), 1);
        {
            let sessions = sessions.lock().unwrap();
            assert!(sessions.iter().any(|event| matches!(
                event,
                PlaybackSessionEvent::Ended(end)
                    if end.session_id == "session-1" && end.end_reason == "interrupted"
            )));
        }
    }

    #[test]
    fn mix_next_is_authenticated_uses_local_metadata_and_filters_exclusions() {
        let mut mixed = library();
        let template = mixed.catalog.tracks[0].clone();
        for (index, (id, artist, album, genre)) in [
            ("track-2", "aespa", "Whiplash", Some("Pop")),
            ("track-3", "Other Artist", "Elsewhere", Some("Rock")),
            ("track-4", "Guest; aespa", "Collaboration", Some("Pop")),
        ]
        .into_iter()
        .enumerate()
        {
            let mut path = std::env::temp_dir();
            path.push(format!(
                "eternal-sync-mix-{}-{}-{}.flac",
                std::process::id(),
                index,
                random_token().unwrap()
            ));
            std::fs::write(&path, b"abcdefgh").unwrap();
            let numeric_id = 8 + index as u64;
            let mut track = template.clone();
            track.id = id.to_owned();
            track.title = format!("Track {}", index + 2);
            track.artist = artist.to_owned();
            track.display_artist = artist.to_owned();
            track.album = album.to_owned();
            track.genre = genre.map(str::to_owned);
            mixed.catalog.tracks.push(track);
            mixed.sources.insert(
                id.to_owned(),
                Source {
                    path,
                    size: 8,
                    mime: "audio/flac".to_owned(),
                    artwork: None,
                    album_artwork: None,
                    track_id: Some(eternal_core::TrackId(numeric_id)),
                },
            );
        }
        // Keep one explicit candidate to prove the policy filter is applied.
        mixed.catalog.tracks[1].explicit = Some(true);
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, mixed, Some("123456".into()), None)
                .unwrap();
        authorize(&server, "mix-token");
        let address = server.address();
        let auth = [("Authorization", "Bearer mix-token")];
        let denied = request(
            address,
            "POST",
            "/api/v1/mix/next",
            &[],
            br#"{"seed_track_ids":["track-1"],"count":2,"seed":42}"#,
        );
        assert_eq!(denied.status, 401);
        let accepted = request(
            address,
            "POST",
            "/api/v1/mix/next",
            &auth,
            br#"{"seed_track_ids":["track-1"],"count":2,"seed":42}"#,
        );
        assert_eq!(accepted.status, 200);
        let reply: serde_json::Value = serde_json::from_slice(&accepted.body).unwrap();
        let ids = reply["track_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 2);
        assert!(!ids.contains(&"track-1".to_owned()));
        assert!(ids
            .iter()
            .all(|id| ["track-2", "track-3", "track-4"].contains(&id.as_str())));

        let filtered = request(
            address,
            "POST",
            "/api/v1/mix/next",
            &auth,
            br#"{"seed_track_ids":["track-1"],"exclude_track_ids":["track-4"],"count":5,"exclude_explicit":true,"seed":42}"#,
        );
        assert_eq!(filtered.status, 200);
        let filtered: serde_json::Value = serde_json::from_slice(&filtered.body).unwrap();
        let ids = filtered["track_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(ids, vec!["track-3"]);
        let invalid = request(
            address,
            "POST",
            "/api/v1/mix/next",
            &auth,
            br#"{"seed_track_ids":["track-1"],"count":101}"#,
        );
        assert_eq!(invalid.status, 400);
        let invalid_json = request(address, "POST", "/api/v1/mix/next", &auth, b"{");
        assert_eq!(invalid_json.status, 400);
    }

    #[test]
    fn three_devices_playing_the_same_song_are_three_listens_and_retries_are_ignored() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        authorize(&server, "play-token");
        let events = Arc::new(Mutex::new(Vec::new()));
        server.set_play_recorder(Arc::new(FixtureRecorder(events.clone())));
        let address = server.address();
        let stamp = diagnostic_now_ms().saturating_sub(2_000);
        for (event_id, device_id) in [
            ("event-a", "phone-a"),
            ("event-b", "phone-b"),
            ("event-c", "tv-c"),
        ] {
            let body = format!(
                r#"{{"track_id":"track-1","event_id":"{event_id}","played_at":{stamp},"device_id":"{device_id}","library_id":"Test"}}"#
            );
            let reply = request(
                address,
                "POST",
                "/api/v1/play",
                &[("Authorization", "Bearer play-token")],
                body.as_bytes(),
            );
            assert_eq!(reply.status, 202);
        }
        {
            let events = events.lock().unwrap();
            assert_eq!(events.len(), 3);
            assert_eq!(
                events
                    .iter()
                    .map(|event| event.device_id.as_deref())
                    .collect::<Vec<_>>(),
                vec![Some("phone-a"), Some("phone-b"), Some("tv-c")]
            );
            assert!(events.iter().all(|event| event.played_at == Some(stamp)));
            assert!(events.iter().all(|event| event.library_id == "Test"));
        }
        let retry = br#"{"track_id":"track-1","event_id":"event-a","played_at":1,"device_id":"phone-a","library_id":"Test"}"#;
        for body in [
            retry.as_slice(),
            br#"{"track_id":"track-1","event_id":"event-b","device_id":"other-device","library_id":"Test"}"#,
        ] {
            let reply = request(
                address,
                "POST",
                "/api/v1/play",
                &[("Authorization", "Bearer play-token")],
                body,
            );
            assert_eq!(reply.status, 202);
        }
        assert_eq!(events.lock().unwrap().len(), 3);
        let wrong_library = request(
            address,
            "POST",
            "/api/v1/play",
            &[("Authorization", "Bearer play-token")],
            br#"{"track_id":"track-1","event_id":"event-d","library_id":"Other"}"#,
        );
        assert_eq!(wrong_library.status, 409);
        assert_eq!(events.lock().unwrap().len(), 3);
        let legacy = request(
            address,
            "POST",
            "/api/v1/play",
            &[("Authorization", "Bearer play-token")],
            br#"{"track_id":"track-1"}"#,
        );
        assert_eq!(legacy.status, 202);
        assert_eq!(events.lock().unwrap().len(), 4);
        assert_eq!(events.lock().unwrap()[3].event_id, None);
    }

    #[test]
    fn ratings_apply_only_newer_timestamps_and_stamp_legacy_payloads() {
        let server =
            SyncServer::start_with_devices("127.0.0.1", 0, library(), Some("123456".into()), None)
                .unwrap();
        authorize(&server, "rating-token");
        let events = Arc::new(Mutex::new(Vec::new()));
        server.set_rating_writer(Arc::new(FixtureRatingWriter(events.clone())));
        let address = server.address();
        let post = |body: &str| {
            request(
                address,
                "POST",
                "/api/v1/rating",
                &[("Authorization", "Bearer rating-token")],
                body.as_bytes(),
            )
        };
        assert_eq!(
            post(r#"{"track_id":"track-1","rating":80,"updated_at":1000,"device_id":"phone-a"}"#)
                .status,
            202
        );
        let revision = server.state.library.read().unwrap().catalog.revision;
        {
            let events = events.lock().unwrap();
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].rating, Some(80));
            assert_eq!(events[0].updated_at, 1000);
            assert_eq!(events[0].device_id.as_deref(), Some("phone-a"));
        }
        assert_eq!(
            post(r#"{"track_id":"track-1","rating":60,"updated_at":2000,"device_id":"phone-b"}"#)
                .status,
            202
        );
        let revision_after_newer = server.state.library.read().unwrap().catalog.revision;
        assert!(revision_after_newer > revision);
        // An older offline edit arriving late must not move the host back.
        assert_eq!(
            post(r#"{"track_id":"track-1","rating":20,"updated_at":1500,"device_id":"phone-a"}"#)
                .status,
            202
        );
        assert_eq!(events.lock().unwrap().len(), 2);
        {
            let library = server.state.library.read().unwrap();
            let track = &library.catalog.tracks[0];
            assert_eq!(track.rating, Some(60));
            assert_eq!(track.rating_updated_at, Some(2000));
            assert_eq!(library.catalog.revision, revision_after_newer);
        }
        // An old client without a timestamp is accepted and receives host-now.
        assert_eq!(post(r#"{"track_id":"track-1","rating":40}"#).status, 202);
        let logged = events.lock().unwrap();
        assert_eq!(logged.len(), 3);
        assert_eq!(logged[2].rating, Some(40));
        assert!(logged[2].updated_at > 2000);
        assert_eq!(logged[2].device_id, None);
        drop(logged);
        assert_eq!(
            post(r#"{"track_id":"track-1","rating":0,"updated_at":99999999999999999}"#).status,
            202
        );
        let logged = events.lock().unwrap();
        assert_eq!(logged.len(), 4);
        assert_eq!(logged[3].rating, None);
        let library = server.state.library.read().unwrap();
        assert_eq!(library.catalog.tracks[0].rating, None);
    }

    #[test]
    fn range_parsing_handles_the_forms_a_player_sends() {
        let size = 8;
        assert!(matches!(parse_range(None, size), RangeRequest::Full));
        assert!(matches!(
            parse_range(Some("bytes=1-2"), size),
            RangeRequest::Partial { start: 1, end: 2 }
        ));
        assert!(matches!(
            parse_range(Some("bytes=3-"), size),
            RangeRequest::Partial { start: 3, end: 7 }
        ));
        assert!(matches!(
            parse_range(Some("bytes=-2"), size),
            RangeRequest::Partial { start: 6, end: 7 }
        ));
        assert!(matches!(
            parse_range(Some("bytes=0-100"), size),
            RangeRequest::Partial { start: 0, end: 7 }
        ));
        assert!(matches!(
            parse_range(Some("bytes=8-"), size),
            RangeRequest::Invalid
        ));
        assert!(matches!(
            parse_range(Some("bytes=2-1"), size),
            RangeRequest::Invalid
        ));
        assert!(matches!(
            parse_range(Some("bytes=0-1,3-4"), size),
            RangeRequest::Invalid
        ));
    }

    #[test]
    fn host_restarts_after_serving_requests() {
        let mut port = 0;
        for _ in 0..3 {
            let server = SyncServer::start_with_devices(
                "127.0.0.1",
                port,
                library(),
                Some("123456".into()),
                None,
            )
            .unwrap();
            port = server.address().port();
            let address = SocketAddr::from(([127, 0, 0, 1], port));
            assert_eq!(
                request(address, "GET", "/api/v1/ping", &[], b"").status,
                200
            );
            drop(server);
            drop(
                TcpListener::bind(("127.0.0.1", port))
                    .expect("Stop releases the port after an HTTP session"),
            );
        }
    }

    #[test]
    fn another_listener_is_reported_without_replacing_it() {
        let owner = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let result = SyncServer::start_with_devices(
            "127.0.0.1",
            owner.local_addr().unwrap().port(),
            library(),
            Some("123456".into()),
            None,
        );
        let error = match result {
            Ok(_) => panic!("must not replace another listener"),
            Err(error) => error,
        };
        assert!(error.chain().any(|cause| cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|error| error.kind() == std::io::ErrorKind::AddrInUse)));
        assert!(TcpStream::connect(owner.local_addr().unwrap()).is_ok());
    }

    #[test]
    fn dropping_the_server_frees_its_port() {
        let server =
            SyncServer::start("127.0.0.1", 0, library(), Some("123456".to_owned())).unwrap();
        let address = server.address();
        drop(server);
        TcpListener::bind(address).expect("the listener is released");
    }

    #[test]
    fn pairing_then_catalog_and_range_streaming() {
        let devices = std::env::temp_dir().join(format!(
            "eternal-sync-devices-{}.json",
            random_token().unwrap()
        ));
        let server = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            library(),
            Some("123456".to_owned()),
            Some(devices.clone()),
        )
        .unwrap();
        let address = server.address();
        let ping = request(address, "GET", "/api/v1/ping", &[], b"");
        assert_eq!(ping.status, 200);
        assert!(String::from_utf8_lossy(&ping.body).contains(SERVICE));
        assert!(String::from_utf8_lossy(&ping.body).contains("capabilities"));

        let denied = request(address, "GET", "/api/v1/catalog", &[], b"");
        assert_eq!(denied.status, 401);

        let incompatible = request(
            address,
            "POST",
            "/api/v1/pair",
            &[("Content-Type", "application/json")],
            br#"{"code":"123456","device_name":"Old app","client_protocol":99}"#,
        );
        assert_eq!(incompatible.status, 409);

        let wrong = request(
            address,
            "POST",
            "/api/v1/pair",
            &[("Content-Type", "application/json")],
            br#"{"code":"000000","device_name":"Pixel"}"#,
        );
        assert_eq!(wrong.status, 401);

        let paired = request(
            address,
            "POST",
            "/api/v1/pair",
            &[("Content-Type", "application/json")],
            format!(
                r#"{{"code":"123456","device_name":"Pixel","client_version":"0.1.0","client_protocol":{PROTOCOL}}}"#
            )
            .as_bytes(),
        );
        assert_eq!(paired.status, 200);
        let token: PairReply = serde_json::from_slice(&paired.body).unwrap();
        assert_eq!(token.protocol, PROTOCOL);
        // This fixture binds loopback, so no TLS identity is issued.
        assert!(token.tls_fingerprint.is_empty());
        assert_ne!(server.pairing_code(), "123456");
        assert!(!token.host_version.is_empty());
        assert!(token
            .capabilities
            .iter()
            .any(|capability| capability == "stream"));
        let auth = format!("Bearer {}", token.token);

        let catalog = request(
            address,
            "GET",
            "/api/v1/catalog",
            &[("Authorization", &auth)],
            b"",
        );
        assert_eq!(catalog.status, 200);
        let catalog_body = String::from_utf8_lossy(&catalog.body);
        assert!(catalog_body.contains("Whiplash"));
        assert!(catalog_body.contains("track-1"));

        let diagnostic_export = request(
            address,
            "GET",
            "/api/v1/diagnostics",
            &[("Authorization", &auth)],
            b"",
        );
        assert_eq!(diagnostic_export.status, 200);
        assert!(String::from_utf8_lossy(&diagnostic_export.body).contains("listener"));

        let partial = request(
            address,
            "GET",
            "/api/v1/stream/track-1",
            &[("Authorization", &auth), ("Range", "bytes=1-3")],
            b"",
        );
        assert_eq!(partial.status, 206);
        assert_eq!(partial.body, b"bcd");
        assert_eq!(
            partial.headers.get("content-range").map(String::as_str),
            Some("bytes 1-3/8")
        );
        assert_eq!(
            partial.headers.get("content-length").map(String::as_str),
            Some("3")
        );

        let artwork = request(
            address,
            "GET",
            "/api/v1/art/track-1",
            &[("Authorization", &auth)],
            b"",
        );
        assert_eq!(artwork.status, 200);
        assert_eq!(artwork.body, b"fake jpeg");
        assert_eq!(
            artwork.headers.get("content-type").map(String::as_str),
            Some("image/jpeg")
        );

        let bad_quality = request(
            address,
            "GET",
            "/api/v1/stream/track-1?quality=ultra",
            &[("Authorization", &auth)],
            b"",
        );
        assert_eq!(bad_quality.status, 400);

        let no_art = request(
            address,
            "GET",
            "/api/v1/art/unknown",
            &[("Authorization", &auth)],
            b"",
        );
        assert_eq!(no_art.status, 404);

        let full = request(
            address,
            "GET",
            "/api/v1/stream/track-1",
            &[("Authorization", &auth)],
            b"",
        );
        assert_eq!(full.status, 200);
        assert_eq!(full.body, b"abcdefgh");
        assert_eq!(
            full.headers.get("content-length").map(String::as_str),
            Some("8")
        );

        let download = request(
            address,
            "GET",
            "/api/v1/download/track-1",
            &[("Authorization", &auth)],
            b"",
        );
        assert_eq!(download.status, 200);
        assert_eq!(download.body, b"abcdefgh");
        assert_eq!(
            download.headers.get("x-eternal-sha256").map(String::as_str),
            Some("9c56cc51b374c3ba189210d5b6d4bf57790d351c96c47c02190ecf1e430635ab")
        );
        let diagnostics = server.diagnostics();
        assert!(diagnostics.iter().any(|entry| entry.status == Some(206)));
        assert!(diagnostics.iter().any(|entry| entry.status == Some(200)));
        drop(server);
        let restarted = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            library(),
            Some("123456".to_owned()),
            Some(devices.clone()),
        )
        .unwrap();
        let persisted = request(
            restarted.address(),
            "GET",
            "/api/v1/catalog",
            &[("Authorization", &auth)],
            b"",
        );
        assert_eq!(persisted.status, 200);
        drop(restarted);
        let _ = std::fs::remove_file(devices);
    }

    #[test]
    fn device_download_report_persists_counts_and_drops_local_ids() {
        let devices = std::env::temp_dir().join(format!(
            "eternal-sync-devices-{}.json",
            random_token().unwrap()
        ));
        let server = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            library(),
            Some("123456".to_owned()),
            Some(devices.clone()),
        )
        .unwrap();
        let paired = request(
            server.address(),
            "POST",
            "/api/v1/pair",
            &[("Content-Type", "application/json")],
            format!(
                r#"{{"code":"123456","device_name":"Pixel","client_version":"0.1.0","client_protocol":{PROTOCOL}}}"#
            )
            .as_bytes(),
        );
        assert_eq!(paired.status, 200);
        let token: PairReply = serde_json::from_slice(&paired.body).unwrap();
        let auth = format!("Bearer {}", token.token);

        let denied = request(
            server.address(),
            "POST",
            "/api/v1/device-downloads",
            &[("Content-Type", "application/json")],
            br#"{"downloads":["track-1"],"subscriptions":["playlist-1"]}"#,
        );
        assert_eq!(denied.status, 401);

        let accepted = request(
            server.address(),
            "POST",
            "/api/v1/device-downloads",
            &[("Authorization", &auth), ("Content-Type", "application/json")],
            br#"{"downloads":["track-1","local:imported","track-2"],"subscriptions":["playlist-1","playlist-2"]}"#,
        );
        assert_eq!(accepted.status, 200);
        let summary = server.device_downloads();
        assert_eq!(
            summary.get("Pixel"),
            Some(&DeviceDownloadSummary {
                downloads: 2,
                subscriptions: 2,
            })
        );
        assert_eq!(
            load_device_download_summaries(&devices.with_file_name("device-downloads.json"))
                .get("Pixel"),
            Some(&DeviceDownloadSummary {
                downloads: 2,
                subscriptions: 2,
            })
        );

        drop(server);
        let stored =
            std::fs::read_to_string(devices.with_file_name("device-downloads.json")).unwrap();
        assert!(!stored.contains("local:"));
        let _ = std::fs::remove_file(devices.with_file_name("device-downloads.json"));
        let _ = std::fs::remove_file(devices);
    }

    #[test]
    fn oversized_pair_body_is_rejected() {
        let server = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            library(),
            Some("123456".to_owned()),
            None,
        )
        .unwrap();
        let body = vec![b'x'; MAX_PAIR_BODY + 1];
        let response = request(server.address(), "POST", "/api/v1/pair", &[], &body);
        assert_eq!(response.status, 413);
    }

    #[cfg(not(feature = "dev-host-updates"))]
    #[test]
    fn dev_host_update_routes_are_not_available_in_production_builds() {
        let server = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            library(),
            Some("123456".to_owned()),
            None,
        )
        .unwrap();
        for path in ["/api/v1/app/android.version", "/api/v1/app/android.apk"] {
            let response = request(server.address(), "GET", path, &[], b"");
            assert_eq!(response.status, 404, "{path}");
        }
    }

    #[cfg(feature = "dev-host-updates")]
    #[test]
    fn dev_apk_download_requires_authorization_when_enabled() {
        std::env::set_var("ETERNAL_DEV_HOST_UPDATES", "1");
        let server = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            library(),
            Some("123456".to_owned()),
            None,
        )
        .unwrap();
        let response = request(server.address(), "GET", "/api/v1/app/android.apk", &[], b"");
        assert_eq!(response.status, 401);
        std::env::remove_var("ETERNAL_DEV_HOST_UPDATES");
    }

    #[test]
    fn pairing_rate_limit_returns_429_after_repeated_failures() {
        let server = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            library(),
            Some("123456".to_owned()),
            None,
        )
        .unwrap();
        for _ in 0..PAIR_ATTEMPTS_PER_IP {
            let response = request(
                server.address(),
                "POST",
                "/api/v1/pair",
                &[],
                br#"{"code":"000000","device_name":"probe"}"#,
            );
            assert_eq!(response.status, 401);
        }
        let limited = request(
            server.address(),
            "POST",
            "/api/v1/pair",
            &[],
            br#"{"code":"000000","device_name":"probe"}"#,
        );
        assert_eq!(limited.status, 429);
        assert!(limited.headers.get("retry-after").is_some());
    }

    #[test]
    fn pairing_attempts_are_bounded_per_source_and_clear_on_success() {
        let mut attempts = PairAttempts::new();
        let ip = std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 10));
        let other = std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 11));
        let now = Instant::now();
        for _ in 0..PAIR_ATTEMPTS_PER_IP {
            assert!(attempts.allowed(ip, now));
            attempts.record_failure(ip, now);
        }
        assert!(!attempts.allowed(ip, now));
        assert!(attempts.lockout_seconds(now) > 0);
        assert!(attempts.allowed(other, now));
        attempts.record_success(ip);
        assert_eq!(attempts.lockout_seconds(now), 0);
        assert!(attempts.allowed(ip, now));
    }

    #[test]
    fn pairing_code_expires_and_rotates() {
        let now = Instant::now();
        let mut code = PairingCode::new("123456".to_owned(), now);
        assert_eq!(code.seconds_remaining(now), PAIR_CODE_TTL.as_secs());
        assert!(!code.expired(now));
        let expired_at = code.expires_at + Duration::from_secs(1);
        assert!(code.expired(expired_at));
        code.refresh_if_expired(expired_at).unwrap();
        assert_ne!(code.value, "123456");
        assert_eq!(code.failures, 0);
        assert!(code.seconds_remaining(expired_at) > 0);
    }

    #[test]
    fn pairing_code_rotates_after_its_failure_budget() {
        let server = SyncServer::start_with_devices(
            "127.0.0.1",
            0,
            library(),
            Some("123456".to_owned()),
            None,
        )
        .unwrap();
        let first = server.pairing_code();
        for _ in 0..PAIR_CODE_ROTATE_AFTER_FAILURES {
            let response = request(
                server.address(),
                "POST",
                "/api/v1/pair",
                &[],
                br#"{"code":"000000","device_name":"probe"}"#,
            );
            assert_eq!(response.status, 401);
        }
        assert_ne!(server.pairing_code(), first);
    }

    #[test]
    fn pairing_attempts_have_a_global_bound_and_expire() {
        let mut attempts = PairAttempts::new();
        let now = Instant::now();
        for index in 0..PAIR_ATTEMPTS_GLOBAL {
            let ip = std::net::IpAddr::V4(std::net::Ipv4Addr::new(198, 51, 100, index as u8));
            attempts.record_failure(ip, now);
        }
        let candidate = std::net::IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 1));
        assert!(!attempts.allowed(candidate, now));
        assert!(attempts.allowed(
            candidate,
            now + PAIR_ATTEMPT_WINDOW + Duration::from_secs(1)
        ));
    }

    #[test]
    fn routes_exclude_loopback_and_wildcard_and_put_tailnet_first() {
        let tailnet = SocketAddr::from(([100, 100, 20, 30], 47831));
        let lan = SocketAddr::from(([192, 0, 2, 10], 47831));
        let loopback = SocketAddr::from(([127, 0, 0, 1], 47831));
        let wildcard = SocketAddr::from(([0, 0, 0, 0], 47831));
        assert_eq!(
            routes_for_addresses(&[lan, loopback, tailnet, wildcard]),
            vec![format!("https://{tailnet}"), format!("https://{lan}")]
        );
        assert!(routes_for_addresses(&[loopback, wildcard]).is_empty());
    }

    #[test]
    fn multiple_listeners_share_the_catalog_and_use_one_port() {
        let server = SyncServer::start_many_with_devices(
            &["127.0.0.1".into(), "::1".into()],
            0,
            library(),
            Some("123456".into()),
            None,
        )
        .unwrap();
        assert_eq!(server.addresses().len(), 2);
        assert_eq!(server.addresses()[0].port(), server.addresses()[1].port());
        for address in server.addresses() {
            assert_eq!(
                request(*address, "GET", "/api/v1/ping", &[], b"").status,
                200
            );
        }
    }

    #[test]
    fn a_partial_listener_failure_is_reported_and_not_advertised() {
        let server = SyncServer::start_many_with_devices(
            &["127.0.0.1".into(), "not-a-socket-address".into()],
            0,
            library(),
            Some("123456".into()),
            None,
        )
        .unwrap();
        assert_eq!(server.addresses().len(), 1);
        assert_eq!(server.listener_failures().len(), 1);
        assert!(server.local_routes().is_empty());
        assert_eq!(
            request(server.address(), "GET", "/api/v1/ping", &[], b"").status,
            200
        );
    }

    #[test]
    fn download_filename_headers_are_ascii_and_preserve_utf8() {
        let header = content_disposition("10 - Bluebeard\u{2019}s wife.flac");
        assert!(header.is_ascii());
        assert!(header.contains("filename=\"10 - Bluebeard_s wife.flac\""));
        assert!(header.contains("filename*=UTF-8''10%20-%20Bluebeard%E2%80%99s%20wife.flac"));
    }

    #[test]
    fn album_artwork_takes_precedence_over_a_track_picture() {
        let directory =
            std::env::temp_dir().join(format!("eternal-album-artwork-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let cover = directory.join("cover.png");
        let bytes = b"album-primary-cover".to_vec();
        std::fs::write(&cover, &bytes).unwrap();
        let source = Source {
            path: directory.join("track.flac"),
            size: 1,
            mime: "audio/flac".to_owned(),
            artwork: None,
            album_artwork: Some(cover),
            track_id: Some(eternal_core::TrackId(7)),
        };
        let loaded = load_artwork(&source).expect("album cover");
        assert_eq!(loaded.bytes.as_ref(), &bytes);
        assert_eq!(loaded.mime, "image/png");
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn artwork_derivatives_are_resized_and_cached_as_jpeg() {
        let mut source = image::RgbImage::new(800, 400);
        for pixel in source.pixels_mut() {
            *pixel = image::Rgb([20, 160, 90]);
        }
        let mut encoded = Vec::new();
        image::DynamicImage::ImageRgb8(source)
            .write_to(
                &mut std::io::Cursor::new(&mut encoded),
                image::ImageFormat::Png,
            )
            .unwrap();
        let resized = resize_artwork(&encoded, 256).unwrap();
        assert_eq!(resized.mime, "image/jpeg");
        let decoded = image::load_from_memory(&resized.bytes[..]).unwrap();
        assert_eq!(decoded.width(), 256);
        assert_eq!(decoded.height(), 128);
    }

    #[test]
    fn diagnostics_carry_request_ids_and_auth_failures_without_credentials() {
        let server =
            SyncServer::start("127.0.0.1", 0, library(), Some("123456".to_owned())).unwrap();
        assert_eq!(
            request(
                server.address(),
                "GET",
                "/api/v1/ping",
                &[("X-Eternal-Request-Id", "client-request-7")],
                b""
            )
            .status,
            200
        );
        assert_eq!(
            request(server.address(), "GET", "/api/v1/catalog", &[], b"").status,
            401
        );
        let entries = server.diagnostics();
        assert!(entries
            .iter()
            .any(|entry| entry.request_id == "client-request-7"));
        assert!(entries
            .iter()
            .any(|entry| entry.status == Some(401) && entry.stage == "authorization"));
        assert!(!format!("{entries:?}").contains("123456"));
    }

    type TestResponse = (u16, Option<(&'static str, &'static str)>, String);

    fn lrclib_test_server(responses: Vec<TestResponse>) -> (String, JoinHandle<()>) {
        let server = Server::http("127.0.0.1:0").unwrap();
        let address = server.server_addr().to_ip().unwrap();
        let base = format!("http://{address}");
        let handle = thread::spawn(move || {
            for (status, header, body) in responses {
                let Ok(request) = server.recv() else {
                    break;
                };
                let mut response = Response::from_string(body).with_status_code(StatusCode(status));
                if let Some((name, value)) = header {
                    if let Ok(header) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
                        response.add_header(header);
                    }
                }
                let _ = request.respond(response);
            }
        });
        (base, handle)
    }

    fn lrclib_record(file: Option<&str>) -> String {
        serde_json::json!({
            "id": 7,
            "instrumental": false,
            "duration": 1.0,
            "trackName": "Whiplash",
            "artistName": "aespa",
            "albumName": "Whiplash",
            "plainLyrics": "plain fallback",
            "syncedLyrics": "[00:01.00]synced fallback",
            "lyricsfile": file,
        })
        .to_string()
    }

    fn lrclib_collab_record(id: i64, artist: &str, duration: f64) -> String {
        serde_json::json!({
            "id": id,
            "instrumental": false,
            "duration": duration,
            "trackName": "ICONIC BY MISTAKE",
            "artistName": artist,
            "albumName": "ICONIC BY MISTAKE",
            "lyricsfile": "version: '1.0'\nlines:\n  - text: Line\n    start_ms: 1000\n",
        })
        .to_string()
    }

    #[test]
    fn lrclib_prefers_the_full_collaboration_credit() {
        let mut library = library();
        let track = &mut library.catalog.tracks[0];
        track.title = "ICONIC BY MISTAKE".to_owned();
        track.artist = "LE SSERAFIM".to_owned();
        track.album_artist = "LE SSERAFIM, ILLIT, KATSEYE".to_owned();
        track.album = "ICONIC BY MISTAKE".to_owned();
        track.duration_ms = Some(178_000);
        let track = track.clone();
        let (base, handle) = lrclib_test_server(vec![
            (200, None, lrclib_collab_record(1, "LE SSERAFIM", 178.0)),
            (
                200,
                None,
                lrclib_collab_record(2, "LE SSERAFIM, ILLIT, KATSEYE", 177.0),
            ),
        ]);
        let reply = fetch_lrclib(&track, &base, "test", 1024 * 1024);
        handle.join().unwrap();

        assert_eq!(reply.status, "found");
        assert_eq!(reply.document.expect("document").provider_id, Some(2));
    }

    #[test]
    fn lrclib_matches_deluxe_editions_against_the_base_album() {
        let mut library = library();
        let track = &mut library.catalog.tracks[0];
        track.title = "Rockstar".to_owned();
        track.artist = "LISA".to_owned();
        track.album_artist = "LISA".to_owned();
        track.album = "Alter Ego (Deluxe Edition)".to_owned();
        track.duration_ms = Some(138_213);
        let track = track.clone();
        assert_eq!(album_base_title("Alter Ego (Deluxe Edition)"), "Alter Ego");
        assert_eq!(album_base_title("Alter Ego [Expanded]"), "Alter Ego");
        assert_eq!(album_base_title("Alter Ego"), "Alter Ego");
        let params = lrclib_search_params(&track, "LISA");
        assert!(params.contains("album_name=Alter%20Ego"));
        assert!(!params.contains("Deluxe"));
        let record = LrclibRecord {
            id: Some(7),
            instrumental: false,
            duration: Some(138.0),
            track_name: Some("Rockstar".to_owned()),
            artist_name: Some("LISA".to_owned()),
            album_name: Some("Alter Ego".to_owned()),
            plain_lyrics: None,
            synced_lyrics: None,
            lyricsfile: None,
        };
        assert!(record_matches_track(&record, &track));
    }

    #[test]
    fn lrclib_accepts_a_few_seconds_of_duration_drift() {
        let mut library = library();
        let track = &mut library.catalog.tracks[0];
        track.title = "How We Party".to_owned();
        track.artist = "DJ Blyatman; XS Project".to_owned();
        track.album_artist = "DJ Blyatman; XS Project".to_owned();
        track.album = "How We Party".to_owned();
        track.duration_ms = Some(268_788);
        let track = track.clone();
        let record = LrclibRecord {
            id: Some(16_433_529),
            instrumental: false,
            duration: Some(272.0),
            track_name: Some("How We Party".to_owned()),
            artist_name: Some("DJ Blyatman & XS Project".to_owned()),
            album_name: Some("How We Party".to_owned()),
            plain_lyrics: None,
            synced_lyrics: None,
            lyricsfile: None,
        };
        assert!(record_matches_track(&record, &track));
        assert!(duration_matches(Some(272.0), Some(268_788)));
        assert!(!duration_matches(Some(280.0), Some(268_788)));
    }

    #[test]
    fn lrclib_prefers_a_matching_album_before_duration() {
        let track = library().catalog.tracks[0].clone();
        let matching_album = LrclibRecord {
            id: Some(7),
            instrumental: false,
            duration: Some(1.4),
            track_name: Some("Whiplash".to_owned()),
            artist_name: Some("aespa".to_owned()),
            album_name: Some("Whiplash".to_owned()),
            plain_lyrics: None,
            synced_lyrics: None,
            lyricsfile: None,
        };
        let closer_duration = LrclibRecord {
            id: Some(8),
            instrumental: false,
            duration: Some(1.0),
            track_name: Some("Whiplash".to_owned()),
            artist_name: Some("aespa".to_owned()),
            album_name: Some("Compilation".to_owned()),
            plain_lyrics: None,
            synced_lyrics: None,
            lyricsfile: None,
        };

        assert!(record_better(&matching_album, &closer_duration, &track));
    }

    #[test]
    fn lrclib_uses_lyricsfile_without_word_sync() {
        let file = "version: '1.0'\nlines:\n  - text: Hello\n    start_ms: 1200\n";
        let (base, handle) = lrclib_test_server(vec![(200, None, lrclib_record(Some(file)))]);
        let track = library().catalog.tracks[0].clone();
        let reply = fetch_lrclib(&track, &base, "test", 1024 * 1024);
        handle.join().unwrap();

        assert_eq!(reply.status, "found");
        let document = reply.document.expect("document");
        assert_eq!(document.provider_id, Some(7));
        assert_eq!(document.lines.len(), 1);
        assert_eq!(document.lines[0].text, "Hello");
        assert_eq!(document.lines[0].start_ms, 1200);
        assert!(reply.retry_after_seconds.is_none());
    }

    #[test]
    fn lrclib_404_falls_back_to_unambiguous_search() {
        let file = "version: '1.0'\nlines:\n  - text: Search hit\n    start_ms: 2000\n";
        let (base, handle) = lrclib_test_server(vec![
            (404, None, "{}".to_owned()),
            (200, None, format!("[{}]", lrclib_record(Some(file)))),
        ]);
        let track = library().catalog.tracks[0].clone();
        let reply = fetch_lrclib(&track, &base, "test", 1024 * 1024);
        handle.join().unwrap();

        assert_eq!(reply.status, "found");
        assert_eq!(
            reply.document.expect("document").lines[0].text,
            "Search hit"
        );
    }

    #[test]
    fn lrclib_ambiguous_search_is_not_selected() {
        let file = "version: '1.0'\nlines:\n  - text: Ambiguous\n    start_ms: 2000\n";
        let duplicate = lrclib_record(Some(file));
        let (base, handle) = lrclib_test_server(vec![
            (404, None, "{}".to_owned()),
            (200, None, format!("[{duplicate},{duplicate}]")),
        ]);
        let track = library().catalog.tracks[0].clone();
        let reply = fetch_lrclib(&track, &base, "test", 1024 * 1024);
        handle.join().unwrap();

        assert_eq!(reply.status, "not_found");
        assert!(reply.document.is_none());
    }

    #[test]
    fn lrclib_get_by_id_returns_record() {
        let file = "version: '1.0'\nlines:\n  - text: By id\n    start_ms: 2000\n";
        let (base, handle) = lrclib_test_server(vec![(200, None, lrclib_record(Some(file)))]);
        let reply = fetch_lrclib_by_id(7, &base, "test", 1024 * 1024);
        handle.join().unwrap();

        assert_eq!(reply.status, "found");
        assert_eq!(reply.document.expect("document").lines[0].text, "By id");
    }

    #[test]
    fn lrclib_retry_after_is_preserved() {
        let (base, handle) =
            lrclib_test_server(vec![(429, Some(("Retry-After", "12")), "{}".to_owned())]);
        let track = library().catalog.tracks[0].clone();
        let reply = fetch_lrclib(&track, &base, "test", 1024 * 1024);
        handle.join().unwrap();

        assert_eq!(reply.status, "unavailable");
        assert_eq!(reply.retry_after_seconds, Some(12));
    }

    #[test]
    fn only_successful_lyrics_are_cached() {
        assert!(should_cache_lyrics(&LyricsReply {
            status: "found".to_owned(),
            ..LyricsReply::default()
        }));
        assert!(should_cache_lyrics(&LyricsReply {
            status: "instrumental".to_owned(),
            ..LyricsReply::default()
        }));
        assert!(!should_cache_lyrics(&LyricsReply {
            status: "not_found".to_owned(),
            ..LyricsReply::default()
        }));
        assert!(!should_cache_lyrics(&LyricsReply {
            status: "unavailable".to_owned(),
            ..LyricsReply::default()
        }));
    }

    #[test]
    fn lrclib_503_is_distinct_from_not_found() {
        let (base, handle) = lrclib_test_server(vec![(503, None, "{}".to_owned())]);
        let track = library().catalog.tracks[0].clone();
        let reply = fetch_lrclib(&track, &base, "test", 1024 * 1024);
        handle.join().unwrap();

        assert_eq!(reply.status, "unavailable");
        assert!(reply.document.is_none());
    }

    #[cfg(feature = "dev-host-updates")]
    #[test]
    fn gradle_metadata_supplies_the_current_apk_version() {
        let directory =
            std::env::temp_dir().join(format!("eternal-apk-version-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let apk = directory.join("app-debug.apk");
        std::fs::write(&apk, b"apk").unwrap();
        std::fs::write(
            directory.join("output-metadata.json"),
            br#"{"elements":[{"versionCode":188,"versionName":"0.1.187"}]}"#,
        )
        .unwrap();
        assert_eq!(gradle_apk_version(&apk), Some((188, "0.1.187".to_owned())));
        let _ = std::fs::remove_dir_all(directory);
    }

    #[cfg(feature = "dev-host-updates")]
    #[test]
    fn configured_apk_finds_the_gradle_output_under_a_known_root() {
        let root = std::env::temp_dir().join(format!("eternal-apk-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let relative = Path::new("android/app/build/outputs/apk/debug/app-debug.apk");
        let apk = root.join(relative);
        std::fs::create_dir_all(apk.parent().unwrap()).unwrap();
        std::fs::write(&apk, b"apk").unwrap();
        assert_eq!(
            apk_from_roots(&[root.join("missing-root"), root.clone()], relative),
            Some(apk.clone())
        );
        assert_eq!(apk_from_roots(&[root.join("nowhere")], relative), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn release_country_codes_get_reader_names() {
        assert_eq!(country_name("XW"), "Worldwide");
        assert_eq!(country_name("kr"), "South Korea");
        assert_eq!(country_name("US"), "United States");
        assert_eq!(country_name("ZZ"), "");
    }

    #[test]
    fn artist_relations_become_songwriter_and_producer_credits() {
        let mut reply = TrackCreditsReply::default();
        append_artist_relations(
            &mut reply,
            &[
                serde_json::json!({
                    "target-type": "artist",
                    "type": "composer",
                    "artist": { "name": "Writer One" }
                }),
                serde_json::json!({
                    "target-type": "artist",
                    "type": "producer",
                    "artist": { "name": "Producer One" },
                    "attributes": ["co-producer"]
                }),
                serde_json::json!({
                    "target-type": "work",
                    "type": "composer"
                }),
            ],
        );
        assert_eq!(reply.credits.len(), 2);
        assert_eq!(reply.credits[0].role, "composer");
        assert_eq!(reply.credits[1].detail, "co-producer");
    }

    #[test]
    fn recording_artist_sort_name_matches_a_local_latin_alias() {
        let recording = serde_json::json!({
            "artist-credit": [{
                "name": "длб",
                "artist": { "name": "длб", "sort-name": "dlb" }
            }]
        });
        assert!(recording_matches_artist(&recording, "dlb"));
        assert!(!recording_matches_artist(&recording, "another artist"));
    }

    #[test]
    fn album_metadata_key_normalizes_album_artist_and_album() {
        let mut track = library().catalog.tracks[0].clone();
        track.album_artist = "  AESPA ".to_owned();
        track.album = " Whiplash ".to_owned();
        assert_eq!(album_metadata_key(&track), "aespa\u{1f}whiplash");
        track.album_artist = String::new();
        assert_eq!(album_metadata_key(&track), "aespa\u{1f}whiplash");
    }

    #[test]
    fn credits_cache_round_trip_preserves_entries_and_album_checks() {
        let directory = std::env::temp_dir().join(format!(
            "eternal-credits-cache-{}-{}",
            std::process::id(),
            random_token().unwrap()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("musicbrainz-credits.json");
        let fixture = library();
        let key = credit_cache_key(&fixture.catalog.tracks[0]);
        let cache = CreditsCache {
            version: CREDITS_CACHE_VERSION,
            entries: HashMap::from([(
                key.clone(),
                TrackCreditsReply {
                    status: "found".to_owned(),
                    release_title: "Whiplash".to_owned(),
                    ..Default::default()
                },
            )]),
            album_artist_checked: HashSet::from(["aespa\u{1f}whiplash".to_owned()]),
            cooldown_until_unix_ms: 0,
            album_retry_after_unix_ms: HashMap::new(),
        };
        std::fs::write(&path, serde_json::to_vec(&cache).unwrap()).unwrap();
        let server = SyncServer::start("127.0.0.1", 0, fixture, Some("123456".into())).unwrap();
        server.set_credits_cache_path(path.clone());
        assert_eq!(
            server
                .state
                .credits
                .lock()
                .unwrap()
                .get(&key)
                .unwrap()
                .status,
            "found"
        );
        assert!(server
            .state
            .album_artist_checked
            .lock()
            .unwrap()
            .contains("aespa\u{1f}whiplash"));
        assert!(server
            .state
            .artist_credits_path
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|artist_path| artist_path.ends_with("artist-credits.json")));
        drop(server);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn credits_endpoint_serves_cached_reply_without_queueing_metadata() {
        let directory = std::env::temp_dir().join(format!(
            "eternal-credits-endpoint-{}-{}",
            std::process::id(),
            random_token().unwrap()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("musicbrainz-credits.json");
        let fixture = library();
        let key = credit_cache_key(&fixture.catalog.tracks[0]);
        let cache = CreditsCache {
            version: CREDITS_CACHE_VERSION,
            entries: HashMap::from([(
                key,
                TrackCreditsReply {
                    status: "found".to_owned(),
                    release_title: "Cached release".to_owned(),
                    ..Default::default()
                },
            )]),
            album_artist_checked: HashSet::new(),
            cooldown_until_unix_ms: 0,
            album_retry_after_unix_ms: HashMap::new(),
        };
        std::fs::write(&path, serde_json::to_vec(&cache).unwrap()).unwrap();
        let server = SyncServer::start("127.0.0.1", 0, fixture, Some("123456".into())).unwrap();
        server.set_credits_cache_path(path);
        authorize(&server, "credits-cache-token");
        let response = request(
            server.address(),
            "GET",
            "/api/v1/credits/track-1",
            &[("Authorization", "Bearer credits-cache-token")],
            b"",
        );
        assert_eq!(response.status, 200);
        let reply: TrackCreditsReply = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(reply.status, "found");
        assert_eq!(reply.release_title, "Cached release");
        assert!(server
            .state
            .album_metadata_queued
            .lock()
            .unwrap()
            .is_empty());
        drop(server);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn metadata_prefetch_is_dormant_until_a_credits_cache_is_configured() {
        let server = SyncServer::start("127.0.0.1", 0, library(), Some("123456".into())).unwrap();
        server.prefetch_track_metadata("track-1");
        assert!(server
            .state
            .album_metadata_queued
            .lock()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn artist_credits_merge_preserves_existing_entries_and_overrides() {
        let directory = std::env::temp_dir().join(format!(
            "eternal-artist-credits-{}-{}",
            std::process::id(),
            random_token().unwrap()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("artist-credits.json");
        std::fs::write(
            &path,
            serde_json::json!({
                "version": 1,
                "entries": { "existing": { "raw_artist": "Existing" } },
                "overrides": { "override": { "raw_artist": "Override" } }
            })
            .to_string(),
        )
        .unwrap();
        let entries = vec![
            ResolvedCreditEntry {
                key: "existing".to_owned(),
                credits: eternal_core::artist_credits::ArtistCredits::from_local("Existing"),
            },
            ResolvedCreditEntry {
                key: "override".to_owned(),
                credits: eternal_core::artist_credits::ArtistCredits::from_local("Override"),
            },
            ResolvedCreditEntry {
                key: "new-key".to_owned(),
                credits: eternal_core::artist_credits::ArtistCredits::from_local("New Artist"),
            },
        ];
        assert!(merge_artist_credits_file(&path, &entries).unwrap());
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["version"], 1);
        assert_eq!(value["entries"]["existing"]["raw_artist"], "Existing");
        assert_eq!(value["entries"]["new-key"]["raw_artist"], "New Artist");
        assert_eq!(value["overrides"]["override"]["raw_artist"], "Override");
        assert!(value["entries"].get("override").is_none());
        assert!(!merge_artist_credits_file(&path, &entries).unwrap());
        let _ = std::fs::remove_dir_all(directory);
    }

    static MUSICBRAINZ_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn reset_musicbrainz_gate_for_test() {
        let mut gate = musicbrainz_gate().lock().unwrap();
        gate.last_request = None;
        gate.blocked_until = None;
        gate.consecutive_busy = 0;
    }

    #[test]
    fn musicbrainz_gate_round_trips_a_persisted_cooldown() {
        let _guard = MUSICBRAINZ_TEST_LOCK.lock().unwrap();
        reset_musicbrainz_gate_for_test();
        let now_ms = unix_now_ms();
        musicbrainz_restore_cooldown_until_unix_ms(now_ms + 60_000);
        assert!(musicbrainz_cooldown_remaining_secs().is_some_and(|seconds| seconds <= 60));
        assert!(musicbrainz_cooldown_until_unix_ms() > now_ms);
        {
            let mut gate = musicbrainz_gate().lock().unwrap();
            gate.blocked_until = None;
        }
        assert!(musicbrainz_cooldown_remaining_secs().is_none());
        musicbrainz_restore_cooldown_until_unix_ms(now_ms.saturating_sub(1_000));
        assert!(musicbrainz_cooldown_remaining_secs().is_none());
        reset_musicbrainz_gate_for_test();
    }

    #[test]
    fn musicbrainz_busy_cooldown_has_a_minimum_and_backs_off() {
        let _guard = MUSICBRAINZ_TEST_LOCK.lock().unwrap();
        reset_musicbrainz_gate_for_test();
        assert_eq!(
            musicbrainz_retry_after_seconds(None),
            MUSICBRAINZ_BUSY_DEFAULT_SECS
        );
        assert_eq!(
            musicbrainz_retry_after_seconds(Some("1")),
            MUSICBRAINZ_BUSY_DEFAULT_SECS
        );
        assert_eq!(musicbrainz_retry_after_seconds(Some("120")), 120);
        assert_eq!(
            musicbrainz_retry_after_seconds(Some("99999")),
            MUSICBRAINZ_BUSY_MAX_SECS
        );
        assert_eq!(musicbrainz_record_busy(1), MUSICBRAINZ_BUSY_DEFAULT_SECS);
        {
            let mut gate = musicbrainz_gate().lock().unwrap();
            gate.blocked_until = None;
        }
        assert_eq!(
            musicbrainz_record_busy(1),
            MUSICBRAINZ_BUSY_DEFAULT_SECS * 2
        );
        reset_musicbrainz_gate_for_test();
    }

    #[test]
    fn musicbrainz_requests_are_serialized() {
        use std::io::{Read, Write};
        let _guard = MUSICBRAINZ_TEST_LOCK.lock().unwrap();
        reset_musicbrainz_gate_for_test();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let in_flight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let max_in_flight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let server_in_flight = in_flight.clone();
        let server_max = max_in_flight.clone();
        let server_thread = std::thread::spawn(move || {
            let mut handlers = Vec::new();
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let active_count = server_in_flight.clone();
                let max_count = server_max.clone();
                handlers.push(std::thread::spawn(move || {
                    let active = active_count
                        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                        + 1;
                    max_count.fetch_max(active, std::sync::atomic::Ordering::SeqCst);
                    let mut request = [0u8; 512];
                    let _ = stream.read(&mut request);
                    std::thread::sleep(Duration::from_millis(1_500));
                    let body = "{\"ok\":true}";
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.flush();
                    active_count.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                }));
            }
            for handler in handlers {
                let _ = handler.join();
            }
        });
        let previous = std::env::var("ETERNAL_MUSICBRAINZ_BASE_URL").ok();
        std::env::set_var("ETERNAL_MUSICBRAINZ_BASE_URL", format!("http://{address}"));
        let first = std::thread::spawn(|| musicbrainz_get("/ws/2/test"));
        std::thread::sleep(Duration::from_millis(100));
        let second = std::thread::spawn(|| musicbrainz_get("/ws/2/test"));
        assert!(first.join().unwrap().is_ok());
        assert!(second.join().unwrap().is_ok());
        server_thread.join().unwrap();
        assert_eq!(max_in_flight.load(std::sync::atomic::Ordering::SeqCst), 1);
        match previous {
            Some(value) => std::env::set_var("ETERNAL_MUSICBRAINZ_BASE_URL", value),
            None => std::env::remove_var("ETERNAL_MUSICBRAINZ_BASE_URL"),
        }
        reset_musicbrainz_gate_for_test();
        assert_eq!(in_flight.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn album_metadata_job_reuses_cached_album_without_musicbrainz() {
        let directory = std::env::temp_dir().join(format!(
            "eternal-album-job-{}-{}",
            std::process::id(),
            random_token().unwrap()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("musicbrainz-credits.json");
        let fixture = library();
        let track = fixture.catalog.tracks[0].clone();
        let album_key = album_metadata_key(&track);
        let cache = CreditsCache {
            version: CREDITS_CACHE_VERSION,
            entries: HashMap::from([(
                credit_cache_key(&track),
                TrackCreditsReply {
                    status: "found".to_owned(),
                    release_title: "Whiplash".to_owned(),
                    ..Default::default()
                },
            )]),
            album_artist_checked: HashSet::from([album_key.clone()]),
            cooldown_until_unix_ms: 0,
            album_retry_after_unix_ms: HashMap::new(),
        };
        std::fs::write(&path, serde_json::to_vec(&cache).unwrap()).unwrap();
        let server = SyncServer::start("127.0.0.1", 0, fixture, Some("123456".into())).unwrap();
        server.set_credits_cache_path(path);
        let job = MetadataJob {
            album_key,
            track_id: "track-1".to_owned(),
        };
        assert!(matches!(
            run_album_metadata_job(&server.state, &job),
            AlbumMetadataOutcome::Done
        ));
        drop(server);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn album_metadata_job_uses_local_artist_credits_without_musicbrainz() {
        let _guard = MUSICBRAINZ_TEST_LOCK.lock().unwrap();
        reset_musicbrainz_gate_for_test();
        let directory = std::env::temp_dir().join(format!(
            "eternal-album-local-credits-{}-{}",
            std::process::id(),
            random_token().unwrap()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("musicbrainz-credits.json");
        let artist_path = directory.join("artist-credits.json");
        let fixture = library();
        let track = fixture.catalog.tracks[0].clone();
        let album_key = album_metadata_key(&track);
        let cache = CreditsCache {
            version: CREDITS_CACHE_VERSION,
            entries: HashMap::from([(
                credit_cache_key(&track),
                TrackCreditsReply {
                    status: "found".to_owned(),
                    release_title: "Whiplash".to_owned(),
                    ..Default::default()
                },
            )]),
            album_artist_checked: HashSet::new(),
            cooldown_until_unix_ms: 0,
            album_retry_after_unix_ms: HashMap::new(),
        };
        std::fs::write(&path, serde_json::to_vec(&cache).unwrap()).unwrap();
        let credits = eternal_core::artist_credits::ArtistCredits::from_local("aespa");
        let mut entries = serde_json::Map::new();
        entries.insert(
            artist_credit_key("aespa", "Whiplash", "Whiplash"),
            serde_json::to_value(&credits).unwrap(),
        );
        std::fs::write(
            &artist_path,
            serde_json::json!({
                "version": 1,
                "entries": entries,
                "overrides": {}
            })
            .to_string(),
        )
        .unwrap();
        let server = SyncServer::start("127.0.0.1", 0, fixture, Some("123456".into())).unwrap();
        server.set_credits_cache_path(path);
        let job = MetadataJob {
            album_key: album_key.clone(),
            track_id: "track-1".to_owned(),
        };
        assert!(matches!(
            run_album_metadata_job(&server.state, &job),
            AlbumMetadataOutcome::Done
        ));
        assert!(server
            .state
            .album_artist_checked
            .lock()
            .unwrap()
            .contains(&album_key));
        server.prefetch_track_metadata("track-1");
        assert!(server
            .state
            .album_metadata_queued
            .lock()
            .unwrap()
            .is_empty());
        assert!(server
            .state
            .album_metadata_done
            .lock()
            .unwrap()
            .contains(&album_key));
        drop(server);
        reset_musicbrainz_gate_for_test();
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn metadata_prefetch_respects_cooldown_and_album_retry_window() {
        let _guard = MUSICBRAINZ_TEST_LOCK.lock().unwrap();
        reset_musicbrainz_gate_for_test();
        let directory = std::env::temp_dir().join(format!(
            "eternal-album-cooldown-{}-{}",
            std::process::id(),
            random_token().unwrap()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let server = SyncServer::start("127.0.0.1", 0, library(), Some("123456".into())).unwrap();
        server.set_credits_cache_path(directory.join("musicbrainz-credits.json"));
        server
            .state
            .album_metadata_retry_after
            .lock()
            .unwrap()
            .insert("aespa\u{1f}whiplash".to_owned(), unix_now_ms() + 60_000);
        server.prefetch_track_metadata("track-1");
        assert!(server
            .state
            .album_metadata_queued
            .lock()
            .unwrap()
            .is_empty());
        server
            .state
            .album_metadata_retry_after
            .lock()
            .unwrap()
            .remove("aespa\u{1f}whiplash");
        musicbrainz_restore_cooldown_until_unix_ms(unix_now_ms() + 60_000);
        server.prefetch_track_metadata("track-1");
        assert!(server
            .state
            .album_metadata_queued
            .lock()
            .unwrap()
            .is_empty());
        drop(server);
        reset_musicbrainz_gate_for_test();
        let _ = std::fs::remove_dir_all(directory);
    }

    struct FixtureRecentListening;

    impl RecentListeningSource for FixtureRecentListening {
        fn recent_entry_plays(&self, days: u32) -> Vec<(String, u64)> {
            vec![
                ("track-1".to_owned(), u64::from(days) + 2),
                ("not-in-catalog".to_owned(), 9),
            ]
        }
    }

    #[test]
    fn recent_listening_endpoint_filters_to_catalog_and_requires_auth() {
        let server = SyncServer::start("127.0.0.1", 0, library(), Some("123456".into())).unwrap();
        server.set_recent_listening_source(Arc::new(FixtureRecentListening));
        let denied = request(
            server.address(),
            "GET",
            "/api/v1/home/popular-albums?days=30",
            &[],
            b"",
        );
        assert_eq!(denied.status, 401);
        authorize(&server, "recent-token");
        let response = request(
            server.address(),
            "GET",
            "/api/v1/home/popular-albums?days=30",
            &[("Authorization", "Bearer recent-token")],
            b"",
        );
        assert_eq!(response.status, 200);
        let value: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(value["status"], "ok");
        assert_eq!(value["days"], 30);
        let tracks = value["tracks"].as_array().unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0]["id"], "track-1");
        assert_eq!(tracks[0]["plays"], 32);
        let invalid = request(
            server.address(),
            "GET",
            "/api/v1/home/popular-albums?days=0",
            &[("Authorization", "Bearer recent-token")],
            b"",
        );
        assert_eq!(invalid.status, 400);
    }
}
