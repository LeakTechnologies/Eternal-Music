#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod activation;
mod album_artwork;
mod album_identify;
mod album_info;
mod archive_import;
mod artist_portraits;
mod artwork;
mod artwork_edit;
mod artwork_palette;
mod artwork_worker;
mod availability;
mod conversion;
mod credit_enrich;
mod diagnostics;
mod disc;
mod discord_cover;
mod discord_presence;
mod enrich;
mod get_info;
mod lastfm;
mod lava;
#[cfg(target_os = "linux")]
mod linux_file_drop;
mod listening;
mod media_import;
mod menus;
mod picker;
mod selection;
mod startup;
mod state;
mod theme;
mod ui;
mod view;
mod window_plan;

use eternal_core::artist_credits::ArtistCredits;
use eternal_core::{
    import_itunes_xml, CddaOpener, Document, Membership, PlayState, Player, PlayerStatus, Playlist,
    PlaylistId, Prober, RepeatMode, TrackId,
};
use eternal_sync::{
    local_ipv4, ArtistProfileSource, PlayEvent, PlaybackSessionEvent, PlaybackSessionRecorder,
    PlaylistChange, PlaylistWriter, RatingEvent, RatingWriter, SyncCatalogCache, SyncLibrary,
    SyncServer,
};
use serde::Deserialize;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{atomic::AtomicBool, Arc, Mutex, OnceLock};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};
use ui::{
    AlbumGridItem, AlbumGridTrack, AppWindow, ArtworkItem, BrowserEntry, CoverFlowItem,
    CoverFlowTrack, GroupAlbum, GroupEntry, GroupTrack, NewPopularRow, PlaylistLibraryItem,
    SourceRow, SyncDevice, SyncPlayback,
};
use view::LibraryView;

/// The album grid materialises only the rows near the viewport. The model is
/// reused so scrolling changes a small window instead of replacing a model
/// that contains every album in the library.
struct AlbumGridState {
    model: Rc<VecModel<AlbumGridItem>>,
    start: usize,
    end: usize,
    total: usize,
    attached: bool,
}

impl Default for AlbumGridState {
    fn default() -> Self {
        Self {
            model: Rc::new(VecModel::from(Vec::<AlbumGridItem>::new())),
            start: 0,
            end: 0,
            total: 0,
            attached: false,
        }
    }
}

#[derive(Default)]
struct PlaylistHeroState {
    playlist: Option<PlaylistId>,
    tracks: Vec<TrackId>,
    covers: Vec<PathBuf>,
    palettes: Vec<[[u8; 3]; 8]>,
    tiles: Vec<usize>,
    previous: Vec<usize>,
    next: usize,
    alternate: bool,
    artwork_revision: u64,
}

/// A small LRU of decoded images. A library can contain many more covers than
/// the visible page, so keeping every decoded bitmap for the session is a slow
/// memory leak that shows up as scrolling lag once the working set spills.
struct ImageCache {
    entries: HashMap<PathBuf, slint::Image>,
    order: VecDeque<PathBuf>,
    capacity: usize,
}

impl ImageCache {
    fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    fn get(&mut self, path: &Path) -> Option<slint::Image> {
        let image = self.entries.get(path)?.clone();
        self.order.retain(|entry| entry != path);
        self.order.push_back(path.to_owned());
        Some(image)
    }

    fn insert(&mut self, path: PathBuf, image: slint::Image) {
        self.entries.insert(path.clone(), image);
        self.order.retain(|entry| entry != &path);
        self.order.push_back(path);
        while self.entries.len() > self.capacity {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    fn get_or_load(&mut self, path: &Path) -> slint::Image {
        if let Some(image) = self.get(path) {
            return image;
        }
        let image = slint::Image::load_from_path(path).unwrap_or_default();
        self.insert(path.to_path_buf(), image.clone());
        image
    }
}

thread_local! {
    /// The album grid asks for the same small covers many times while a list of
    /// 64 albums is being refreshed. Keep a bounded number of decoded Slint
    /// images so a repaint does not decode and upload the same JPEG again.
    static ALBUM_GRID_IMAGES: RefCell<ImageCache> =
        RefCell::new(ImageCache::new(192));
    /// Artist portraits are also decoded repeatedly while the Artists/Genres
    /// views refresh. Cache them by path, like the grid covers, but with a
    /// separate bound because portraits are larger.
    static ARTIST_PORTRAIT_IMAGES: RefCell<ImageCache> =
        RefCell::new(ImageCache::new(96));
    /// The current artist header and lightbox need the source portrait rather
    /// than the 512 px card derivative, so they keep a small separate cache.
    static ARTIST_PORTRAIT_FULL_IMAGES: RefCell<ImageCache> =
        RefCell::new(ImageCache::new(4));
    /// The current playlist collage and its cached cover palettes. Rendering the
    /// header from this cache keeps playback refreshes from rebuilding it.
    static PLAYLIST_HERO: RefCell<PlaylistHeroState> =
        RefCell::new(PlaylistHeroState::default());
    /// One primary/featured artist index per visible library revision.
    static ARTIST_INDEX_CACHE: RefCell<Option<ArtistIndexCache>> = RefCell::new(None);
    /// Portrait/album palette used by the Artists lava field, keyed by source.
    static ARTIST_PALETTE_CACHE: RefCell<HashMap<String, (PathBuf, [[u8; 3]; 8])>>
        = RefCell::new(HashMap::new());
    static ALBUM_GRID_STATE: RefCell<AlbumGridState> =
        RefCell::new(AlbumGridState::default());
    static ALBUM_GRID_SYNCING: Cell<bool> = const { Cell::new(false) };
}

struct AlbumGridSyncGuard;

impl Drop for AlbumGridSyncGuard {
    fn drop(&mut self) {
        ALBUM_GRID_SYNCING.with(|syncing| syncing.set(false));
    }
}

#[derive(Clone)]
struct ArtistIndexCache {
    key: (u64, String, u64, u64),
    primary: Rc<Vec<NamedGroup>>,
    all: Rc<Vec<NamedGroup>>,
}

fn load_cached_image(
    cache: &'static std::thread::LocalKey<RefCell<ImageCache>>,
    path: &Path,
) -> slint::Image {
    cache.with(|cache| cache.borrow_mut().get_or_load(path))
}

fn load_thumbnail_image(
    cache: &'static std::thread::LocalKey<RefCell<ImageCache>>,
    path: &Path,
    max_edge: u32,
) -> slint::Image {
    let Some(thumbnail) = artwork::cover_thumbnail_at(path, max_edge) else {
        return slint::Image::default();
    };
    load_cached_image(cache, &thumbnail)
}

/// Album grid tiles and the playlist hero draw at roughly 168 logical px, so a
/// 256 px derivative is the right source at the current 150% scale.
fn album_grid_image(path: &Path) -> slint::Image {
    load_thumbnail_image(&ALBUM_GRID_IMAGES, path, 256)
}

/// Playlist rows draw a 32 px square. Loading the album-grid bitmap there makes
/// every visible row upload a much larger texture than it can show.
fn playlist_row_image(path: &Path) -> slint::Image {
    load_thumbnail_image(&ALBUM_GRID_IMAGES, path, 64)
}

fn artist_portrait_image(path: &Path) -> slint::Image {
    load_thumbnail_image(&ARTIST_PORTRAIT_IMAGES, path, 512)
}

/// The artist profile header and its full-window lightbox show the source
/// portrait; only the artist cards use the 512 px derivative.
fn artist_portrait_full_image(path: &Path) -> slint::Image {
    load_cached_image(&ARTIST_PORTRAIT_FULL_IMAGES, path)
}

/// The player bar and library background use different palettes when a view
/// has its own field. The player bar always follows the playing artwork; the
/// library background follows the active Albums/Artists/Playlist view.
struct LavaPalettes {
    player_bar: [[u8; 3]; 8],
    library: Option<[[u8; 3]; 8]>,
}

#[allow(clippy::too_many_arguments)]
fn lava_palettes(
    library_view: i32,
    playlist_mode: bool,
    album_theme: bool,
    theme_accent: [u8; 3],
    theme_dark: bool,
    has_now_playing: bool,
    playing: Option<[[u8; 3]; 8]>,
    album: Option<[[u8; 3]; 8]>,
    artist: Option<[[u8; 3]; 8]>,
    playlist: Option<[[u8; 3]; 8]>,
) -> LavaPalettes {
    let playing_palette = playing.unwrap_or_else(lava::neutral);
    let player_bar = if has_now_playing {
        playing_palette
    } else {
        lava::neutral()
    };
    let library = if library_view == 1 && album_theme {
        Some(lava::themed(theme_accent, theme_dark))
    } else if library_view == 1 {
        Some(if has_now_playing {
            playing_palette
        } else {
            album.unwrap_or_else(lava::ambient)
        })
    } else if library_view == 2 {
        Some(artist.unwrap_or_else(lava::ambient))
    } else if playlist_mode {
        Some(playlist.unwrap_or_else(|| {
            if has_now_playing {
                playing_palette
            } else {
                lava::ambient()
            }
        }))
    } else {
        None
    };
    LavaPalettes {
        player_bar,
        library,
    }
}

/// Blend the current collage palettes slot-by-slot. Averaging rather than
/// concatenating keeps the eight lava centres coherent, while rotating one tile
/// at a time means only a quarter of the field changes per step.
fn playlist_hero_palette(state: &PlaylistHeroState) -> [[u8; 3]; 8] {
    let mut sums = [[0u32; 3]; 8];
    let mut count = 0u32;
    for index in &state.tiles {
        let Some(palette) = state.palettes.get(*index) else {
            continue;
        };
        count += 1;
        for (slot, colour) in palette.iter().enumerate() {
            sums[slot][0] += u32::from(colour[0]);
            sums[slot][1] += u32::from(colour[1]);
            sums[slot][2] += u32::from(colour[2]);
        }
    }
    if count == 0 {
        return lava::ambient();
    }
    let mut palette = [[0u8; 3]; 8];
    for (slot, colour) in palette.iter_mut().enumerate() {
        for channel in 0..3 {
            colour[channel] = (sums[slot][channel] / count).min(255) as u8;
        }
    }
    palette
}

fn apply_playlist_hero(window: &AppWindow, state: &PlaylistHeroState) {
    let cover = |slot: usize| {
        state
            .tiles
            .get(slot)
            .and_then(|index| state.covers.get(*index))
            .map(|path| album_grid_image(path))
            .unwrap_or_default()
    };
    let previous_cover = |slot: usize| {
        state
            .previous
            .get(slot)
            .and_then(|index| state.covers.get(*index))
            .map(|path| album_grid_image(path))
            .unwrap_or_default()
    };
    let has_cover = |tiles: &[usize], slot: usize| {
        tiles
            .get(slot)
            .is_some_and(|index| state.covers.get(*index).is_some())
    };
    window.set_playlist_cover_0(cover(0));
    window.set_playlist_cover_1(cover(1));
    window.set_playlist_cover_2(cover(2));
    window.set_playlist_cover_3(cover(3));
    window.set_playlist_previous_cover_0(previous_cover(0));
    window.set_playlist_previous_cover_1(previous_cover(1));
    window.set_playlist_previous_cover_2(previous_cover(2));
    window.set_playlist_previous_cover_3(previous_cover(3));
    window.set_playlist_cover_0_visible(has_cover(&state.tiles, 0));
    window.set_playlist_cover_1_visible(has_cover(&state.tiles, 1));
    window.set_playlist_cover_2_visible(has_cover(&state.tiles, 2));
    window.set_playlist_cover_3_visible(has_cover(&state.tiles, 3));
    window.set_playlist_previous_cover_0_visible(has_cover(&state.previous, 0));
    window.set_playlist_previous_cover_1_visible(has_cover(&state.previous, 1));
    window.set_playlist_previous_cover_2_visible(has_cover(&state.previous, 2));
    window.set_playlist_previous_cover_3_visible(has_cover(&state.previous, 3));
    window.set_playlist_alternate(state.alternate);
    let palette = playlist_hero_palette(state);
    let model: Vec<slint::Color> = palette
        .iter()
        .map(|colour| slint::Color::from_rgb_u8(colour[0], colour[1], colour[2]))
        .collect();
    window.set_playlist_lava_palette(Rc::new(VecModel::from(model)).into());
}

fn refresh_playlist_hero(window: &AppWindow, view: &LibraryView) {
    let playlist = view.active_playlist_id();
    let Some(playlist) = playlist else {
        PLAYLIST_HERO.with(|state| state.borrow_mut().playlist = None);
        window.set_playlist_hero_visible(false);
        return;
    };
    let tracks = view.visible.clone();
    let artwork_revision = album_artwork::revision();
    let unchanged = PLAYLIST_HERO.with(|state| {
        let state = state.borrow();
        state.playlist == Some(playlist)
            && state.tracks == tracks
            && state.artwork_revision == artwork_revision
    });
    if unchanged {
        window.set_playlist_hero_visible(true);
        return;
    }
    let mut covers = Vec::new();
    let mut palettes = Vec::new();
    let mut seen = HashSet::new();
    let mut total_ms = 0u64;
    for id in &tracks {
        let Some(track) = view.library.track(*id) else {
            continue;
        };
        total_ms = total_ms.saturating_add(track.duration_ms.unwrap_or(0));
        let album = album_artwork::AlbumRef::from_track(track);
        let key = (album.title.to_lowercase(), album.artist.to_lowercase());
        if !seen.insert(key) {
            continue;
        }
        if let Some(path) = album_artwork::primary(&album) {
            let palette = artwork_palette::from_cover(&path)
                .map(|accent| accent.palette)
                .unwrap_or_else(lava::ambient);
            covers.push(path);
            palettes.push(palette);
        }
        if covers.len() >= 12 {
            break;
        }
    }
    let total_seconds = total_ms / 1000;
    let duration = if total_seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            total_seconds / 3600,
            total_seconds / 60 % 60,
            total_seconds % 60
        )
    } else {
        format!("{}:{:02}", total_seconds / 60, total_seconds % 60)
    };
    let count = tracks.len();
    let meta = format!(
        "{count} song{} \u{00b7} {duration}",
        if count == 1 { "" } else { "s" }
    );
    let title = view
        .library
        .playlists
        .get(&playlist)
        .map(|playlist| playlist.name.clone())
        .unwrap_or_else(|| "Playlist".to_owned());
    PLAYLIST_HERO.with(|state| {
        let mut state = state.borrow_mut();
        state.playlist = Some(playlist);
        state.tracks = tracks;
        state.tiles = (0..covers.len().min(4)).collect();
        state.previous = state.tiles.clone();
        state.alternate = false;
        state.next = state.tiles.len();
        state.covers = covers;
        state.palettes = palettes;
        state.artwork_revision = artwork_revision;
    });
    window.set_playlist_hero_title(title.into());
    window.set_playlist_hero_meta(meta.into());
    window.set_playlist_hero_visible(true);
    PLAYLIST_HERO.with(|state| apply_playlist_hero(window, &state.borrow()));
}

fn rotate_playlist_hero(window: &AppWindow) {
    PLAYLIST_HERO.with(|state| {
        let mut state = state.borrow_mut();
        if state.covers.len() <= 4 || !window.get_playlist_hero_visible() {
            return;
        }
        let new_index = state.next % state.covers.len();
        state.next = state.next.wrapping_add(1);
        state.previous = state.tiles.clone();
        let mut tiles = vec![new_index];
        tiles.extend(state.tiles.iter().copied().take(3));
        state.tiles = tiles;
        state.alternate = !state.alternate;
        apply_playlist_hero(window, &state);
    });
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// A compact codec/quality description for the player bar. It uses the file's
/// own extension and probed fields; missing values stay absent rather than
/// being guessed.
fn quality_label(track: &eternal_core::Track) -> String {
    let format = track
        .path
        .as_deref()
        .and_then(|path| Path::new(path).extension())
        .map(|extension| extension.to_string_lossy().to_ascii_uppercase())
        .or_else(|| {
            track.kind.as_deref().map(|kind| {
                kind.trim()
                    .trim_end_matches(" audio file")
                    .trim_end_matches(" Audio File")
                    .to_ascii_uppercase()
            })
        })
        .filter(|value| !value.is_empty());
    let detail = match (track.bit_depth, track.sample_rate_hz) {
        (Some(depth), Some(rate)) if rate > 0 => {
            let rate = if rate % 1000 == 0 {
                format!("{} kHz", rate / 1000)
            } else {
                format!("{:.1} kHz", rate as f32 / 1000.0)
            };
            Some(format!("{depth}-bit / {rate}"))
        }
        _ => track.bit_rate_kbps.filter(|rate| *rate > 0).map(|rate| {
            if rate >= 1000 {
                format!("{:.2} mbps", rate as f32 / 1000.0)
            } else {
                format!("{rate} kbps")
            }
        }),
    };
    match (format, detail) {
        (Some(format), Some(detail)) => format!("{format} \u{00b7} {detail}"),
        (Some(format), None) => format,
        (None, Some(detail)) => detail,
        (None, None) => String::new(),
    }
}

fn store_artist_portrait(artist: &str, portrait: &eternal_sync::ArtistPortrait) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let directory = std::env::temp_dir().join("eternal-artist-portraits");
    std::fs::create_dir_all(&directory).ok()?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    artist.hash(&mut hash);
    portrait.source.hash(&mut hash);
    portrait.bytes.as_slice().hash(&mut hash);
    let extension = match portrait.mime {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    };
    let path = directory.join(format!("{:016x}.{extension}", hash.finish()));
    if !path.is_file() {
        std::fs::write(&path, portrait.bytes.as_slice()).ok()?;
    }
    Some(path)
}

/// What a background import worker finished.
enum ImportMessage {
    /// An Apple XML library and the path it came from.
    Library(PathBuf, Result<eternal_core::Library, String>),
    /// A catalog prepared off the UI thread after a library load.
    SyncCatalog {
        catalog: Result<SyncLibrary, String>,
        lan_enabled: bool,
    },
    /// Files chosen with Add File or Add Folder to Library: what probing made
    /// of them, whether the added paths should be remembered, the archive cover
    /// each extracted track arrived with, and how many archive entries were
    /// neither music nor a picture.
    Files {
        prepared: Vec<media_import::Prepared>,
        remember: bool,
        covers: Vec<(PathBuf, PathBuf)>,
        skipped: usize,
    },
}

/// What the player did since the interface last looked.
///
/// The original makes one movement of a finished track: when the track
/// reaches its end, the play date is stamped with that moment and the play
/// count moves up by one. Neither moved while the track was still playing.
///
/// A track that is advanced past makes a different movement, and only inside
/// its first seconds: the skip count moves up by one and the skip date is
/// stamped with that moment, while neither play field moves. An advance after
/// those seconds writes nothing at all.
#[derive(Debug, Default, PartialEq, Eq)]
struct PlayEvents {
    /// The track that reached its end.
    finished: Option<TrackId>,
    /// The track that was advanced past inside its first seconds.
    skipped: Option<TrackId>,
}

/// Watches the player and reports what happened to it.
///
/// The player owns which track is playing, when a track has ended, and when a
/// track was left early, so this only compares one status with the last.
#[derive(Default)]
struct PlayWatcher {
    current: Option<TrackId>,
    completed: u64,
    left_early: u64,
}

impl PlayWatcher {
    fn observe(&mut self, status: &PlayerStatus) -> PlayEvents {
        // A track that reached its end is the one that was playing before.
        let finished = if status.completed_plays != self.completed {
            self.completed = status.completed_plays;
            self.current
        } else {
            None
        };
        // The player reports a track it left before its end together with how
        // far it had played. The original counts that as a skip only inside the
        // track's first seconds, and writes nothing for an advance after them.
        let mut skipped = None;
        if status.left_early != self.left_early {
            self.left_early = status.left_early;
            skipped = status
                .last_left_early
                .filter(|left| left.at_seconds < eternal_core::playback::SKIP_WINDOW_SECONDS)
                .map(|left| left.track);
        }
        self.current = status.current_track;
        PlayEvents { finished, skipped }
    }
}

/// Play events arrive on the sync worker; the UI thread drains this queue.
struct SyncPlayQueue(Arc<Mutex<Vec<PlayEvent>>>);

impl eternal_sync::PlayRecorder for SyncPlayQueue {
    fn record(&self, event: PlayEvent) {
        if let Ok(mut queue) = self.0.lock() {
            queue.push(event);
        }
    }
}

/// Paired live-session lifecycle events arrive on the sync worker; the UI
/// thread writes them through the private listening recorder.
fn playback_session_events() -> &'static Arc<Mutex<Vec<PlaybackSessionEvent>>> {
    static EVENTS: OnceLock<Arc<Mutex<Vec<PlaybackSessionEvent>>>> = OnceLock::new();
    EVENTS.get_or_init(|| Arc::new(Mutex::new(Vec::new())))
}

struct SyncPlaybackSessionQueue(Arc<Mutex<Vec<PlaybackSessionEvent>>>);

impl PlaybackSessionRecorder for SyncPlaybackSessionQueue {
    fn record(&self, event: PlaybackSessionEvent) {
        if let Ok(mut queue) = self.0.lock() {
            queue.push(event);
        }
    }
}

/// Rating edits arrive on the sync worker; the UI thread applies and saves them.
fn rating_events() -> &'static Arc<Mutex<Vec<RatingEvent>>> {
    static EVENTS: OnceLock<Arc<Mutex<Vec<RatingEvent>>>> = OnceLock::new();
    EVENTS.get_or_init(|| Arc::new(Mutex::new(Vec::new())))
}

struct SyncRatingQueue(Arc<Mutex<Vec<RatingEvent>>>);

impl RatingWriter for SyncRatingQueue {
    fn set_rating(&self, event: RatingEvent) {
        crate::diagnostics::log(
            "rating",
            &format!(
                "sync rating queued track={:?} rating={:?} updated_at={}",
                event.track_id, event.rating, event.updated_at
            ),
        );
        if let Ok(mut queue) = self.0.lock() {
            queue.push(event);
        }
    }
}

/// Playlist edits arrive on the sync worker; the UI thread applies and saves
/// them exactly like ratings and play events.
fn playlist_events() -> &'static Arc<Mutex<Vec<PlaylistChange>>> {
    static EVENTS: OnceLock<Arc<Mutex<Vec<PlaylistChange>>>> = OnceLock::new();
    EVENTS.get_or_init(|| Arc::new(Mutex::new(Vec::new())))
}

struct SyncPlaylistQueue(Arc<Mutex<Vec<PlaylistChange>>>);

impl PlaylistWriter for SyncPlaylistQueue {
    fn apply(&self, change: PlaylistChange) {
        if let Ok(mut queue) = self.0.lock() {
            queue.push(change);
        }
    }
}

/// The classic blue accent colour: the
/// mid tone of its gradient, which runs from rgb(9, 87, 165) through
/// rgb(19, 124, 196) to rgb(60, 166, 219). Sampled from the icon resource of
/// the historical desktop reference.
const REFERENCE_ACCENT: (u8, u8, u8) = (0x13, 0x7c, 0xc4);

/// The interface families the Settings menu offers, one per entry.
///
/// A choice is a whole family, not a pairing: every theme uses a single family
/// and creates hierarchy with its weights (Regular for music data, Medium for
/// headings and the display text, Bold where a thing has to stand out). Mixing
/// two families in one theme was tried and is deliberately not done - the
/// metrics disagree and the result reads as two interfaces. "Segoe UI" is the
/// original's own family, kept for the parity case.
const FONT_CHOICES: [(&str, &str); 14] = [
    ("roboto", "Roboto"),
    ("instrument-sans", "Instrument Sans"),
    ("plus-jakarta-sans", "Plus Jakarta Sans"),
    ("manrope", "Manrope"),
    ("creto", "Creato Display"),
    ("poppins", "Poppins"),
    ("ibm-plex-sans", "IBM Plex Sans"),
    ("inter", "Inter"),
    ("source-sans-3", "Source Sans 3"),
    ("ibm-plex-mono", "IBM Plex Mono"),
    ("jetbrains-mono", "JetBrains Mono"),
    ("geist-mono", "Geist Mono"),
    ("ibm-plex-serif", "IBM Plex Serif"),
    ("segoe", "Segoe UI"),
];

/// The fresh-install interface family. Existing users keep any stored choice.
const DEFAULT_FONT: &str = "instrument-sans";

/// The platform's own accent colour.
///
/// This is the same colour the windowing backend puts into the Slint context
/// and that the stock widgets are tinted with by default, read from the
/// desktop's colourisation setting. The Settings menu can ask for it instead
/// of the reference tone.
#[cfg(windows)]
fn platform_accent_color() -> (u8, u8, u8) {
    use windows_sys::Win32::Graphics::{Dwm::DwmGetColorizationColor, Gdi::GetSysColor};
    const COLOR_HIGHLIGHT: i32 = 0;
    let mut argb: u32 = 0;
    let mut opaque: i32 = 0;
    // SAFETY: both pointers are to live, correctly typed locals and the call
    // only writes through them.
    let ok = unsafe { DwmGetColorizationColor(&mut argb, &mut opaque) } == 0;
    if ok {
        return (
            ((argb >> 16) & 0xff) as u8,
            ((argb >> 8) & 0xff) as u8,
            (argb & 0xff) as u8,
        );
    }
    // SAFETY: GetSysColor takes a colour index and returns a COLORREF.
    let color = unsafe { GetSysColor(COLOR_HIGHLIGHT) };
    (
        (color & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        ((color >> 16) & 0xff) as u8,
    )
}

#[cfg(not(windows))]
fn platform_accent_color() -> (u8, u8, u8) {
    REFERENCE_ACCENT
}

/// Whether Windows asks applications to avoid non-essential animation.
#[cfg(windows)]
fn prefers_reduced_motion() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
    };
    let mut enabled = 0i32;
    // SAFETY: the pointer addresses a live, correctly typed BOOL-sized local.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        )
    };
    ok != 0 && enabled == 0
}

#[cfg(not(windows))]
fn prefers_reduced_motion() -> bool {
    false
}

/// Every display the process can see, with its work area, device name and dpi.
///
/// The dpi is what makes a saved rectangle portable: a rectangle in physical
/// pixels means something only together with the scale it was measured at. The
/// device name is what makes the saved *display* portable: an index changes when
/// displays are re-ordered, a name does not.
#[cfg(windows)]
fn monitors() -> Vec<window_plan::Monitor> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    unsafe extern "system" fn visit(
        monitor: HMONITOR,
        _device: HDC,
        _area: *mut RECT,
        data: LPARAM,
    ) -> windows_sys::core::BOOL {
        let found = &mut *(data as *mut Vec<window_plan::Monitor>);
        // The extended structure carries the device name; the base one is what
        // GetMonitorInfoW is declared with, so the pointer is to the base member
        // and cbSize describes the extended structure.
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info.monitorInfo as *mut MONITORINFO) == 0 {
            return 1;
        }
        let work = info.monitorInfo.rcWork;
        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        // SAFETY: both pointers are to live locals; a failure leaves the 96 dpi
        // default, which is the neutral value rather than a wrong one.
        let dpi = unsafe {
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0 {
                dpi_x.max(48)
            } else {
                96
            }
        };
        let device: String = info
            .szDevice
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| char::from_u32(*c as u32).unwrap_or('?'))
            .collect();
        found.push(window_plan::Monitor {
            device,
            work: window_plan::Rect {
                x: work.left,
                y: work.top,
                width: (work.right - work.left).max(1) as u32,
                height: (work.bottom - work.top).max(1) as u32,
            },
            dpi,
        });
        1
    }

    let mut found: Vec<window_plan::Monitor> = Vec::new();
    // SAFETY: the callback has the signature EnumDisplayMonitors expects, and the
    // context it is handed is a live local that outlives the call.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(visit),
            &mut found as *mut Vec<window_plan::Monitor> as LPARAM,
        );
    }
    found
}

#[cfg(not(windows))]
fn monitors() -> Vec<window_plan::Monitor> {
    Vec::new()
}

/// Make the process per-monitor DPI aware.
///
/// Without it the window manager treats the sizes the application asks for as
/// unscaled ones and scales the window itself, so a size that fits the
/// display becomes larger than the display and the window is snapped to one
/// side of it. The awareness has to be set before any window exists.
#[cfg(windows)]
fn set_dpi_awareness() {
    use windows_sys::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    // SAFETY: the call takes a constant and changes this process's own
    // awareness, which is why it has to happen before the first window.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

#[cfg(not(windows))]
fn set_dpi_awareness() {}

/// Append one line to the window log.
///
/// The application is usually started by double-clicking its executable, which
/// gives it no console, so a diagnostic written to stderr is never seen. Window
/// placement problems are the ones that need numbers, so they go to a file
/// beside the settings instead: `%APPDATA%\Eternal\window.log`.
fn window_log(message: &str) {
    diagnostics::log("window", message);
}

/// The saved geometry in the form the planner takes, migrating the older keys.
///
/// Older state files hold a logical size and place with no display context. They
/// are converted once here, using the scale of the display at the saved point,
/// and thereafter the frame keys are what is read.
fn saved_geometry(
    state: &state::AppState,
    displays: &[window_plan::Monitor],
) -> window_plan::Saved {
    let rect = |value: (i32, i32, u32, u32)| window_plan::Rect {
        x: value.0,
        y: value.1,
        width: value.2,
        height: value.3,
    };
    let flags = window_plan::Saved {
        maximized: state.maximized == Some(true),
        minimized: state.minimized == Some(true),
        ..window_plan::Saved::default()
    };
    if let Some(frame) = state.window_frame {
        return window_plan::Saved {
            frame: Some(rect(frame)),
            display: state.window_display.clone(),
            dpi: state.window_dpi,
            work: state.window_work.map(rect),
            ..flags
        };
    }
    let (Some((width, height)), Some((x, y))) = (state.window, state.window_position) else {
        return flags;
    };
    // Legacy keys hold a logical size and place with no display context. The
    // scale has to come from the display at that place: the window's own scale
    // factor is 1.0 before it exists, which would leave a window a third too
    // small on a 150 % display.
    let monitor = displays
        .iter()
        .find(|monitor| {
            let work = monitor.work;
            x >= work.x && x < work.right() && y >= work.y && y < work.bottom()
        })
        .or_else(|| displays.first());
    let scale = monitor
        .map(|monitor| monitor.dpi as f64 / 96.0)
        .unwrap_or(1.0);
    let (border_width, border_height) = frame_border(monitor.map(|m| m.dpi).unwrap_or(96));
    // The legacy keys hold a *client* size, and the plan works in frame
    // rectangles, so the frame's own thickness is added here. Without it the
    // window is placed as if it were frameless and its bottom lands under the
    // taskbar.
    let frame = window_plan::Rect {
        x: (x as f64 * scale).round() as i32,
        y: (y as f64 * scale).round() as i32,
        width: (width as f64 * scale).round() as u32 + border_width.max(0) as u32,
        height: (height as f64 * scale).round() as u32 + border_height.max(0) as u32,
    };
    window_plan::Saved {
        frame: Some(frame),
        display: monitor.map(|monitor| monitor.device.clone()),
        dpi: monitor.map(|monitor| monitor.dpi),
        work: monitor.map(|monitor| monitor.work),
        ..flags
    }
}

/// How much a standard framed window adds around its client area at a dpi.
///
/// Needed before any window exists, so it comes from the system metrics for that
/// dpi rather than from measuring a window: the frame thickness on both sides and
/// the caption above.
#[cfg(windows)]
fn frame_border(dpi: u32) -> (i32, i32) {
    use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CXSMSIZE, SM_CYCAPTION, SM_CYSIZEFRAME,
    };
    // SAFETY: the calls take a metric index and a dpi and return plain values.
    unsafe {
        let padded = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        let side = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + padded;
        let vertical = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + padded;
        let caption = GetSystemMetricsForDpi(SM_CYCAPTION, dpi);
        let small = GetSystemMetricsForDpi(SM_CXSMSIZE, dpi); // keeps the scaled set honest
        let _ = small;
        (side * 2, vertical * 2 + caption)
    }
}

#[cfg(not(windows))]
fn frame_border(_dpi: u32) -> (i32, i32) {
    (0, 0)
}

/// The outer rectangle of the window with this title, frame included.
///
/// The toolkit reports a window's *client* size and its outer position, and the
/// window manager places the *frame*. A saved rectangle that mixes the two looks
/// correct until the window is placed near an edge, where the frame's own
/// thickness pushes a strip of the window behind the taskbar.
#[cfg(windows)]
fn window_outer_rect(title: &str) -> Option<(i32, i32, u32, u32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};
    let name: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the string is NUL-terminated, and the rectangle is a live local
    // that the call fills in.
    unsafe {
        let window = FindWindowW(std::ptr::null(), name.as_ptr());
        if window.is_null() {
            return None;
        }
        let mut rect = RECT::default();
        if GetWindowRect(window, &mut rect) == 0 {
            return None;
        }
        Some((
            rect.left,
            rect.top,
            (rect.right - rect.left).max(1) as u32,
            (rect.bottom - rect.top).max(1) as u32,
        ))
    }
}

#[cfg(not(windows))]
fn window_outer_rect(_title: &str) -> Option<(i32, i32, u32, u32)> {
    None
}

/// Apply the plan, once, before the window is shown.
///
/// The explicit size matters: the backend applies the interface's *preferred*
/// size when the window is shown, and that pass is what undid an early maximise
/// and what made the window flash at the wrong size. Setting a size explicitly
/// suppresses it.
fn apply_plan(window: &AppWindow, plan: &window_plan::Plan, border: (i32, i32)) {
    // The plan's rectangles are frames; the toolkit sizes client areas, so the
    // frame's own thickness is taken off before the size is set.
    let client = |frame: &window_plan::Rect| {
        (
            frame.width.saturating_sub(border.0.max(0) as u32).max(1),
            frame.height.saturating_sub(border.1.max(0) as u32).max(1),
        )
    };
    match plan {
        window_plan::Plan::Place { frame } | window_plan::Plan::Default { frame } => {
            let (width, height) = client(frame);
            window
                .window()
                .set_size(slint::PhysicalSize::new(width, height));
            window
                .window()
                .set_position(slint::PhysicalPosition::new(frame.x, frame.y));
        }
        window_plan::Plan::Maximize { display } => {
            // Maximising happens after the window is shown; the size and place
            // are set to the display's work area first so the two agree.
            if let Some(monitor) = monitors()
                .into_iter()
                .find(|monitor| display.as_deref() == Some(monitor.device.as_str()))
            {
                let (width, height) = client(&monitor.work);
                window
                    .window()
                    .set_size(slint::PhysicalSize::new(width, height));
                window
                    .window()
                    .set_position(slint::PhysicalPosition::new(monitor.work.x, monitor.work.y));
            }
        }
    }
}

/// Songs and Playlists keep separate table layouts. The other presentations
/// show grouped browsers rather than this table and deliberately use the
/// Songs layout.
fn playlist_layout(presentation: view::LibraryPresentation) -> bool {
    presentation == view::LibraryPresentation::Playlists
}

fn visible_columns(state: &state::AppState, presentation: view::LibraryPresentation) -> Vec<i32> {
    let stored = if playlist_layout(presentation) {
        state
            .playlist_visible_columns
            .as_deref()
            .or(state.visible_columns.as_deref())
    } else {
        state.visible_columns.as_deref()
    };
    stored
        .and_then(state::normalize_visible_columns)
        .unwrap_or_else(|| state::DEFAULT_VISIBLE_COLUMNS.to_vec())
}

fn column_widths(state: &state::AppState, presentation: view::LibraryPresentation) -> Vec<f32> {
    let stored = if playlist_layout(presentation) {
        state
            .playlist_column_widths
            .as_deref()
            .or(state.column_widths.as_deref())
    } else {
        state.column_widths.as_deref()
    };
    stored
        .and_then(state::normalize_column_widths)
        .unwrap_or_else(|| state::DEFAULT_COLUMN_WIDTHS.to_vec())
}

/// Apply the remembered layout for the current presentation. Called on launch
/// and whenever Songs or Playlists becomes visible, so a column choice made in
/// one surface cannot silently restyle the other.
fn apply_table_layout(
    window: &AppWindow,
    state: &state::AppState,
    presentation: view::LibraryPresentation,
) {
    let widths = column_widths(state, presentation);
    window.set_column_widths(Rc::new(VecModel::from(widths)).into());
    let columns = visible_columns(state, presentation);
    window.set_visible_columns(Rc::new(VecModel::from(columns)).into());
}

fn set_visible_columns(
    window: &AppWindow,
    view: &Rc<RefCell<view::LibraryView>>,
    remembered: &Rc<RefCell<state::AppState>>,
    columns: Vec<i32>,
) {
    let Some(columns) = state::normalize_visible_columns(&columns) else {
        return;
    };
    let presentation = view.borrow().presentation;
    window.set_visible_columns(Rc::new(VecModel::from(columns.clone())).into());
    let mut sort_reset = false;
    {
        let mut current = view.borrow_mut();
        let sort = current.effective_sort_column();
        if sort != 0 && !columns.contains(&sort) {
            if current.presentation == view::LibraryPresentation::Playlists {
                current.reset_playlist_sort();
            } else {
                current.sort_column = 0;
                current.sort_ascending = true;
                sort_reset = true;
            }
            current.rebuild();
            window.set_sort_column(0);
            window.set_sort_ascending(true);
        }
        refresh(window, &current);
    }
    let mut state = remembered.borrow_mut();
    if playlist_layout(presentation) {
        state.playlist_visible_columns = Some(columns);
    } else {
        state.visible_columns = Some(columns);
    }
    if sort_reset {
        state.sort_column = Some(0);
        state.sort_ascending = Some(true);
    }
    state.save();
}

fn toggle_visible_column(
    window: &AppWindow,
    view: &Rc<RefCell<view::LibraryView>>,
    remembered: &Rc<RefCell<state::AppState>>,
    column: i32,
) {
    if !(2..31).contains(&column) {
        return;
    }
    let presentation = view.borrow().presentation;
    let mut columns = visible_columns(&remembered.borrow(), presentation);
    if columns.contains(&column) {
        let metadata = columns.iter().filter(|candidate| **candidate >= 2).count();
        if metadata <= 1 {
            window.set_message("Keep at least one library column visible.".into());
            return;
        }
        columns.retain(|candidate| *candidate != column);
    } else {
        columns.push(column);
    }
    set_visible_columns(window, view, remembered, columns);
}

fn move_visible_column(
    window: &AppWindow,
    view: &Rc<RefCell<view::LibraryView>>,
    remembered: &Rc<RefCell<state::AppState>>,
    column: i32,
    insert: i32,
) {
    if !(2..31).contains(&column) {
        return;
    }
    let presentation = view.borrow().presentation;
    let mut columns = visible_columns(&remembered.borrow(), presentation);
    let Some(from) = columns.iter().position(|candidate| *candidate == column) else {
        return;
    };
    if from < 2 {
        return;
    }
    let mut insert = (insert.max(2) as usize).min(columns.len());
    let moved = columns.remove(from);
    if from < insert {
        insert = insert.saturating_sub(1);
    }
    columns.insert(insert.min(columns.len()), moved);
    set_visible_columns(window, view, remembered, columns);
}

const COLUMN_TITLES: [&str; 31] = [
    "",
    "",
    "Name",
    "Time",
    "Artist",
    "Album",
    "Genre",
    "Rating",
    "Plays",
    "Album Artist",
    "Composer",
    "Year",
    "Codec",
    "Format",
    "Bitrate",
    "Sample Rate",
    "Bit Depth",
    "Channels",
    "Size",
    "Date Added",
    "Date Modified",
    "Track #",
    "Disc #",
    "Grouping",
    "Comments",
    "Compilation",
    "Skip Count",
    "Last Skipped",
    "Last Played",
    "Album Rating",
    "Location",
];

fn album_sort_label(sort: view::AlbumSort) -> &'static str {
    match sort {
        view::AlbumSort::LibraryOrder => "Library order",
        view::AlbumSort::Album => "Album",
        view::AlbumSort::Artist => "Artist",
        view::AlbumSort::Year => "Release year",
        view::AlbumSort::RecentlyAdded => "Recently added",
        view::AlbumSort::Rating => "Rating",
        view::AlbumSort::Plays => "Plays",
    }
}

fn menu_entry(
    entries: &mut Vec<ui::MenuEntry>,
    title: impl Into<SharedString>,
    id: impl Into<SharedString>,
    checked: bool,
    separator: bool,
) {
    entries.push(ui::MenuEntry {
        title: title.into(),
        id: id.into(),
        enabled: true,
        checked,
        separator,
        submenu: false,
    });
}

fn album_filter_entries(view: &LibraryView) -> Vec<ui::MenuEntry> {
    let (genres, decades) = view.album_filter_options();
    let filter = &view.album_filter;
    let mut entries = Vec::new();
    menu_entry(
        &mut entries,
        "All genres",
        "album-filter-genre:",
        filter.genres.is_empty(),
        false,
    );
    for genre in genres {
        menu_entry(
            &mut entries,
            format!("Genre: {genre}"),
            format!("album-filter-genre:{genre}"),
            filter
                .genres
                .iter()
                .any(|active| active.eq_ignore_ascii_case(&genre)),
            false,
        );
    }
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "All decades",
        "album-filter-decade:",
        filter.decades.is_empty(),
        false,
    );
    for decade in decades {
        menu_entry(
            &mut entries,
            format!("{decade}s"),
            format!("album-filter-decade:{decade}"),
            filter.decades.contains(&decade),
            false,
        );
    }
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "Any rating",
        "album-filter-rating:0",
        filter.rating_min.is_none(),
        false,
    );
    for stars in [3u8, 4, 5] {
        menu_entry(
            &mut entries,
            format!("{stars} stars & up"),
            format!("album-filter-rating:{stars}"),
            filter.rating_min == Some(stars),
            false,
        );
    }
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "Clear filters",
        "album-filter-clear",
        false,
        false,
    );
    menu_entry(&mut entries, "Done", "album-filter-close", false, false);
    entries
}

fn album_sort_entries(view: &LibraryView) -> Vec<ui::MenuEntry> {
    let mut entries = Vec::new();
    for (sort, label) in [
        (view::AlbumSort::LibraryOrder, "Library order"),
        (view::AlbumSort::Album, "Album"),
        (view::AlbumSort::Artist, "Artist"),
        (view::AlbumSort::Year, "Release year"),
        (view::AlbumSort::RecentlyAdded, "Recently added"),
        (view::AlbumSort::Rating, "Rating"),
        (view::AlbumSort::Plays, "Plays"),
    ] {
        menu_entry(
            &mut entries,
            label,
            format!("album-sort:{}", sort.saved()),
            view.album_sort == sort,
            false,
        );
    }
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "Ascending",
        "album-direction:asc",
        !view.album_sort_descending,
        false,
    );
    menu_entry(
        &mut entries,
        "Descending",
        "album-direction:desc",
        view.album_sort_descending,
        false,
    );
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(&mut entries, "Done", "album-sort-close", false, false);
    entries
}

fn artist_album_sort_label(sort: view::ArtistAlbumSort) -> &'static str {
    match sort {
        view::ArtistAlbumSort::Year => "Release year",
        view::ArtistAlbumSort::Album => "Album",
        view::ArtistAlbumSort::RecentlyAdded => "Recently added",
        view::ArtistAlbumSort::Rating => "Rating",
        view::ArtistAlbumSort::Plays => "Plays",
    }
}

fn artist_album_filter_entries(view: &LibraryView) -> Vec<ui::MenuEntry> {
    let (genres, decades) = view.album_filter_options();
    let filter = &view.artist_album_filter;
    let mut entries = Vec::new();
    menu_entry(
        &mut entries,
        "All genres",
        "artist-album-filter-genre:",
        filter.genres.is_empty(),
        false,
    );
    for genre in genres {
        menu_entry(
            &mut entries,
            format!("Genre: {genre}"),
            format!("artist-album-filter-genre:{genre}"),
            filter
                .genres
                .iter()
                .any(|active| active.eq_ignore_ascii_case(&genre)),
            false,
        );
    }
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "All decades",
        "artist-album-filter-decade:",
        filter.decades.is_empty(),
        false,
    );
    for decade in decades {
        menu_entry(
            &mut entries,
            format!("{decade}s"),
            format!("artist-album-filter-decade:{decade}"),
            filter.decades.contains(&decade),
            false,
        );
    }
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "Any rating",
        "artist-album-filter-rating:0",
        filter.rating_min.is_none(),
        false,
    );
    for stars in [3u8, 4, 5] {
        menu_entry(
            &mut entries,
            format!("{stars} stars & up"),
            format!("artist-album-filter-rating:{stars}"),
            filter.rating_min == Some(stars),
            false,
        );
    }
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "Clear filters",
        "artist-album-filter-clear",
        false,
        false,
    );
    menu_entry(
        &mut entries,
        "Done",
        "artist-album-filter-close",
        false,
        false,
    );
    entries
}

fn artist_album_sort_entries(view: &LibraryView) -> Vec<ui::MenuEntry> {
    let mut entries = Vec::new();
    for (sort, label) in [
        (view::ArtistAlbumSort::Year, "Release year"),
        (view::ArtistAlbumSort::Album, "Album"),
        (view::ArtistAlbumSort::RecentlyAdded, "Recently added"),
        (view::ArtistAlbumSort::Rating, "Rating"),
        (view::ArtistAlbumSort::Plays, "Plays"),
    ] {
        menu_entry(
            &mut entries,
            label,
            format!("artist-album-sort:{}", sort.saved()),
            view.artist_album_sort == sort,
            false,
        );
    }
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "Ascending",
        "artist-album-direction:asc",
        !view.artist_album_sort_descending,
        false,
    );
    menu_entry(
        &mut entries,
        "Descending",
        "artist-album-direction:desc",
        view.artist_album_sort_descending,
        false,
    );
    menu_entry(&mut entries, String::new(), String::new(), false, true);
    menu_entry(
        &mut entries,
        "Done",
        "artist-album-sort-close",
        false,
        false,
    );
    entries
}

fn column_context_entries(
    column: i32,
    columns: &[i32],
    sort_column: i32,
    sort_ascending: bool,
) -> Vec<ui::MenuEntry> {
    let mut entries = Vec::new();
    let mut push = |title: String, id: String, enabled: bool, checked: bool, separator: bool| {
        let submenu = id == "columns";
        entries.push(ui::MenuEntry {
            title: title.into(),
            id: id.into(),
            enabled,
            checked,
            separator,
            submenu,
        });
    };
    if view::SortColumn::from_index(column).is_some() {
        push(
            "Sort Ascending".into(),
            format!("header-sort-asc-{column}"),
            true,
            sort_column == column && sort_ascending,
            false,
        );
        push(
            "Sort Descending".into(),
            format!("header-sort-desc-{column}"),
            true,
            sort_column == column && !sort_ascending,
            false,
        );
        push(String::new(), String::new(), false, false, true);
    }
    let display = columns.iter().position(|candidate| *candidate == column);
    if let Some(display) = display {
        if display > 2 {
            push(
                "Move Column Left".into(),
                format!("header-move-left-{column}"),
                true,
                false,
                false,
            );
        }
        if display + 1 < columns.len() {
            push(
                "Move Column Right".into(),
                format!("header-move-right-{column}"),
                true,
                false,
                false,
            );
        }
        if display > 2 || display + 1 < columns.len() {
            push(String::new(), String::new(), false, false, true);
        }
    }
    push("Columns".into(), "columns".into(), true, false, false);
    if let Some(title) = COLUMN_TITLES.get(column.max(0) as usize) {
        if column >= 2 && !title.is_empty() {
            let metadata = columns.iter().filter(|candidate| **candidate >= 2).count();
            let can_hide = columns.contains(&column) && metadata > 1;
            push(
                format!("Hide {title} Column"),
                format!("header-hide-{column}"),
                can_hide,
                false,
                false,
            );
            push(String::new(), String::new(), false, false, true);
        }
    }
    push(
        "Show All Columns".into(),
        "header-show-all-columns".into(),
        true,
        false,
        false,
    );
    push(
        "Reset Column Layout".into(),
        "header-reset-column-layout".into(),
        true,
        false,
        false,
    );
    push(
        "Reset Column Layout".into(),
        "header-reset-column-layout".into(),
        true,
        false,
        false,
    );
    entries
}

fn reset_column_layout(
    window: &AppWindow,
    view: &Rc<RefCell<view::LibraryView>>,
    remembered: &Rc<RefCell<state::AppState>>,
) {
    let presentation = view.borrow().presentation;
    let widths = state::DEFAULT_COLUMN_WIDTHS.to_vec();
    window.set_column_widths(Rc::new(VecModel::from(widths)).into());
    {
        let mut state = remembered.borrow_mut();
        if playlist_layout(presentation) {
            state.playlist_column_widths = None;
        } else {
            state.column_widths = None;
        }
        state.save();
    }
    set_visible_columns(
        window,
        view,
        remembered,
        state::DEFAULT_VISIBLE_COLUMNS.to_vec(),
    );
}

/// Sort the table by a column, toggling the direction when the same column is
/// chosen again, and keep the selected track selected across the reorder.
///
/// The choice is remembered in the application state, because the operator
/// almost always wants the same column and having to set it on every launch is
/// a chore. The save happens after the table is rebuilt, so a failed write
/// cannot leave the view sorted by one column and the state naming another.
fn sort_by_column(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    remembered: &Rc<RefCell<state::AppState>>,
    column: i32,
) {
    diagnostics::log("sort", &format!("header clicked: column {column}"));
    if view::SortColumn::from_index(column).is_none() {
        diagnostics::log("sort", &format!("column {column} is not a sort key"));
        return;
    }
    let mut current = view.borrow_mut();
    let playlist = current.presentation == view::LibraryPresentation::Playlists;
    if playlist {
        if current.playlist_sort_column == column {
            current.playlist_sort_ascending = !current.playlist_sort_ascending;
        } else {
            current.playlist_sort_column = column;
            current.playlist_sort_ascending = true;
        }
    } else if current.sort_column == column {
        current.sort_ascending = !current.sort_ascending;
    } else {
        current.sort_column = column;
        current.sort_ascending = true;
    }
    let selected = current.track_at(window.get_selected_row());
    current.rebuild();
    refresh(window, &current);
    if let Some(track) = selected {
        if let Some(index) = current.visible.iter().position(|visible| *visible == track) {
            window.set_selected_row(index as i32);
        }
    }
    let (sort_column, sort_ascending) = (
        current.effective_sort_column(),
        current.effective_sort_ascending(),
    );
    window.set_sort_column(sort_column);
    window.set_sort_ascending(sort_ascending);
    diagnostics::log(
        "sort",
        &format!(
            "sorted by column {sort_column} ascending {sort_ascending} over {} rows",
            current.visible.len()
        ),
    );
    drop(current);
    if !playlist {
        let mut state = remembered.borrow_mut();
        state.sort_column = Some(sort_column);
        state.sort_ascending = Some(sort_ascending);
        state.save();
    }
}

/// The file behind a table row, if it still resolves to one.
fn selected_track_path(view: &LibraryView, row: i32) -> Option<PathBuf> {
    view.track_at(row)
        .and_then(|id| view.library.track(id))
        .and_then(|track| track.path.as_deref())
        .and_then(media_import::source_path)
        .filter(|path| path.is_file())
}

/// Open the CD page and its import settings together.
///
/// Every Import CD entry point uses this, so the settings never appear over a
/// library view with no disc page behind them. The selected drive is taken from
/// the sidebar selection, or from the first readable disc when nothing is
/// selected yet.
fn open_cd_import(window: &AppWindow) {
    let drive = if window.get_selected_disc() >= 0 {
        window.get_selected_disc()
    } else {
        let sources = window.get_disc_sources();
        (0..sources.row_count())
            .find_map(|index| {
                let row = sources.row_data(index)?;
                (row.source >= 0).then_some(row.source)
            })
            .unwrap_or(-1)
    };
    if drive < 0 {
        window.set_message("No readable audio CD is available to import.".into());
        return;
    }
    window.set_selected_disc(drive);
    window.invoke_disc_selected(drive);
    window.set_disc_open(true);
    window.set_conversion_source(1);
    window.set_conversion_open(true);
    window.invoke_conversion_scan_cd();
}

/// Leave the CD import region when the CD page is no longer the active view.
pub(crate) fn close_cd_import_if_open(window: &AppWindow) {
    if window.get_conversion_open() && window.get_conversion_source() == 1 {
        window.set_conversion_open(false);
        window.invoke_conversion_closed();
    }
}

/// The file to convert when the request comes from the library rather than from
/// a file dialog: the highlighted row, or whatever is playing when nothing is
/// highlighted.
fn convertible_selection(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    player: &Rc<Player>,
) -> Option<PathBuf> {
    let current = view.borrow();
    let id = current.track_at(window.get_selected_row()).or_else(|| {
        player
            .status()
            .current_track
            .filter(|id| current.library.track(*id).is_some())
    })?;
    let track = current.library.track(id)?;
    let path = track.path.as_deref().and_then(media_import::source_path)?;
    path.is_file().then_some(path)
}

/// The managed music root used by a newly created Eternal library.
/// The default lives under the operating-system user profile on the system
/// drive. A media-drive root is an explicit user override, never a default.
const DEFAULT_MUSIC_FOLDER_NAME: &str = "Eternal Music Library";

/// Windows Explorer file drops are not forwarded by Slint's winit backend.
/// Install the shell drop handler on the existing native window and send paths
/// back to the UI thread for the normal add-file pipeline.
#[cfg(windows)]
fn install_file_drop(
    window: &slint::Window,
    sender: mpsc::Sender<Vec<PathBuf>>,
) -> Result<(), String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle();
    let handle = handle
        .window_handle()
        .map_err(|error| format!("the window has no native handle: {error}"))?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err("the native window is not a Win32 window".to_owned());
    };
    eternal_windows::file_drop::install(handle.hwnd.get(), sender)
}

/// On Linux/Wayland, Slint's winit backend does not forward external drops and
/// winit's Wayland backend has no file-drop implementation. Attach a small
/// Wayland data-device bridge to the window's existing wl_display instead.
#[cfg(target_os = "linux")]
fn install_linux_file_drop(
    window: &slint::Window,
    sender: mpsc::Sender<Vec<PathBuf>>,
) -> Result<linux_file_drop::FileDropBridge, String> {
    use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    let window_handle = window.window_handle();
    let display = window_handle
        .display_handle()
        .map_err(|error| format!("the window has no display handle: {error}"))?;
    let RawDisplayHandle::Wayland(display) = display.as_raw() else {
        return Err("external file drops are currently wired for Wayland only".to_owned());
    };
    // SAFETY: the raw display belongs to the live windowing backend and the
    // returned bridge is kept alive by the drop timer for the window lifetime.
    unsafe { linux_file_drop::install(display.display.as_ptr(), sender) }
}

/// The default writable library created when this machine has no library yet.
/// Resolved from the OS user profile; no user name or media-drive path is
/// hardcoded.
fn eternal_music_root() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    Some(
        PathBuf::from(profile)
            .join("Music")
            .join("Eternal")
            .join(DEFAULT_MUSIC_FOLDER_NAME),
    )
}

/// Default library file beside the managed music root. Uses the OS user
/// profile so the path is portable across machines.
fn default_library_path() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    Some(
        PathBuf::from(profile)
            .join("Music")
            .join("Eternal")
            .join("Eternal Music Library.xml"),
    )
}

/// Open an external provider page in the system browser.
///
/// The URLs are fixed constants owned by the caller; no user or provider text is
/// passed through a command shell on Windows.
fn open_external_url(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let status = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .status()
            .map_err(|error| error.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("the browser did not open (exit {status})"))
        }
    }
    #[cfg(not(windows))]
    {
        let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
            ("open", &[url])
        } else {
            ("xdg-open", &[url])
        };
        let status = std::process::Command::new(program)
            .args(args)
            .status()
            .map_err(|error| error.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("the browser did not open (exit {status})"))
        }
    }
}

/// The tailnet IPv4 address when Tailscale is installed and connected.
fn tailscale_ipv4() -> Option<std::net::Ipv4Addr> {
    let candidates = [
        "tailscale",
        r"C:\Program Files\Tailscale\tailscale.exe",
        "/usr/bin/tailscale",
        "/usr/local/bin/tailscale",
    ];
    for command in candidates {
        let mut child = std::process::Command::new(command);
        child.args(["ip", "-4"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x0800_0000);
        }
        let Ok(output) = child.output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(address) = text
            .lines()
            .map(str::trim)
            .find_map(|line| line.parse::<std::net::Ipv4Addr>().ok())
        {
            return Some(address);
        }
    }
    None
}

/// The addresses to ask the host to bind. The Tailscale and LAN listeners are
/// independent: enabling LAN never removes the Tailscale listener, and a
/// temporary Tailscale absence does not disable an available LAN listener.
///
/// `ETERNAL_SYNC_BIND` remains the explicit advanced override. It accepts a
/// comma-separated list so an operator can select specific interfaces without
/// opening a wildcard listener.
fn sync_binds(lan_enabled: bool) -> Vec<String> {
    if let Ok(value) = std::env::var("ETERNAL_SYNC_BIND") {
        let explicit: Vec<String> = value
            .split(',')
            .map(str::trim)
            .filter(|bind| !bind.is_empty())
            .map(str::to_owned)
            .collect();
        if !explicit.is_empty() {
            return explicit;
        }
    }

    let mut binds = Vec::new();
    if let Some(address) = tailscale_ipv4() {
        binds.push(address.to_string());
    }
    if lan_enabled {
        if let Some(address) = local_ipv4() {
            let bind = address.to_string();
            if !binds.contains(&bind) {
                binds.push(bind);
            }
        }
    }
    if binds.is_empty() {
        binds.push("127.0.0.1".to_owned());
    }
    binds
}

fn is_tailnet_ipv4(address: std::net::IpAddr) -> bool {
    let std::net::IpAddr::V4(address) = address else {
        return false;
    };
    let octets = address.octets();
    octets[0] == 100 && (64..=127).contains(&octets[1])
}

/// Create the first library, or reopen the default one if it survived a restart.
fn open_default_library(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    document: &Rc<RefCell<Option<Document>>>,
    remembered: &Rc<RefCell<state::AppState>>,
) {
    let Some(path) = default_library_path() else {
        return;
    };
    remember_active_library(&path);
    let music_root = eternal_music_root();
    if let Some(root) = &music_root {
        let _ = std::fs::create_dir_all(root);
    }
    if !path.is_file() {
        if let Some(library) = load_shadow_file(&path.with_extension("db")) {
            match Document::create(&path, music_root.as_deref()) {
                Ok(mut exported) => {
                    let _ = exported.apply(&library);
                    let _ = exported.save();
                    *document.borrow_mut() = Some(exported);
                    view.borrow_mut().replace(library);
                    refresh_sources(window, &view.borrow());
                    refresh(window, &view.borrow());
                    let mut state = remembered.borrow_mut();
                    state.library = Some(path.clone());
                    state.save();
                    window.set_message(
                        format!("Library restored from SQLite; exported {}", path.display()).into(),
                    );
                }
                Err(error) => {
                    diagnostics::log(
                        "library",
                        &format!("could not create the XML export: {error:#}"),
                    );
                    window
                        .set_message(format!("Could not create the XML export: {error:#}").into());
                }
            }
            return;
        }
    }
    let opened = if path.is_file() {
        Document::open(&path)
    } else {
        Document::create(&path, music_root.as_deref())
    };
    match opened {
        Ok(document_file) => {
            *document.borrow_mut() = Some(document_file);
            // The empty model is sufficient; Add File/Folder and CD import
            // write into the document from here.
            view.borrow_mut().replace(eternal_core::Library::new());
            refresh_sources(window, &view.borrow());
            refresh(window, &view.borrow());
            let mut state = remembered.borrow_mut();
            state.library = Some(path.clone());
            state.save();
            window.set_message(format!("Library ready: {}", path.display()).into());
        }
        Err(error) => {
            diagnostics::log(
                "library",
                &format!("could not create default library: {error:#}"),
            );
            window.set_message(format!("Could not create a library: {error:#}").into());
        }
    }
}

/// Create an explicitly named library and switch the application to it.
fn create_library_at(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    document: &Rc<RefCell<Option<Document>>>,
    remembered: &Rc<RefCell<state::AppState>>,
    path: PathBuf,
) {
    remember_active_library(&path);
    let music_root = path
        .parent()
        .map(|parent| parent.join(DEFAULT_MUSIC_FOLDER_NAME));
    if let Some(root) = &music_root {
        let _ = std::fs::create_dir_all(root);
    }
    match Document::create(&path, music_root.as_deref()) {
        Ok(created) => {
            *document.borrow_mut() = Some(created);
            view.borrow_mut().replace(eternal_core::Library::new());
            refresh_sources(window, &view.borrow());
            refresh(window, &view.borrow());
            let mut state = remembered.borrow_mut();
            state.library = Some(path.clone());
            state.save();
            window.set_message(format!("New library created: {}", path.display()).into());
        }
        Err(error) => {
            diagnostics::log("library", &format!("could not create library: {error:#}"));
            window.set_message(format!("Could not create the library: {error:#}").into());
        }
    }
}

fn shadow_library_path(xml_path: &Path) -> PathBuf {
    xml_path.with_extension("db")
}

static ACTIVE_LIBRARY_DB: std::sync::OnceLock<std::sync::Mutex<Option<PathBuf>>> =
    std::sync::OnceLock::new();

fn remember_active_library(xml_path: &Path) -> PathBuf {
    let database = shadow_library_path(xml_path);
    let slot = ACTIVE_LIBRARY_DB.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(database.clone());
    }
    database
}

fn active_library_database() -> Option<PathBuf> {
    ACTIVE_LIBRARY_DB
        .get()
        .and_then(|slot| slot.lock().ok().and_then(|slot| slot.clone()))
}

fn load_shadow_file(shadow: &Path) -> Option<eternal_core::Library> {
    let started = std::time::Instant::now();
    let loaded = eternal_db::library::LibraryStore::open(shadow)
        .and_then(|store| store.load_library())
        .ok();
    match loaded {
        Some(mut library) => {
            let dates = known_musicbrainz_release_dates();
            let dated = apply_known_release_dates(&mut library, &dates);
            if dated > 0 {
                diagnostics::log(
                    "library",
                    &format!("applied {dated} cached MusicBrainz release date(s)"),
                );
            }
            let album_dates = load_album_release_date_cache();
            let album_dated = apply_album_release_dates(&mut library, &album_dates);
            if album_dated > 0 {
                diagnostics::log(
                    "library",
                    &format!("applied {album_dated} known album release date(s)"),
                );
            }
            refresh_smart_playlists(&mut library);
            let filled = backfill_missing_sizes(&mut library);
            if filled > 0 {
                diagnostics::log(
                    "library",
                    &format!("filled {filled} missing file size(s) from disk"),
                );
            }
            diagnostics::log(
                "library",
                &format!(
                    "loaded shadow {} in {} ms ({} tracks)",
                    shadow.display(),
                    started.elapsed().as_millis(),
                    library.tracks.len()
                ),
            );
            Some(library)
        }
        None => None,
    }
}

/// Older shadow libraries were written before the folder scan recorded file
/// sizes. A stat per track is cheap and keeps the desktop Size column complete
/// without forcing a full rescan. Missing files stay absent rather than zero.
fn backfill_missing_sizes(library: &mut eternal_core::Library) -> usize {
    let mut filled = 0;
    for track in library.tracks.values_mut() {
        if track.size_bytes.is_some() {
            continue;
        }
        // XML libraries store `file://localhost/...` URLs with percent-encoded
        // spaces. Resolve those to a native path before asking the filesystem.
        let Some(path) = track
            .path
            .as_deref()
            .and_then(crate::media_import::source_path)
        else {
            continue;
        };
        if let Ok(metadata) = std::fs::metadata(&path) {
            if metadata.is_file() {
                track.size_bytes = Some(metadata.len());
                filled += 1;
            }
        }
    }
    filled
}

fn load_current_shadow(path: &Path) -> Option<eternal_core::Library> {
    let shadow = shadow_library_path(path);
    if !shadow.is_file() {
        return None;
    }
    let mut library = load_shadow_file(&shadow)?;
    if eternal_core::ensure_fresh_releases_playlist(
        &mut library,
        eternal_core::FRESH_RELEASES_MONTHS,
    ) {
        refresh_smart_playlists(&mut library);
    }
    Some(library)
}

/// Write the open library back to its file.
///
/// Called after a movement that changes what the file should contain. A save
/// that fails has to be loud: the operator made a change and is entitled to know
/// it exists only in this session. Nothing here is fatal - the session carries
/// on with the in-memory library.
///
/// No document means no file was imported, so there is nothing to write: added
/// files alone do not make a library file.
///
/// Returns `false` only when a save that should have happened did not, in which
/// case the status line already carries the reason and a caller must not replace
/// it with its own success message.
fn write_xml_export(
    document: &mut Document,
    library: &eternal_core::Library,
) -> anyhow::Result<(eternal_core::write::Applied, PathBuf)> {
    let applied = document.apply(library)?;
    let backup = document.save()?;
    Ok((applied, backup))
}

fn export_library_xml(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    document: &Rc<RefCell<Option<Document>>>,
    path: PathBuf,
) {
    let library = view.borrow().library.clone();
    let active = document
        .borrow()
        .as_ref()
        .is_some_and(|active| active.path() == path.as_path());
    let result = if active {
        let mut slot = document.borrow_mut();
        let Some(active) = slot.as_mut() else {
            return;
        };
        write_xml_export(active, &library)
    } else {
        let exported = if path.is_file() {
            Document::open(&path)
        } else {
            Document::create(&path, None)
        };
        match exported {
            Ok(mut exported) => write_xml_export(&mut exported, &library),
            Err(error) => Err(error),
        }
    };
    match result {
        Ok((applied, backup)) => {
            diagnostics::log(
                "library",
                &format!(
                    "exported {} ({} tracks, {} added, {} removed, backup {})",
                    path.display(),
                    applied.tracks,
                    applied.added,
                    applied.removed,
                    backup.display()
                ),
            );
            window.set_message(format!("Exported library XML to {}", path.display()).into());
        }
        Err(error) => {
            diagnostics::log("library", &format!("XML export failed: {error:#}"));
            window.set_message(format!("Could not export the library XML: {error:#}").into());
        }
    }
}

fn save_library(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    document: &Rc<RefCell<Option<Document>>>,
) -> bool {
    let slot = document.borrow();
    let fallback_database = slot
        .as_ref()
        .map(|document| shadow_library_path(document.path()));
    drop(slot);
    let Some(shadow_path) = active_library_database().or(fallback_database) else {
        return true;
    };
    let started = std::time::Instant::now();
    let library = view.borrow().library.clone();
    match eternal_db::library::LibraryStore::open(&shadow_path)
        .and_then(|mut store| store.import_library(&library).map(|_| ()))
    {
        Ok(()) => {
            diagnostics::log(
                "library",
                &format!(
                    "SQLite library saved in {} ms ({} tracks)",
                    started.elapsed().as_millis(),
                    library.tracks.len()
                ),
            );
            // XML is a secondary export. The command has already succeeded in
            // SQLite; an export failure is logged and must not roll it back.
            let mut slot = document.borrow_mut();
            if let Some(document) = slot.as_mut() {
                if shadow_library_path(document.path()) == shadow_path {
                    let export_started = std::time::Instant::now();
                    match write_xml_export(document, &library) {
                        Ok((_, backup)) => diagnostics::log(
                            "library",
                            &format!(
                                "XML export refreshed in {} ms ({})",
                                export_started.elapsed().as_millis(),
                                backup.display()
                            ),
                        ),
                        Err(error) => diagnostics::log(
                            "library",
                            &format!("SQLite saved; XML export failed: {error:#}"),
                        ),
                    }
                }
            }
            true
        }
        Err(error) => {
            diagnostics::log("library", &format!("SQLite write failed: {error:#}"));
            window.set_message(format!("Could not save to the SQLite library: {error:#}").into());
            false
        }
    }
}

/// A bulk delete always asks, even when a smaller delete was remembered.
const LARGE_DELETE_THRESHOLD: usize = 20;

/// Open the delete confirmation, on the non-destructive outcome.
/// Asking always starts from "keep the file", even if the operator once
/// remembered "recycle": the question is being asked because no answer applies
/// to this deletion, so a previous answer is not a default for it.
fn ask_to_delete(window: &AppWindow) {
    window.set_delete_count(window.get_selection_count().max(1));
    window.set_delete_kind(0);
    window.set_delete_remember(false);
    window.set_delete_open(true);
}

/// Delete the selected rows, from the library alone or from the library and the
/// Recycle Bin.
///
/// The two movements stay separate, as the core keeps them: removing a track is
/// bookkeeping, while moving its file is a deliberate act that is *verified*
/// afterwards. A file that is already gone is the intended end state, so its
/// stale library record is removed; any other recycle failure still stops the
/// delete rather than claiming a file went when it did not.
///
/// Selection is identity-based and plural. When the clicked row belongs to the
/// selected group, the whole group is used; otherwise the clicked row is.
/// A disc row's duration in seconds, so the time column compares as a
/// duration. As text, "10:05" would sort before "9:20".
fn disc_seconds(text: &str) -> Option<u32> {
    let (minutes, seconds) = text.split_once(':')?;
    Some(minutes.trim().parse::<u32>().ok()? * 60 + seconds.trim().parse::<u32>().ok()?)
}

/// Sorts the Audio CD page's rows on one column.
///
/// The disc's rows are strings exactly as the page lays them out, and cell
/// index equals column index, so the column that was clicked is the cell that
/// is compared. Sorting lives here rather than in the view because these rows
/// are not the library's.
fn sort_disc_rows(window: &AppWindow, column: i32, ascending: bool) {
    let rows = window.get_disc_rows();
    let mut cells: Vec<Vec<String>> = (0..rows.row_count())
        .filter_map(|index| rows.row_data(index))
        .map(|row| {
            (0..row.row_count())
                .filter_map(|cell| row.row_data(cell))
                .map(|value| value.to_string())
                .collect()
        })
        .collect();
    let column = column.max(0) as usize;
    sort_disc_cells(&mut cells, column, ascending);
    let rebuilt: Vec<ModelRc<SharedString>> = cells
        .into_iter()
        .map(|row| {
            Rc::new(VecModel::from(
                row.into_iter().map(SharedString::from).collect::<Vec<_>>(),
            ))
            .into()
        })
        .collect();
    window.set_disc_rows(Rc::new(VecModel::from(rebuilt)).into());
}

/// Sorts disc rows in place on one cell.
///
/// Separated from the window so it can be tested without a disc, a drive or a
/// window: the whole of the sorting rule is here.
fn sort_disc_cells(cells: &mut [Vec<String>], column: usize, ascending: bool) {
    cells.sort_by(|left, right| {
        let left = left.get(column).map(String::as_str).unwrap_or("");
        let right = right.get(column).map(String::as_str).unwrap_or("");
        let order = if column == 3 {
            // The time column, compared as a duration. As text, "10:05" sorts
            // before "9:20", which is the kind of wrong nobody can unsee.
            match (disc_seconds(left), disc_seconds(right)) {
                (Some(left), Some(right)) => left.cmp(&right),
                _ => left.cmp(right),
            }
        } else {
            left.to_lowercase().cmp(&right.to_lowercase())
        };
        if ascending {
            order
        } else {
            order.reverse()
        }
    });
}

/// Rebuild the panel's artwork list from the editor's pending entries.
///
fn delete_selection(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    player: &Rc<Player>,
    document: &Rc<RefCell<Option<Document>>>,
    remembered: &Rc<RefCell<state::AppState>>,
    recycle: bool,
) {
    delete_selection_inner(window, view, player, document, remembered, recycle, false);
}

fn delete_selection_inner(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    player: &Rc<Player>,
    document: &Rc<RefCell<Option<Document>>>,
    remembered: &Rc<RefCell<state::AppState>>,
    recycle: bool,
    deferred: bool,
) {
    let row = window.get_selected_row();
    let (ids, paths, name) = {
        let current = view.borrow();
        let ids = if current
            .row_keys()
            .get(row.max(0) as usize)
            .is_some_and(|key| current.selection.contains(*key))
        {
            current.selected_tracks()
        } else {
            current.track_at(row).into_iter().collect()
        };
        if ids.is_empty() {
            window.set_message("Select songs to delete.".into());
            return;
        }
        // Entries whose file is already gone are simply left out of the recycle
        // pass below; their library records still leave with this command. A
        // moved or unplugged file must not block removing the other entries.
        let paths: Vec<PathBuf> = ids
            .iter()
            .filter_map(|id| current.library.track(*id))
            .filter_map(|track| track.path.as_deref().and_then(media_import::source_path))
            .collect();
        let name = if ids.len() == 1 {
            current
                .library
                .track(ids[0])
                .map(|track| track.display_name().to_owned())
                .unwrap_or_default()
        } else {
            format!("{} songs", ids.len())
        };
        (ids, paths, name)
    };

    // A playing decoder keeps the source file open, so a recycle move would
    // fail before the old code ever reached its stop call. Stop first and give
    // the audio thread a moment to release the file without blocking the UI.
    let playing_removed = player
        .status()
        .current_track
        .is_some_and(|current| ids.contains(&current));
    if playing_removed {
        player.stop();
        if !deferred {
            let weak = window.as_weak();
            let view = view.clone();
            let player = player.clone();
            let document = document.clone();
            let remembered = remembered.clone();
            slint::Timer::single_shot(Duration::from_millis(350), move || {
                let Some(w) = weak.upgrade() else {
                    return;
                };
                delete_selection_inner(&w, &view, &player, &document, &remembered, recycle, true);
            });
            return;
        }
        // Deferred retry: proceed even if the file is still releasing; recycle
        // will fail safely and leave library entries intact if locked.
    }

    let mut recycled = 0usize;
    let mut already_missing = 0usize;
    if recycle {
        if paths.is_empty() {
            diagnostics::log("delete", "recycle refused: no local files to move");
            window.set_message("No selected song names a local file, so nothing was moved.".into());
            return;
        }
        let mut seen = HashSet::new();
        for path in &paths {
            if !seen.insert(path.clone()) {
                continue;
            }
            match eternal_windows::move_to_recycle_bin(path) {
                Ok(()) => {
                    recycled += 1;
                    diagnostics::log("delete", &format!("recycled {}", path.display()));
                }
                Err(eternal_windows::RecycleError::Missing) => {
                    already_missing += 1;
                    diagnostics::log(
                        "delete",
                        &format!("file already missing: {}", path.display()),
                    );
                }
                Err(error) => {
                    diagnostics::log(
                        "delete",
                        &format!("recycle failed for {}: {error}", path.display()),
                    );
                    window.set_message(
                        format!(
                            "Could not move {} to the Recycle Bin: {error}. No library entries were removed.",
                            path.display()
                        )
                        .into(),
                    );
                    return;
                }
            }
        }
    }

    let outcome = {
        let mut current = view.borrow_mut();
        let outcome = current.library.remove_tracks(&ids);
        if outcome.is_ok() {
            refresh_smart_playlists(&mut current.library);
            current.rebuild();
        }
        outcome
    };
    match outcome {
        Ok(()) => {
            // A session-only add list must not undo a deliberate removal on the
            // next launch. Drop the deleted paths before the library is saved.
            if !paths.is_empty() {
                let mut state = remembered.borrow_mut();
                let before = state.added_files.len();
                state
                    .added_files
                    .retain(|kept| !paths.iter().any(|removed| removed == kept));
                if state.added_files.len() != before {
                    state.save();
                }
            }
            refresh_sources(window, &view.borrow());
            refresh(window, &view.borrow());
            // Written before the message, so a failed save cannot be hidden
            // behind "Removed ...".
            if !save_library(window, view, document) {
                return;
            }
            let message = if recycle {
                if ids.len() == 1 {
                    if already_missing > 0 {
                        format!("\"{name}\" was already gone; removed from the library")
                    } else {
                        format!("Moved \"{name}\" to the Recycle Bin")
                    }
                } else if already_missing > 0 {
                    format!(
                        "Moved {recycled} files to the Recycle Bin; {already_missing} were already gone. Removed {} songs from the library.",
                        ids.len()
                    )
                } else {
                    format!(
                        "Moved {recycled} files to the Recycle Bin and removed {} songs from the library.",
                        ids.len()
                    )
                }
            } else {
                format!("Removed \"{name}\" from the library")
            };
            window.set_message(message.into());
            diagnostics::log(
                "delete",
                &format!(
                    "{} \"{name}\"",
                    if recycle {
                        if already_missing > 0 {
                            format!("recycled {recycled}, already missing {already_missing}; removed from the library")
                        } else {
                            format!("recycled {recycled}; removed from the library")
                        }
                    } else {
                        "removed from the library".to_owned()
                    }
                ),
            );
        }
        Err(error) => {
            diagnostics::log("delete", &format!("library removal failed: {error}"));
            window.set_message(error.into());
        }
    }
}

/// Present recovery for entries whose files cannot be reached.
fn show_missing_panel(window: &AppWindow, view: &LibraryView, ids: &[TrackId]) {
    let first = ids.first().and_then(|id| view.library.track(*id));
    let offline = ids
        .first()
        .is_some_and(|id| view.availability_of(*id) == availability::State::Offline);
    let detail = match first {
        Some(track) => {
            let path = track
                .path
                .as_deref()
                .and_then(media_import::source_path)
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "no recorded location".to_owned());
            format!(
                "\u{201c}{}\u{201d} is not at {}.\n\nThe library entry is kept. Choose the file or its moved folder, or remove the entry.",
                track.display_name(),
                path
            )
        }
        None => "The library entry is kept until you choose a file or remove it.".to_owned(),
    };
    window.set_missing_title(if offline {
        "Drive offline".into()
    } else if ids.len() == 1 {
        "File missing".into()
    } else {
        format!("{} files missing", ids.len()).into()
    });
    window.set_missing_detail(
        if offline {
            "The drive that holds these files is not available right now. Reconnect it and choose Check Again before relinking or removing anything."
                .into()
        } else {
            detail.into()
        },
    );
    window.set_missing_count(ids.len() as i32);
    // An offline volume is not evidence that the file was deleted, so removal
    // stays disabled until a check with the volume present says Gone.
    window.set_missing_can_remove(!offline);
    window.set_missing_open(true);
}

/// The selected entries whose files the checker currently cannot reach.
fn unavailable_ids(view: &LibraryView, ids: &[TrackId]) -> Vec<TrackId> {
    ids.iter()
        .copied()
        .filter(|id| view.availability_of(*id).is_unavailable())
        .collect()
}

fn file_key(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn relink_location(path: &std::path::Path) -> String {
    eternal_core::write::location_url(&path.to_string_lossy())
}

/// A single step back for a relink or a removal. The whole library is kept so
/// explicit playlist membership, which a track-only snapshot cannot restore,
/// comes back with the tracks. The revision recorded after the action makes
/// the snapshot stop being offered as soon as any later edit changes the
/// library, so Undo can never silently discard unrelated work.
type UndoState = (String, eternal_core::Library, u64);

fn remember_undo(
    undo: &Rc<RefCell<Option<UndoState>>>,
    label: &str,
    library: &eternal_core::Library,
    revision: u64,
) {
    *undo.borrow_mut() = Some((label.to_owned(), library.clone(), revision));
}

fn apply_relinks(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    checker: &Rc<RefCell<availability::Checker>>,
    undo: &Rc<RefCell<Option<UndoState>>>,
    document: &Rc<RefCell<Option<Document>>>,
    edits: Vec<eternal_core::TrackRelink>,
    label: String,
) -> bool {
    if edits.is_empty() {
        return false;
    }
    let snapshot = view.borrow().library.clone();
    let ids: Vec<TrackId> = edits.iter().map(|edit| edit.id).collect();
    let (failure, revision) = {
        let mut current = view.borrow_mut();
        match current.library.relink_tracks(&edits) {
            Ok(()) => {
                for id in &ids {
                    current.set_track_availability(*id, availability::State::Available);
                }
                current.rebuild();
                (None, current.library.revision)
            }
            Err(error) => (Some(error), 0),
        }
    };
    if let Some(error) = failure {
        window.set_message(format!("Could not relink the file: {error}").into());
        return false;
    }
    remember_undo(undo, &label, &snapshot, revision);
    refresh_sources(window, &view.borrow());
    refresh(window, &view.borrow());
    // Supersede any check that was already in flight, then confirm the new
    // locations off the UI thread.
    request_availability(&view.borrow(), &mut checker.borrow_mut());
    if save_library(window, view, document) {
        window.set_message(format!("{label}. Edit > Undo to go back.").into());
        true
    } else {
        false
    }
}

/// Point missing entries at the file(s) the operator chose.
fn locate_files(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    checker: &Rc<RefCell<availability::Checker>>,
    undo: &Rc<RefCell<Option<UndoState>>>,
    document: &Rc<RefCell<Option<Document>>>,
    ids: &[TrackId],
) {
    let targets = unavailable_ids(&view.borrow(), ids);
    if targets.is_empty() {
        window.set_message("That entry is not missing a file.".into());
        return;
    }
    let files = match picker::choose_library_files() {
        Ok(files) => files,
        Err(error) => {
            window.set_message(format!("Could not open the file picker: {error:#}").into());
            return;
        }
    };
    if files.is_empty() {
        return;
    }
    let prober = eternal_core::FfprobeBackend::discover().ok();
    let library = view.borrow().library.clone();
    let claimed: std::collections::HashSet<String> = library
        .tracks
        .values()
        .filter(|track| !targets.contains(&track.track_id))
        .filter_map(|track| {
            track
                .path
                .as_deref()
                .and_then(media_import::source_path)
                .map(|path| file_key(&path))
        })
        .collect();
    let mut edits = Vec::new();
    let mut used = std::collections::HashSet::<String>::new();
    let mut skipped = 0usize;
    for id in &targets {
        let Some(track) = library.track(*id) else {
            continue;
        };
        // Prefer the old file's own name: a curated title often differs from
        // the name the file had, and the operator is replacing that file.
        let old_stem = track
            .path
            .as_deref()
            .and_then(media_import::source_path)
            .and_then(|path| {
                path.file_stem()
                    .map(|value| value.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| track.name.clone().unwrap_or_default());
        let matches_old_name = |file: &&PathBuf| {
            file.file_stem()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case(&old_stem))
        };
        let chosen = if targets.len() == 1 {
            files
                .iter()
                .find(matches_old_name)
                .or_else(|| files.first())
        } else {
            files.iter().find(matches_old_name)
        };
        let Some(file) = chosen else {
            skipped += 1;
            continue;
        };
        let key = file_key(file);
        if claimed.contains(&key) || !used.insert(key) {
            skipped += 1;
            continue;
        }
        let Some(probed) = prober.as_ref().and_then(|prober| prober.probe(file).ok()) else {
            skipped += 1;
            continue;
        };
        // Bring the technical fields across without letting the file's own tags
        // replace curated titles, credits or ratings.
        let mut updated = track.clone();
        probed.merge_onto(&mut updated);
        edits.push(eternal_core::TrackRelink {
            id: *id,
            location: relink_location(file),
            size_bytes: std::fs::metadata(file).ok().map(|meta| meta.len()),
            duration_ms: updated.duration_ms,
            bit_rate_kbps: updated.bit_rate_kbps,
            sample_rate_hz: updated.sample_rate_hz,
            bit_depth: updated.bit_depth,
            channels: updated.channels,
            kind: updated.kind,
        });
    }
    if edits.is_empty() {
        window.set_message(
            "No chosen file matched this entry. Pick the file itself, or use Locate Folder for a moved folder."
                .into(),
        );
        return;
    }
    let label = if edits.len() == 1 {
        "Relinked 1 file".to_owned()
    } else {
        format!("Relinked {} files", edits.len())
    };
    let applied = apply_relinks(window, view, checker, undo, document, edits, label.clone());
    if applied && skipped > 0 {
        window.set_message(
            format!("{label}; {skipped} could not be matched. Edit > Undo to go back.").into(),
        );
    }
}

/// Find the moved folder for a batch of entries.
fn find_in_folder(root: &std::path::Path, name: &str, size: Option<u64>) -> Option<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    let mut matches: Vec<PathBuf> = Vec::new();
    let mut visited = 0usize;
    let mut exhausted = false;
    while let Some(directory) = stack.pop() {
        if exhausted {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 50_000 || matches.len() > 8 {
                exhausted = true;
                break;
            }
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                stack.push(path);
            } else if path
                .file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case(name))
            {
                matches.push(path);
            }
        }
    }
    if matches.len() == 1 {
        return matches.pop();
    }
    matches.into_iter().find(|path| {
        size.is_some_and(|size| std::fs::metadata(path).ok().map(|meta| meta.len()) == Some(size))
    })
}

/// Relink a batch that moved together. The file's own content is unchanged, so
/// the technical fields stay as they were and only the location is rewritten.
fn locate_folder(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    checker: &Rc<RefCell<availability::Checker>>,
    undo: &Rc<RefCell<Option<UndoState>>>,
    document: &Rc<RefCell<Option<Document>>>,
    ids: &[TrackId],
) {
    let targets = unavailable_ids(&view.borrow(), ids);
    if targets.is_empty() {
        window.set_message("Those entries are not missing files.".into());
        return;
    }
    let folder = match picker::choose_library_folder() {
        Ok(Some(folder)) => folder,
        Ok(None) => return,
        Err(error) => {
            window.set_message(format!("Could not open the folder picker: {error:#}").into());
            return;
        }
    };
    let library = view.borrow().library.clone();
    let old_paths: Vec<(TrackId, PathBuf)> = targets
        .iter()
        .filter_map(|id| {
            library.track(*id).and_then(|track| {
                track
                    .path
                    .as_deref()
                    .and_then(media_import::source_path)
                    .map(|path| (*id, path))
            })
        })
        .collect();
    let Some(common) = common_parent(
        &old_paths
            .iter()
            .map(|(_, path)| path.clone())
            .collect::<Vec<_>>(),
    ) else {
        window.set_message(
            "The missing files do not share a folder. Locate each file instead.".into(),
        );
        return;
    };
    let claimed: std::collections::HashSet<String> = library
        .tracks
        .values()
        .filter(|track| !targets.contains(&track.track_id))
        .filter_map(|track| {
            track
                .path
                .as_deref()
                .and_then(media_import::source_path)
                .map(|path| file_key(&path))
        })
        .collect();
    let mut edits = Vec::new();
    let mut used = std::collections::HashSet::<String>::new();
    let mut skipped = 0usize;
    for (id, old) in old_paths {
        let name = old
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        let relative = old
            .strip_prefix(&common)
            .unwrap_or_else(|_| std::path::Path::new(name));
        let mut candidate = folder.join(relative);
        if !candidate.is_file() {
            let size = library.track(id).and_then(|track| track.size_bytes);
            match find_in_folder(&folder, name, size) {
                Some(found) => candidate = found,
                None => {
                    skipped += 1;
                    continue;
                }
            }
        }
        let key = file_key(&candidate);
        if claimed.contains(&key) || !used.insert(key) || !candidate.is_file() {
            skipped += 1;
            continue;
        }
        edits.push(eternal_core::TrackRelink {
            id,
            location: relink_location(&candidate),
            size_bytes: std::fs::metadata(&candidate).ok().map(|meta| meta.len()),
            ..Default::default()
        });
    }
    if edits.is_empty() {
        window.set_message(
            "No files under that folder matched the missing entries. Nothing was changed.".into(),
        );
        return;
    }
    let label = if edits.len() == 1 {
        "Relinked 1 file".to_owned()
    } else {
        format!("Relinked {} files", edits.len())
    };
    let applied = apply_relinks(window, view, checker, undo, document, edits, label.clone());
    if applied && skipped > 0 {
        window.set_message(
            format!("{label}; {skipped} could not be found. Edit > Undo to go back.").into(),
        );
    }
}

fn common_parent(paths: &[PathBuf]) -> Option<PathBuf> {
    let mut parents = paths.iter().filter_map(|path| path.parent());
    let mut common = parents.next()?.to_path_buf();
    for parent in parents {
        while !parent.starts_with(&common) {
            if !common.pop() {
                return None;
            }
        }
    }
    Some(common)
}

/// Remove library entries whose files are gone. Their metadata is the only
/// thing left, so the decision is explicit and one step back is kept.
fn remove_missing_entries(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    undo: &Rc<RefCell<Option<UndoState>>>,
    document: &Rc<RefCell<Option<Document>>>,
    ids: &[TrackId],
) {
    let targets = unavailable_ids(&view.borrow(), ids);
    if targets.is_empty() {
        window.set_message("Those entries still have their files.".into());
        return;
    }
    let snapshot = view.borrow().library.clone();
    let (outcome, revision) = {
        let mut current = view.borrow_mut();
        let outcome = current.library.remove_tracks(&targets);
        if outcome.is_ok() {
            refresh_smart_playlists(&mut current.library);
            current.rebuild();
        }
        (outcome, current.library.revision)
    };
    match outcome {
        Ok(()) => {
            let label = if targets.len() == 1 {
                "Removed 1 missing entry".to_owned()
            } else {
                format!("Removed {} missing entries", targets.len())
            };
            remember_undo(undo, &label, &snapshot, revision);
            refresh_sources(window, &view.borrow());
            refresh(window, &view.borrow());
            if save_library(window, view, document) {
                window.set_message(format!("{label}. Edit > Undo to go back.").into());
            }
        }
        Err(error) => {
            diagnostics::log("missing", &format!("removal failed: {error}"));
            window.set_message(format!("Could not remove the missing entries: {error}").into());
        }
    }
}

/// Remove the selected rows from the open playlist without touching the
/// library or the media files. This is the Delete action in a playlist view.
fn remove_from_playlist(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    document: &Rc<RefCell<Option<Document>>>,
) {
    let (name, removed) = {
        let mut current = view.borrow_mut();
        let Some(id) = current.active_playlist_id() else {
            window.set_message("Open a playlist first.".into());
            return;
        };
        let Some(playlist) = current.library.playlists.get(&id) else {
            window.set_message("That playlist no longer exists.".into());
            return;
        };
        if !matches!(playlist.membership, Membership::Explicit(_)) {
            window.set_message("Smart playlists are read-only.".into());
            return;
        }
        let name = playlist.name.clone();
        let removed = current.remove_selected_from_playlist();
        (name, removed)
    };
    if removed == 0 {
        window.set_message("Select songs to remove from the playlist.".into());
        return;
    }
    if !save_library(window, view, document) {
        return;
    }
    refresh(window, &view.borrow());
    window.set_message(
        format!(
            "Removed {removed} song{} from \u{201c}{name}\u{201d}.",
            if removed == 1 { "" } else { "s" }
        )
        .into(),
    );
}

fn move_playlist_selection(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    document: &Rc<RefCell<Option<Document>>>,
    direction: i32,
) {
    let (name, moved) = {
        let mut current = view.borrow_mut();
        let Some(playlist_id) = current.active_playlist_id() else {
            window.set_message("Open a playlist first.".into());
            return;
        };
        let name = current
            .library
            .playlists
            .get(&playlist_id)
            .map(|playlist| playlist.name.clone())
            .unwrap_or_else(|| "playlist".to_owned());
        (name, current.move_selected_in_playlist(direction))
    };
    if !moved {
        window.set_message("Select one song at the edge of the playlist to move.".into());
        return;
    }
    if !save_library(window, view, document) {
        return;
    }
    refresh(window, &view.borrow());
    window.set_message(
        format!(
            "Moved the selected song {} in \u{201c}{name}\u{201d}.",
            if direction < 0 { "up" } else { "down" }
        )
        .into(),
    );
}

/// Set the interface family.
/// The chosen family is used for everything - music data, headings, the view
/// title and the menu bar - with the weights providing the hierarchy, so no
/// theme mixes two families. The display face therefore follows the same
/// choice rather than being a second family.
fn apply_font(window: &AppWindow, choice: &str) {
    let options: Vec<SharedString> = FONT_CHOICES
        .iter()
        .map(|(_, label)| (*label).into())
        .collect();
    window.set_font_options(Rc::new(VecModel::from(options)).into());
    let index = FONT_CHOICES
        .iter()
        .position(|(id, _)| *id == choice)
        .or_else(|| FONT_CHOICES.iter().position(|(id, _)| *id == DEFAULT_FONT))
        .unwrap_or(0);
    let family = FONT_CHOICES
        .get(index)
        .map(|(_, family)| *family)
        .unwrap_or("Instrument Sans");
    window.set_interface_font(family.into());
    window.set_display_font(family.into());
    window.set_font_selected(index as i32);
}

/// Apply a stable appearance identifier. The window forwards it to `Tokens`,
/// where every semantic colour and the stock-widget scheme are bound.
fn apply_theme(window: &AppWindow, choice: &str) {
    let catalog = theme::catalog();
    let labels: Vec<SharedString> = catalog
        .iter()
        .map(|theme| theme.label.as_str().into())
        .collect();
    window.set_theme_options(Rc::new(VecModel::from(labels)).into());
    let id = theme::normalize(choice);
    window.set_theme_choice(id.into());
    window.set_theme_selected(catalog.iter().position(|theme| theme.id == id).unwrap_or(0) as i32);
    if let Some(spec) = theme::spec(id) {
        window.set_theme_dark(spec.dark);
        window.set_theme_colors(Rc::new(VecModel::from(theme::colors(spec))).into());
    }
    apply_window_icon(window);
}

/// Recolour the transparent window/taskbar mark with the active theme's accent.
/// The executable's embedded file icon and Android launcher resources cannot be
/// changed at runtime; those remain static package assets.
fn apply_window_icon(window: &AppWindow) {
    const MARK: &[u8] = include_bytes!("../../../assets/branding/marks/eternal-256.png");
    let Ok(decoded) = image::load_from_memory(MARK) else {
        return;
    };
    let source = decoded.to_rgba8();
    let (width, height) = source.dimensions();
    let mut tones = [
        window.get_theme_accent(),
        window.get_theme_ink(),
        window.get_theme_canvas(),
    ];
    tones.sort_by(|left, right| {
        color_luminance(*left)
            .partial_cmp(&color_luminance(*right))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let dark = tones[0];
    let mid = tones[1];
    let light = tones[2];
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(width, height);
    for (target, pixel) in pixels.make_mut_slice().iter_mut().zip(source.pixels()) {
        let alpha = pixel[3];
        if alpha == 0 {
            *target = slint::Rgba8Pixel {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            };
            continue;
        }
        let luminance = (0.2126 * f32::from(pixel[0])
            + 0.7152 * f32::from(pixel[1])
            + 0.0722 * f32::from(pixel[2]))
            / 255.0;
        let tone = if luminance < 0.2 {
            dark
        } else if luminance > 0.8 {
            light
        } else {
            mid
        };
        *target = slint::Rgba8Pixel {
            r: tone.red(),
            g: tone.green(),
            b: tone.blue(),
            a: alpha,
        };
    }
    window.set_window_icon(slint::Image::from_rgba8(pixels));
}

fn color_luminance(color: slint::Color) -> f32 {
    0.2126 * (f32::from(color.red()) / 255.0)
        + 0.7152 * (f32::from(color.green()) / 255.0)
        + 0.0722 * (f32::from(color.blue()) / 255.0)
}

/// The active theme's accent, read back from Slint so the host does not keep a
/// second copy of the palette.
fn theme_accent_rgb(window: &AppWindow) -> (u8, u8, u8) {
    let color = window.get_theme_accent();
    (color.red(), color.green(), color.blue())
}

/// Tint the stock-widget context with the active theme's accent.
fn set_theme_accent(window: &AppWindow) {
    set_accent_color(theme_accent_rgb(window));
}

/// Set the accent colour the stock widgets are tinted with.
///
/// The Fluent widget styles read the accent from the Slint context, which the
/// windowing backend fills with the platform's system accent colour. Writing
/// the context property changes the tint the widgets use without touching the
/// widget's own geometry or behaviour.
fn set_accent_color(rgb: (u8, u8, u8)) {
    let (r, g, b) = rgb;
    let color = i_slint_core::graphics::Color::from_rgb_u8(r, g, b);
    // The context is the one the backend wrote the system accent into, and the
    // one the widget styles read. The factory is only used when no platform
    // exists yet, which is not the case once a window has been created.
    let _ = i_slint_core::context::with_global_context(
        || Err(i_slint_core::api::PlatformError::NoPlatform),
        |context| context.set_accent_color(color),
    );
}
fn fresh_release_preview(library: &eternal_core::Library, months: u32) -> String {
    let criteria = eternal_core::fresh_releases_criteria(months);
    let count = criteria.evaluate(library).map(|ids| ids.len()).unwrap_or(0);
    format!(
        "Preview: {count} song{} currently match the last {months} month{}.",
        if count == 1 { "" } else { "s" },
        if months == 1 { "" } else { "s" }
    )
}

/// The text comparison supplied to smart-playlist refresh on this host.
///
/// Windows keeps the recovered legacy locale comparison. Non-Windows builds
/// have no such adapter yet, so they use the portable deterministic fallback
/// and let unsupported rules retain their cached membership with a reason
/// (see docs/linux-desktop.md, issue #280). This is not a claim of legacy
/// collation parity on Linux.
#[cfg(windows)]
fn library_text_comparator() -> eternal_windows::Itunes11TextComparator {
    eternal_windows::Itunes11TextComparator::default()
}

#[cfg(not(windows))]
fn library_text_comparator() -> eternal_core::collation::ProvisionalTextComparator {
    eternal_core::collation::ProvisionalTextComparator
}

/// Refresh the smart playlists of a library, and report the ones whose rule
/// this build does not support.
///
/// The comparison is the one recovered from the original for this platform,
/// not the provisional default the core carries. A playlist whose rule this
/// build cannot evaluate keeps the membership the file cached, and the reason
/// is written out.
fn refresh_smart_playlists(library: &mut eternal_core::Library) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default();
    let retained = eternal_core::smart::refresh_smart_playlists_at_with_comparator(
        library,
        now,
        &library_text_comparator(),
    );
    for (playlist, reason) in retained {
        eprintln!(
            "eternal: {} keeps its cached membership: {reason}",
            library
                .playlists
                .get(&playlist)
                .map(|p| p.name.as_str())
                .unwrap_or("<unknown>")
        );
    }
}

fn publish_sync_devices(
    window: &AppWindow,
    devices: Vec<eternal_sync::PairedDevice>,
    downloads: &std::collections::HashMap<String, eternal_sync::DeviceDownloadSummary>,
) {
    let mut grouped = std::collections::BTreeMap::<String, i32>::new();
    for device in devices {
        *grouped.entry(device.name).or_default() += 1;
    }
    let devices: Vec<SyncDevice> = grouped
        .into_iter()
        .map(|(name, pairings)| {
            let usage = downloads.get(&name).copied().unwrap_or_default();
            SyncDevice {
                id: name.clone().into(),
                name: name.into(),
                pairings,
                downloads: usage.downloads.min(i32::MAX as usize) as i32,
                subscriptions: usage.subscriptions.min(i32::MAX as usize) as i32,
            }
        })
        .collect();
    window.set_sync_devices(Rc::new(VecModel::from(devices)).into());
}

fn publish_sync_playback(window: &AppWindow, sessions: Vec<eternal_sync::LivePlaybackSession>) {
    let items: Vec<SyncPlayback> = sessions
        .into_iter()
        .map(|session| SyncPlayback {
            device: session.device_name.into(),
            title: session.title.into(),
            artist: session.artist.into(),
            state: if session.state == "paused" {
                "Paused".into()
            } else {
                "Playing".into()
            },
        })
        .collect();
    window.set_sync_playback(Rc::new(VecModel::from(items)).into());
}

fn sync_lan_enabled(remembered: &Rc<RefCell<state::AppState>>) -> bool {
    remembered.borrow().sync_lan.unwrap_or(false)
}

/// Write the host's bounded network records somewhere the operator can attach to
/// a report. The records are already stripped of query strings and credentials by
/// the sync layer; this function only chooses the destination and serialization.
fn export_sync_diagnostics(records: &[eternal_sync::NetworkDiagnostic]) -> Result<PathBuf, String> {
    let root =
        state::config_root().ok_or_else(|| "No configuration directory is available".to_owned())?;
    let directory = root.join("Eternal");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    let path = directory.join(format!("network-diagnostics-{stamp}.json"));
    let body = serde_json::to_string_pretty(records)
        .map_err(|error| format!("Could not encode diagnostics: {error}"))?;
    std::fs::write(&path, body)
        .map_err(|error| format!("Could not write {}: {error}", path.display()))?;
    Ok(path)
}

/// Reflect the embedded sync server into the desktop's network panel.
///
/// Saved configuration and active listener status are separate. In particular,
/// a saved LAN preference never paints a LAN address or "Listening" status if
/// the LAN socket is not actually bound.
fn publish_sync(
    window: &AppWindow,
    sync: &Rc<RefCell<Option<SyncServer>>>,
    error: Option<String>,
    lan_enabled: bool,
) {
    let running = sync.borrow().is_some();
    window.set_sync_running(running);
    window.set_sync_lan_enabled(lan_enabled);
    window.set_sync_error(error.is_some());

    if let Some(server) = sync.borrow().as_ref() {
        let addresses = server.addresses();
        let lan_address = addresses
            .iter()
            .find(|address| {
                !address.ip().is_loopback()
                    && !address.ip().is_unspecified()
                    && !is_tailnet_ipv4(address.ip())
            })
            .copied();
        let tailscale_address = addresses
            .iter()
            .find(|address| is_tailnet_ipv4(address.ip()))
            .copied();
        let current_lan = local_ipv4().map(std::net::IpAddr::V4);
        let current_tailscale = tailscale_ipv4().map(std::net::IpAddr::V4);
        let lan_active = lan_address.is_some_and(|address| current_lan == Some(address.ip()));
        let tailscale_active =
            tailscale_address.is_some_and(|address| current_tailscale == Some(address.ip()));
        let lan_failure = server
            .listener_failures()
            .iter()
            .find(|failure| {
                failure
                    .bind
                    .parse::<std::net::IpAddr>()
                    .map(|address| !is_tailnet_ipv4(address))
                    .unwrap_or(true)
            })
            .map(|failure| failure.reason.as_str());

        window.set_sync_lan_active(lan_active);
        window.set_sync_lan_status(
            if lan_address.is_none() && !lan_enabled {
                "Off"
            } else if lan_active {
                "Listening"
            } else {
                "Unavailable"
            }
            .into(),
        );
        window.set_sync_tailscale_status(
            if tailscale_active {
                "Listening"
            } else {
                "Unavailable"
            }
            .into(),
        );
        window.set_sync_address(if lan_active {
            lan_address
                .map(|address| format!("https://{address}"))
                .unwrap_or_default()
                .into()
        } else {
            "".into()
        });
        window.set_sync_tailscale_address(if tailscale_active {
            tailscale_address
                .map(|address| format!("https://{address}"))
                .unwrap_or_default()
                .into()
        } else {
            "".into()
        });
        window.set_sync_tls_fingerprint(
            server
                .tls_fingerprint()
                .unwrap_or_default()
                .to_owned()
                .into(),
        );

        let message = if let Some(error) = error.as_ref() {
            error.clone()
        } else if lan_enabled && !lan_active {
            match (current_lan, lan_failure) {
                (None, _) => {
                    "LAN sharing is enabled, but no local network address is available. Tailscale can continue independently.".to_owned()
                }
                (_, Some(reason)) => format!("LAN sharing is enabled, but its listener could not start: {reason}"),
                _ => "LAN sharing is enabled, but no LAN listener is active. Restart sharing after the network is available.".to_owned(),
            }
        } else if lan_active && tailscale_active {
            "Sharing is active on LAN and Tailscale. Every route uses encrypted HTTPS; compare the certificate fingerprint on the phone.".to_owned()
        } else if lan_active && tailscale_address.is_some() {
            "LAN sharing continues, but Tailscale is unavailable. Restart sharing after Tailscale returns if its address changed.".to_owned()
        } else if lan_active {
            "Sharing is active on LAN over encrypted HTTPS. Compare the certificate fingerprint on the phone.".to_owned()
        } else if tailscale_active {
            "Sharing is active on Tailscale only (encrypted HTTPS).".to_owned()
        } else if addresses.iter().all(|address| address.ip().is_loopback()) {
            "Sharing is available on this computer only. Enable LAN sharing or start Tailscale."
                .to_owned()
        } else {
            "Sharing is active, but no reachable route is currently available.".to_owned()
        };
        window.set_sync_error(error.is_some() || (lan_enabled && !lan_active));
        window.set_sync_message(message.into());
        window.set_sync_code(server.pairing_code().into());
        let seconds = server.pairing_code_seconds();
        window.set_sync_code_expiry(
            if seconds == 0 {
                "Expired - open Refresh for a new code".to_owned()
            } else {
                format!("Expires in {}:{:02}", seconds / 60, seconds % 60)
            }
            .into(),
        );
        let lockout = server.pairing_lockout_seconds();
        window.set_sync_pair_lockout(
            if lockout == 0 {
                String::new()
            } else {
                format!("Too many attempts. Wait {lockout}s before pairing again.")
            }
            .into(),
        );
        publish_sync_devices(window, server.devices(), &server.device_downloads());
        publish_sync_playback(window, server.live_playback_sessions());
    } else {
        window.set_sync_lan_active(false);
        window.set_sync_lan_status(
            if lan_enabled && error.is_some() {
                "Unavailable"
            } else {
                "Off"
            }
            .into(),
        );
        window.set_sync_tailscale_status("Off".into());
        window.set_sync_address("".into());
        window.set_sync_tailscale_address("".into());
        window.set_sync_tls_fingerprint("".into());
        window.set_sync_code("".into());
        window.set_sync_code_expiry("".into());
        window.set_sync_pair_lockout("".into());
        publish_sync_devices(
            window,
            SyncServer::saved_devices(),
            &SyncServer::saved_device_downloads(),
        );
        publish_sync_playback(window, Vec::new());
        window.set_sync_message(
            error
                .unwrap_or_else(|| "Mobile sync is off.".to_owned())
                .into(),
        );
    }
}

#[derive(Deserialize)]
struct ArtistCreditCache {
    version: u32,
    #[serde(default)]
    entries: HashMap<String, ArtistCredits>,
    #[serde(default)]
    overrides: HashMap<String, ArtistCredits>,
}

fn artist_credits_path() -> Option<PathBuf> {
    state::config_root().map(|root| root.join("Eternal").join("artist-credits.json"))
}

/// Read the separate, versioned resolver cache. It never modifies the library
/// or the audio files; a missing or old cache simply leaves local parsing in
/// place. Explicit user overrides win over resolver entries.
fn artist_credit_overrides() -> HashMap<String, ArtistCredits> {
    let Some(path) = artist_credits_path() else {
        return HashMap::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(cache) = serde_json::from_str::<ArtistCreditCache>(&text) else {
        return HashMap::new();
    };
    if cache.version != 1 {
        return HashMap::new();
    }
    let mut merged = cache.entries;
    merged.extend(cache.overrides);
    merged
}

fn credit_enrich_tracks(view: &LibraryView) -> Vec<credit_enrich::Track> {
    view.library
        .tracks
        .values()
        .filter_map(|track| {
            let raw_artist = track.artist.clone().unwrap_or_default();
            let album = track.album.clone().unwrap_or_default();
            if raw_artist.trim().is_empty() || album.trim().is_empty() {
                return None;
            }
            Some(credit_enrich::Track {
                id: track.track_id,
                raw_artist,
                title: track.display_name().to_owned(),
                album,
                album_artist: track.album_artist.clone().unwrap_or_default(),
                track_number: track.track_number,
                duration_ms: track.duration_ms,
                date_added: track.date_added.clone(),
            })
        })
        .collect()
}

fn sync_catalog_cache_path() -> Option<PathBuf> {
    state::config_root().map(|root| root.join("Eternal").join("sync-catalog-cache.json"))
}

fn credits_cache_path() -> Option<PathBuf> {
    state::config_root().map(|root| root.join("Eternal").join("musicbrainz-credits.json"))
}

/// A cached MusicBrainz credit lookup already carries the release date for the
/// catalog track it was requested for. Index the complete dates by catalog id.
fn known_musicbrainz_release_dates() -> HashMap<String, String> {
    let Some(path) = credits_cache_path() else {
        return HashMap::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return HashMap::new();
    };
    let Some(entries) = value.get("entries").and_then(serde_json::Value::as_object) else {
        return HashMap::new();
    };
    let mut dates = HashMap::new();
    for (key, entry) in entries {
        let Some(id) = key.split('\u{1f}').next() else {
            continue;
        };
        let Some(date) = entry
            .get("release_date")
            .and_then(serde_json::Value::as_str)
            .and_then(eternal_core::freshness::normalize_release_date)
        else {
            continue;
        };
        if eternal_core::freshness::is_full_release_date(&date) {
            dates.insert(id.to_owned(), date);
        }
    }
    dates
}

fn library_track_catalog_ids(track: &eternal_core::model::Track) -> Vec<String> {
    let mut ids = Vec::new();
    if let Some(persistent) = track.persistent_id {
        ids.push(format!("{:016x}", persistent.0));
    }
    if let Some(path) = track
        .path
        .as_deref()
        .and_then(crate::media_import::source_path)
    {
        let direct = format!("{:016x}", eternal_core::scan::stable_path_id(&path));
        if !ids.contains(&direct) {
            ids.push(direct);
        }
        #[cfg(windows)]
        {
            let normalized = PathBuf::from(path.to_string_lossy().replace('/', "\\"));
            let alternate = format!("{:016x}", eternal_core::scan::stable_path_id(&normalized));
            if !ids.contains(&alternate) {
                ids.push(alternate);
            }
        }
    }
    ids
}

/// Fill missing/partial release dates from an existing MusicBrainz cache.
/// Returns the number of tracks improved.
fn apply_known_release_dates(
    library: &mut eternal_core::Library,
    dates: &HashMap<String, String>,
) -> usize {
    let mut filled = 0;
    for track in library.tracks.values_mut() {
        let Some(date) = library_track_catalog_ids(track)
            .into_iter()
            .find_map(|id| dates.get(&id).cloned())
        else {
            continue;
        };
        if track
            .release_date
            .as_deref()
            .is_none_or(|current| current.len() < date.len())
        {
            track.release_date = Some(date);
            filled += 1;
        }
    }
    if filled > 0 {
        library.revision = library.revision.saturating_add(1);
    }
    filled
}

/// Tracks whose release date is still unknown and whose year is recent enough
/// to enter a three-month freshness window. Older albums never need a probe for
/// Fresh Releases.
fn release_date_backfill_candidates(library: &eternal_core::Library) -> Vec<(TrackId, PathBuf)> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default();
    // A conservative year bound with one year of slack for January windows.
    let current_year = 1970i32.saturating_add((now / 31_557_600) as i32);
    library
        .tracks
        .values()
        .filter_map(|track| {
            if track.release_date.is_some() {
                return None;
            }
            if track
                .year
                .is_some_and(|year| year < current_year.saturating_sub(1))
            {
                return None;
            }
            let path = track
                .path
                .as_deref()
                .and_then(crate::media_import::source_path)?;
            path.is_file().then_some((track.track_id, path))
        })
        .collect()
}

fn spawn_release_date_backfill(
    candidates: Vec<(TrackId, PathBuf)>,
    stop: Arc<AtomicBool>,
    sender: mpsc::Sender<Vec<(TrackId, String)>>,
) {
    std::thread::spawn(move || {
        let Ok(backend) = eternal_core::FfprobeBackend::discover() else {
            let _ = sender.send(Vec::new());
            return;
        };
        let mut updates = Vec::new();
        for (id, path) in candidates {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            if let Ok(audio) = backend.probe(&path) {
                if let Some(date) = audio.release_date {
                    updates.push((id, date));
                }
            }
        }
        let _ = sender.send(updates);
    });
}

#[derive(Clone)]
struct AlbumReleaseGroup {
    key: String,
    artist: String,
    album: String,
    track_ids: Vec<TrackId>,
    tracks: Vec<eternal_sync::AlbumCreditTrack>,
}

fn album_release_date_cache_path() -> Option<PathBuf> {
    state::config_root().map(|root| root.join("Eternal").join("album-release-dates.json"))
}

fn album_release_group_key(artist: &str, album: &str) -> String {
    format!(
        "{}\u{1f}{}",
        artist.trim().to_lowercase(),
        album.trim().to_lowercase()
    )
}

fn load_album_release_date_cache() -> HashMap<String, Option<String>> {
    let Some(path) = album_release_date_cache_path() else {
        return HashMap::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return HashMap::new();
    };
    let Some(entries) = value.get("entries").and_then(serde_json::Value::as_object) else {
        return HashMap::new();
    };
    let mut cache = HashMap::new();
    for (key, entry) in entries {
        if entry.is_null() {
            cache.insert(key.clone(), None);
            continue;
        }
        if let Some(date) = entry
            .as_str()
            .and_then(eternal_core::freshness::normalize_release_date)
            .filter(|date| eternal_core::freshness::is_full_release_date(date))
        {
            cache.insert(key.clone(), Some(date));
        }
    }
    cache
}

fn save_album_release_date_cache(path: Option<&Path>, cache: &HashMap<String, Option<String>>) {
    let Some(path) = path else { return };
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec_pretty(&serde_json::json!({
        "version": 1,
        "entries": cache,
    })) else {
        return;
    };
    let temporary = path.with_extension("json.tmp");
    if std::fs::write(&temporary, bytes).is_ok() {
        let _ = std::fs::rename(&temporary, path);
    }
}

fn collect_album_release_groups(
    library: &eternal_core::Library,
) -> HashMap<String, AlbumReleaseGroup> {
    let mut groups: HashMap<String, AlbumReleaseGroup> = HashMap::new();
    for track in library.tracks.values() {
        let album = track.album.as_deref().unwrap_or("").trim();
        let raw_artist = track.artist.as_deref().unwrap_or("").trim();
        let album_artist = track.album_artist.as_deref().unwrap_or("").trim();
        let artist = if album_artist.is_empty() {
            raw_artist
        } else {
            album_artist
        };
        if album.is_empty() || artist.is_empty() || raw_artist.is_empty() {
            continue;
        }
        let key = album_release_group_key(artist, album);
        let group = groups
            .entry(key.clone())
            .or_insert_with(|| AlbumReleaseGroup {
                key,
                artist: artist.to_owned(),
                album: album.to_owned(),
                track_ids: Vec::new(),
                tracks: Vec::new(),
            });
        group.track_ids.push(track.track_id);
        group.tracks.push(eternal_sync::AlbumCreditTrack {
            raw_artist: raw_artist.to_owned(),
            title: track.display_name().to_owned(),
            track_number: track.track_number,
            duration_ms: track.duration_ms,
        });
    }
    groups
}

/// Apply known full album release dates to every track in the group. A full
/// date already present on one track also fills partial/missing siblings.
fn apply_album_release_dates(
    library: &mut eternal_core::Library,
    cache: &HashMap<String, Option<String>>,
) -> usize {
    let groups = collect_album_release_groups(library);
    let mut filled = 0;
    for (key, group) in groups {
        let existing_full = group
            .track_ids
            .iter()
            .filter_map(|id| {
                library
                    .tracks
                    .get(id)
                    .and_then(|track| track.release_date.as_deref())
                    .filter(|date| eternal_core::freshness::is_full_release_date(date))
                    .map(str::to_owned)
            })
            .max();
        let date = existing_full.or_else(|| {
            cache
                .get(&key)
                .and_then(|entry| entry.clone())
                .filter(|date| eternal_core::freshness::is_full_release_date(date))
        });
        let Some(date) = date else { continue };
        for id in group.track_ids {
            if let Some(track) = library.tracks.get_mut(&id) {
                if track
                    .release_date
                    .as_deref()
                    .is_none_or(|current| current.len() < date.len())
                {
                    track.release_date = Some(date.clone());
                    filled += 1;
                }
            }
        }
    }
    if filled > 0 {
        library.revision = library.revision.saturating_add(1);
    }
    filled
}

fn pending_album_release_groups(
    library: &eternal_core::Library,
    cache: &HashMap<String, Option<String>>,
) -> Vec<AlbumReleaseGroup> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default();
    let current_year = 1970i32.saturating_add((now / 31_557_600) as i32);
    collect_album_release_groups(library)
        .into_values()
        .filter(|group| {
            if cache.contains_key(&group.key) {
                return false;
            }
            let mut has_full = false;
            let mut recent = false;
            for id in &group.track_ids {
                let Some(track) = library.tracks.get(id) else {
                    continue;
                };
                if track
                    .release_date
                    .as_deref()
                    .is_some_and(eternal_core::freshness::is_full_release_date)
                {
                    has_full = true;
                }
                if track
                    .year
                    .is_none_or(|year| year >= current_year.saturating_sub(1))
                {
                    recent = true;
                }
            }
            !has_full && recent
        })
        .collect()
}

fn spawn_album_release_date_enrichment(
    groups: Vec<AlbumReleaseGroup>,
    mut cache: HashMap<String, Option<String>>,
    cache_path: Option<PathBuf>,
    stop: Arc<AtomicBool>,
    sender: mpsc::Sender<Vec<(Vec<TrackId>, String)>>,
) {
    std::thread::spawn(move || {
        let mut updates = Vec::new();
        for group in groups {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            match eternal_sync::resolve_album_release_date(
                &group.artist,
                &group.album,
                &group.tracks,
            ) {
                Ok(Some(date)) if eternal_core::freshness::is_full_release_date(&date) => {
                    crate::diagnostics::log(
                        "metadata",
                        &format!(
                            "MusicBrainz release date {} - {} = {date}",
                            group.artist, group.album
                        ),
                    );
                    cache.insert(group.key, Some(date.clone()));
                    updates.push((group.track_ids, date));
                    save_album_release_date_cache(cache_path.as_deref(), &cache);
                }
                Ok(_) => {
                    cache.insert(group.key, None);
                    save_album_release_date_cache(cache_path.as_deref(), &cache);
                }
                Err(error) => {
                    crate::diagnostics::log(
                        "metadata",
                        &format!(
                            "MusicBrainz release-date lookup stopped for {} - {}: {error}",
                            group.artist, group.album
                        ),
                    );
                    break;
                }
            }
        }
        let _ = sender.send(updates);
    });
}

fn load_sync_catalog_cache() -> SyncCatalogCache {
    let Some(path) = sync_catalog_cache_path() else {
        return SyncCatalogCache::default();
    };
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SyncCatalogCache>(&bytes).ok())
        .filter(|cache| cache.version == 1)
        .unwrap_or_default()
}

fn save_sync_catalog_cache(cache: &SyncCatalogCache) {
    let Some(path) = sync_catalog_cache_path() else {
        return;
    };
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let temporary = path.with_extension("json.tmp");
    if serde_json::to_vec(cache)
        .ok()
        .and_then(|bytes| std::fs::write(&temporary, bytes).ok())
        .is_some()
    {
        let _ = std::fs::rename(temporary, path);
    }
}

fn build_sync_catalog_for_library(
    library: &eternal_core::Library,
    name: &str,
) -> Result<SyncLibrary, String> {
    let catalog_started = std::time::Instant::now();
    let mut cache = load_sync_catalog_cache();
    let mut catalog = SyncLibrary::from_library_with_cache(library, name, &mut cache);
    save_sync_catalog_cache(&cache);
    let library_tracks = library.tracks.len();
    diagnostics::log(
        "sync",
        &format!(
            "catalog rebuilt in {} ms for {library_tracks} track(s)",
            catalog_started.elapsed().as_millis()
        ),
    );
    catalog.apply_artist_credit_overrides(&artist_credit_overrides());
    catalog.apply_album_artwork(|track| {
        album_artwork::primary(&album_artwork::AlbumRef::new(
            &track.album,
            &track.album_artist,
        ))
    });
    catalog.seed_artwork_revision_with_extra(artist_portraits::shared_local_portrait_revision());
    if catalog.track_count() == 0 {
        diagnostics::log(
            "sync",
            "catalog has no playable files; keeping the host online with an empty catalog",
        );
    }
    Ok(catalog)
}

fn build_sync_catalog(view: &LibraryView, name: &str) -> Result<SyncLibrary, String> {
    build_sync_catalog_for_library(&view.library, name)
}

fn install_sync_catalog(
    sync: &Rc<RefCell<Option<SyncServer>>>,
    catalog: SyncLibrary,
    play_events: &Arc<Mutex<Vec<PlayEvent>>>,
    lan_enabled: bool,
) -> Result<(), String> {
    // Tailscale remains the default encrypted path. LAN is an explicit opt-in
    // because it carries bearer tokens and media in cleartext until secure LAN
    // transport exists. Both listeners can be active at once.
    let binds = sync_binds(lan_enabled);
    let identity = state::host_id();
    let route_key = state::route_key();
    diagnostics::log(
        "sync",
        &format!(
            "install catalog requested binds={binds:?} existing={}",
            sync.borrow().is_some()
        ),
    );
    if let Some(server) = sync.borrow().as_ref() {
        diagnostics::log("sync", "updating existing host catalog");
        if let Some(path) = credits_cache_path() {
            server.set_credits_cache_path(path);
        }
        server.set_identity(identity, route_key.clone());
        server.replace_library(catalog);
        server.set_artist_profiles(lastfm::shared());
        server.set_recent_listening_source(Arc::new(listening::RecentListeningCountsSource));
        if let Some(dir) = std::env::var_os("APPDATA") {
            server.set_artist_relations_json(
                std::path::PathBuf::from(dir)
                    .join("Eternal")
                    .join("artist-relations.json"),
            );
        }
        server.set_artist_portraits(artist_portraits::shared_audio_db_first());
        server.set_artist_portrait_writer(artist_portraits::shared_local_portrait_writer());
        server.set_artist_backdrops(artist_portraits::shared_backdrops());
        server.set_play_recorder(Arc::new(SyncPlayQueue(play_events.clone())));
        server.set_playback_session_recorder(Arc::new(SyncPlaybackSessionQueue(
            playback_session_events().clone(),
        )));
        server.set_rating_writer(Arc::new(SyncRatingQueue(rating_events().clone())));
        server.set_playlist_writer(Arc::new(SyncPlaylistQueue(playlist_events().clone())));
        return Ok(());
    }
    diagnostics::log(
        "sync",
        &format!("starting host binds={binds:?} port=47831 lan={lan_enabled}"),
    );
    let server = SyncServer::start_many(&binds, 47831, catalog, None)
        .map_err(|error| {
            let message = if error.chain().any(|cause| cause.downcast_ref::<std::io::Error>().is_some_and(|error| error.kind() == std::io::ErrorKind::AddrInUse)) {
                "Could not start sharing: port 47831 is already in use. Another Eternal host or program is still listening. Stop that host before trying again.".to_owned()
            } else { format!("Could not start sharing: {error:#}") };
            diagnostics::log("sync", &format!("host start failed: {message}"));
            message
        })?;
    if let Some(path) = credits_cache_path() {
        server.set_credits_cache_path(path);
    }
    server.set_identity(identity, route_key);
    server.set_artist_profiles(lastfm::shared());
    server.set_recent_listening_source(Arc::new(listening::RecentListeningCountsSource));
    if let Some(dir) = std::env::var_os("APPDATA") {
        server.set_artist_relations_json(
            std::path::PathBuf::from(dir)
                .join("Eternal")
                .join("artist-relations.json"),
        );
    }
    server.set_artist_portraits(artist_portraits::shared_audio_db_first());
    server.set_artist_portrait_writer(artist_portraits::shared_local_portrait_writer());
    server.set_artist_backdrops(artist_portraits::shared_backdrops());
    server.set_play_recorder(Arc::new(SyncPlayQueue(play_events.clone())));
    server.set_playback_session_recorder(Arc::new(SyncPlaybackSessionQueue(
        playback_session_events().clone(),
    )));
    server.set_rating_writer(Arc::new(SyncRatingQueue(rating_events().clone())));
    server.set_playlist_writer(Arc::new(SyncPlaylistQueue(playlist_events().clone())));
    diagnostics::log("sync", "host listening on configured binds");
    *sync.borrow_mut() = Some(server);
    Ok(())
}

fn start_sync_host(
    view: &Rc<RefCell<LibraryView>>,
    sync: &Rc<RefCell<Option<SyncServer>>>,
    name: &str,
    play_events: &Arc<Mutex<Vec<PlayEvent>>>,
    lan_enabled: bool,
) -> Result<(), String> {
    let catalog = build_sync_catalog(&view.borrow(), name)?;
    install_sync_catalog(sync, catalog, play_events, lan_enabled)
}

fn publish_library_to_sync(
    window: &AppWindow,
    view: &Rc<RefCell<LibraryView>>,
    sync: &Rc<RefCell<Option<SyncServer>>>,
    remembered: &Rc<RefCell<state::AppState>>,
    play_events: &Arc<Mutex<Vec<PlayEvent>>>,
) {
    if sync.borrow().is_none() {
        return;
    }
    let lan_enabled = sync_lan_enabled(remembered);
    let result = start_sync_host(
        view,
        sync,
        &remembered.borrow().sync_library_name(),
        play_events,
        lan_enabled,
    );
    publish_sync(window, sync, result.err(), lan_enabled);
}

/// Ask the background checker to re-read every local file in the library.
fn request_availability(view: &LibraryView, checker: &mut availability::Checker) {
    let entries: Vec<(TrackId, std::path::PathBuf)> = view
        .library
        .tracks
        .values()
        .filter_map(|track| {
            track
                .path
                .as_deref()
                .and_then(media_import::source_path)
                .map(|path| (track.track_id, path))
        })
        .collect();
    checker.request(entries);
}

#[derive(Clone, Default)]
struct NewPopularAlbum {
    key: (String, String),
    title: String,
    artist: String,
    tracks: Vec<TrackId>,
    plays: u64,
    newest_added: Option<String>,
    newest_release: Option<String>,
    has_new_release: bool,
}

fn new_popular_albums(library: &eternal_core::Library, now: i64) -> Vec<NewPopularAlbum> {
    let mut albums: std::collections::BTreeMap<(String, String), NewPopularAlbum> =
        std::collections::BTreeMap::new();
    for track in library.tracks.values() {
        let title = track
            .album
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Unknown Album")
            .to_owned();
        let raw_artist = track
            .album_artist
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .or(track.artist.as_deref())
            .unwrap_or("Unknown Artist");
        let artist = credit_display(&ArtistCredits::from_local(raw_artist));
        let key = (title.to_lowercase(), artist.to_lowercase());
        let entry = albums
            .entry(key.clone())
            .or_insert_with(|| NewPopularAlbum {
                key,
                title,
                artist: artist.clone(),
                ..Default::default()
            });
        entry.tracks.push(track.track_id);
        entry.plays = entry
            .plays
            .saturating_add(u64::from(track.play_count.unwrap_or(0)));
        if let Some(added) = track.date_added.as_deref() {
            if entry
                .newest_added
                .as_deref()
                .is_none_or(|current| added > current)
            {
                entry.newest_added = Some(added.to_owned());
            }
        }
        let release = eternal_core::freshness::effective_release_date(
            track.release_date.as_deref(),
            track.year,
        );
        if let Some(date) = release.as_deref() {
            if entry
                .newest_release
                .as_deref()
                .is_none_or(|current| date > current)
            {
                entry.newest_release = Some(date.to_owned());
            }
            if eternal_core::freshness::is_new_release(Some(date), now) {
                entry.has_new_release = true;
            }
        }
    }
    for album in albums.values_mut() {
        album.tracks.sort_by(|left, right| {
            let left = library.track(*left);
            let right = library.track(*right);
            match (left, right) {
                (Some(left), Some(right)) => left
                    .disc_number
                    .cmp(&right.disc_number)
                    .then_with(|| left.track_number.cmp(&right.track_number))
                    .then_with(|| left.track_id.cmp(&right.track_id)),
                _ => left
                    .map(|track| track.track_id)
                    .cmp(&right.map(|track| track.track_id)),
            }
        });
    }
    albums.into_values().collect()
}

fn new_popular_snapshot(
    library: &eternal_core::Library,
    now: i64,
) -> (Option<NewPopularAlbum>, Vec<NewPopularAlbum>) {
    let albums = new_popular_albums(library, now);
    let highlight = albums
        .iter()
        .filter(|album| {
            album.has_new_release
                && eternal_core::freshness::is_new_addition(album.newest_added.as_deref(), now)
        })
        .max_by(|left, right| {
            left.newest_added
                .cmp(&right.newest_added)
                .then_with(|| left.newest_release.cmp(&right.newest_release))
        })
        .cloned();
    let highlight_key = highlight.as_ref().map(|album| album.key.clone());
    let mut popular: Vec<NewPopularAlbum> = albums
        .into_iter()
        .filter(|album| {
            album.plays > 0 && highlight_key.as_ref().is_none_or(|key| key != &album.key)
        })
        .collect();
    popular.sort_by(|left, right| {
        right
            .plays
            .cmp(&left.plays)
            .then_with(|| left.title.to_lowercase().cmp(&right.title.to_lowercase()))
            .then_with(|| left.artist.cmp(&right.artist))
    });
    popular.truncate(3);
    (highlight, popular)
}

fn new_popular_cover(library: &eternal_core::Library, album: &NewPopularAlbum) -> Option<PathBuf> {
    album
        .tracks
        .iter()
        .filter_map(|id| library.track(*id))
        .find_map(|track| album_artwork::primary(&album_artwork::AlbumRef::from_track(track)))
}

fn publish_new_popular(window: &AppWindow, library: &eternal_core::Library) {
    let now = eternal_core::freshness::now();
    let (highlight, popular) = new_popular_snapshot(library, now);
    window.set_new_popular_rows(
        Rc::new(VecModel::from(
            popular
                .iter()
                .map(|album| NewPopularRow {
                    title: album.title.clone().into(),
                    detail: format!("{} \u{00b7} {} plays", album.artist, album.plays).into(),
                })
                .collect::<Vec<_>>(),
        ))
        .into(),
    );
    if let Some(album) = &highlight {
        let days = eternal_core::freshness::highlight_days_left(album.newest_added.as_deref(), now)
            .unwrap_or(1);
        window.set_new_popular_has_highlight(true);
        window.set_new_popular_title(album.title.clone().into());
        window.set_new_popular_artist(album.artist.clone().into());
        window.set_new_popular_timer(
            format!(
                "NEW RELEASE \u{00b7} highlighted for {days} more day{}",
                if days == 1 { "" } else { "s" }
            )
            .into(),
        );
        if let Some(path) = new_popular_cover(library, album) {
            window.set_new_popular_cover(playlist_row_image(&path));
            window.set_new_popular_has_cover(true);
        } else {
            window.set_new_popular_cover(slint::Image::default());
            window.set_new_popular_has_cover(false);
        }
    } else {
        window.set_new_popular_has_highlight(false);
        window.set_new_popular_title("".into());
        window.set_new_popular_artist("".into());
        window.set_new_popular_timer("".into());
        window.set_new_popular_cover(slint::Image::default());
        window.set_new_popular_has_cover(false);
    }
}

fn play_library_track_ids(
    window: &AppWindow,
    view: &LibraryView,
    player: &Player,
    ids: &[TrackId],
) {
    let items = view.queue_items_for_library(ids);
    if items.is_empty() {
        return;
    }
    match player.set_queue_at(items, 0) {
        Ok(()) => player.play(),
        Err(error) => window.set_message(error.to_string().into()),
    }
}

fn ordered_visible_playlists(view: &LibraryView) -> Vec<&eternal_core::Playlist> {
    view.ordered_visible_playlists()
}

fn refresh_sources(window: &AppWindow, view: &LibraryView) {
    // Section headers are rows with no source behind them, so one model holds
    // the whole list and the selection still speaks in source indices. The
    // original puts the library under LIBRARY and everything else under
    // PLAYLISTS. Eternal pins stay visible above a collapsed Playlists expander.
    let mut rows: Vec<SourceRow> = Vec::new();
    rows.push(SourceRow {
        title: "LIBRARY".into(),
        source: -1,
        kind: 0,
        smart: false,
        pinned: false,
        expanded: false,
    });
    // The primary library playlist (distinguished kind 4) is the library entry,
    // so it names the library row and does not appear again under PLAYLISTS.
    let music = view.sources.iter().filter_map(|id| {
        id.and_then(|id| view.library.playlists.get(&id))
            .filter(|playlist| playlist.distinguished_kind == Some(4))
    });
    let library_name = music
        .map(|playlist| playlist.name.clone())
        .next()
        .unwrap_or_else(|| "Music".to_owned());
    if view.sources.first().is_some_and(|id| id.is_none()) {
        rows.push(SourceRow {
            title: library_name.into(),
            source: 0,
            kind: 1,
            smart: false,
            pinned: false,
            expanded: false,
        });
    }
    // A session view, not a stored playlist. It appears only while something
    // is actually missing, so the sidebar never carries a permanent alarm.
    let missing = view.missing_count();
    if missing > 0 {
        rows.push(SourceRow {
            title: if missing == 1 {
                "Missing File".into()
            } else {
                format!("Missing Files ({missing})").into()
            },
            source: view::MISSING_SOURCE,
            kind: 5,
            smart: false,
            pinned: false,
            expanded: false,
        });
    }
    let playlists = view.sidebar_playlists();
    let unpinned = view.sidebar_unpinned_playlist_count();
    let has_playlists = unpinned > 0 || playlists.iter().any(|playlist| playlist.pinned);
    if has_playlists {
        rows.push(SourceRow {
            title: "PLAYLISTS".into(),
            source: -1,
            // Only an actual disclosure control when there are unpinned
            // playlists to hide or show; a pinned-only section is a plain
            // caption and an empty section is omitted entirely.
            kind: if unpinned > 0 { 4 } else { 0 },
            smart: false,
            pinned: false,
            expanded: view.playlists_expanded,
        });
        for playlist in playlists {
            let Some(index) = view
                .sources
                .iter()
                .position(|source| *source == Some(playlist.playlist_id))
            else {
                continue;
            };
            rows.push(SourceRow {
                title: playlist.name.clone().into(),
                source: index as i32,
                kind: 2,
                smart: matches!(playlist.membership, eternal_core::Membership::Smart { .. }),
                pinned: playlist.pinned,
                expanded: false,
            });
        }
    }
    window.set_sources(Rc::new(VecModel::from(rows)).into());
    window.set_selected_source(if view.missing_only {
        view::MISSING_SOURCE
    } else {
        view.selected_source as i32
    });
}

fn playlist_drag_payload(ids: &[TrackId]) -> slint::DataTransfer {
    let body = ids
        .iter()
        .map(|id| id.0.to_string())
        .collect::<Vec<_>>()
        .join(",");
    slint::DataTransfer::from(slint::SharedString::from(format!("eternal-tracks:{body}")))
}

fn playlist_drag_ids(data: &slint::DataTransfer) -> Vec<TrackId> {
    let Ok(text) = data.plain_text() else {
        return Vec::new();
    };
    let Some(raw) = text.as_str().strip_prefix("eternal-tracks:") else {
        return Vec::new();
    };
    raw.split(',')
        .filter_map(|value| value.parse::<u64>().ok().map(TrackId))
        .collect()
}

fn action_tracks(view: &LibraryView, row: i32) -> Vec<TrackId> {
    if usize::try_from(row)
        .ok()
        .and_then(|row| view.row_keys().get(row).copied())
        .is_some_and(|key| view.selection.contains(key))
    {
        view.selected_tracks()
    } else {
        view.track_at(row).into_iter().collect()
    }
}

fn copy_song_details(window: &AppWindow, view: &LibraryView) {
    let ids = action_tracks(view, window.get_selected_row());
    let text = ids
        .iter()
        .filter_map(|id| view.library.track(*id))
        .map(|track| {
            format!(
                "{}\n{} - {}",
                track.display_name(),
                credit_display(&ArtistCredits::from_local(
                    track.artist.as_deref().unwrap_or_default(),
                )),
                track.display_album()
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.is_empty() {
        window.set_message("Select songs to copy.".into());
        return;
    }
    match eternal_windows::clipboard::set_text(&text) {
        Ok(()) => window.set_message(format!("Copied details for {} song(s).", ids.len()).into()),
        Err(error) => window.set_message(format!("Could not copy: {error:#}").into()),
    }
}

fn publish_selection(window: &AppWindow, view: &LibraryView) {
    let flags: Vec<bool> = view
        .row_keys()
        .iter()
        .map(|key| view.selection.contains(*key))
        .collect();
    let count = flags.iter().filter(|selected| **selected).count();
    window.set_selected_rows(Rc::new(VecModel::from(flags)).into());
    window.set_selection_count(count as i32);
    window.set_selected_album_count(view.selected_album_count().min(i32::MAX as usize) as i32);
    if view.presentation == view::LibraryPresentation::Albums && !window.get_cover_flow() {
        sync_album_grid(window, view, None);
    }
}

fn browser_entries(choices: &[view::BrowserChoice]) -> Vec<BrowserEntry> {
    choices
        .iter()
        .map(|choice| BrowserEntry {
            label: choice.label.clone().into(),
            count: choice.count.min(i32::MAX as usize) as i32,
        })
        .collect()
}

fn browser_selected_index(choices: &[view::BrowserChoice], selected: &Option<String>) -> i32 {
    selected
        .as_ref()
        .and_then(|selected| {
            choices
                .iter()
                .position(|choice| !choice.value.is_empty() && &choice.value == selected)
        })
        .map(|index| index as i32)
        .unwrap_or(0)
}

fn cover_flow_track_id(view: &LibraryView, group: &view::AlbumGroup) -> Option<TrackId> {
    group
        .track_ids
        .iter()
        .copied()
        .find(|id| {
            view.library
                .track(*id)
                .is_some_and(|track| track.artwork_count.unwrap_or(0) > 0)
        })
        .or_else(|| group.track_ids.first().copied())
}

#[derive(Clone)]
struct NamedGroup {
    title: String,
    key: String,
    rows: Vec<usize>,
    featured_rows: Vec<usize>,
    variants: Vec<String>,
    variant_counts: HashMap<String, usize>,
}

/// Pick a stable display spelling from case variants. The most common spelling
/// wins; a tie prefers the spelling with more capitals. This keeps acronyms
/// such as MEOVV together with MEOVV/Meovv while leaving a genuinely dominant
/// stylisation in place. The raw track fields are never rewritten.
fn preferred_variant<'a>(variants: &'a [String], counts: &HashMap<String, usize>) -> &'a str {
    let capitals = |value: &str| {
        value
            .chars()
            .filter(|character| character.is_uppercase())
            .count()
    };
    let mut best = variants.first().map(String::as_str).unwrap_or_default();
    let mut best_count = counts.get(best).copied().unwrap_or(0);
    let mut best_capitals = capitals(best);
    for variant in variants.iter().skip(1) {
        let count = counts.get(variant).copied().unwrap_or(0);
        let score = capitals(variant);
        if count > best_count || (count == best_count && score > best_capitals) {
            best = variant;
            best_count = count;
            best_capitals = score;
        }
    }
    best
}

fn named_groups(
    view: &LibraryView,
    unknown: &str,
    selector: impl Fn(&eternal_core::Track) -> Option<&str>,
) -> Vec<NamedGroup> {
    let mut groups: Vec<NamedGroup> = Vec::new();
    for (row, id) in view.visible.iter().enumerate() {
        let Some(track) = view.library.track(*id) else {
            continue;
        };
        let title = selector(track)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(unknown)
            .to_owned();
        let key = title.to_lowercase();
        if let Some(group) = groups.iter_mut().find(|group| group.key == key) {
            group.rows.push(row);
            *group.variant_counts.entry(title).or_insert(0) += 1;
        } else {
            let mut variant_counts = HashMap::new();
            variant_counts.insert(title.clone(), 1);
            groups.push(NamedGroup {
                title: title.clone(),
                key,
                rows: vec![row],
                featured_rows: Vec::new(),
                variants: vec![title],
                variant_counts,
            });
        }
    }
    for group in &mut groups {
        group.title = preferred_variant(&group.variants, &group.variant_counts).to_owned();
    }
    groups
}

/// Build the artist index from primary and featured credits in one pass.
///
/// The default list contains primary performers only. Featured-only entries are
/// kept in the cached structure for the All credits surface, but do not pollute
/// the normal artist collection. Rows are positions in `view.visible`.
fn artist_groups(view: &LibraryView) -> Rc<Vec<NamedGroup>> {
    use std::hash::{Hash, Hasher};
    let overrides = crate::artist_credit_overrides();
    let mut override_entries: Vec<_> = overrides.iter().collect();
    override_entries.sort_by_key(|(key, _)| key.as_str());
    let overrides_hash = {
        let mut override_hasher = std::collections::hash_map::DefaultHasher::new();
        if let Ok(bytes) = serde_json::to_vec(&override_entries) {
            bytes.hash(&mut override_hasher);
        }
        override_hasher.finish()
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    view.library.revision.hash(&mut hasher);
    view.query.hash(&mut hasher);
    view.artist_query.hash(&mut hasher);
    for id in &view.visible {
        id.hash(&mut hasher);
    }
    let key = (
        view.library.revision,
        format!("{}\u{1f}{}", view.query, view.artist_query),
        hasher.finish(),
        overrides_hash,
    );
    if let Some(cache) = ARTIST_INDEX_CACHE.with(|cache| cache.borrow().clone()) {
        if cache.key == key {
            return if view.artist_all_credits {
                cache.all
            } else {
                cache.primary
            };
        }
    }

    let mut groups: Vec<NamedGroup> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for (row, id) in view.visible.iter().enumerate() {
        let Some(track) = view.library.track(*id) else {
            continue;
        };
        let raw = track.artist.as_deref().unwrap_or_default().trim();
        let credit_key =
            eternal_sync::artist_credit_key(raw, track.display_name(), track.display_album());
        let credits = overrides
            .get(&credit_key)
            .cloned()
            .unwrap_or_else(|| ArtistCredits::from_local(raw));
        let mut primary: Vec<&str> = credits
            .credits
            .iter()
            .filter(|credit| credit.role != eternal_core::artist_credits::CreditRole::Featured)
            .map(|credit| credit.name.trim())
            .filter(|name| !name.is_empty())
            .collect();
        if primary.is_empty() {
            let fallback = if raw.is_empty() {
                "Unknown Artist"
            } else {
                raw
            };
            primary.push(fallback);
        }
        for name in primary {
            let key = name.to_lowercase();
            if let Some(index) = by_key.get(&key).copied() {
                let group = &mut groups[index];
                if !group.rows.contains(&row) {
                    group.rows.push(row);
                }
                *group.variant_counts.entry(name.to_owned()).or_insert(0) += 1;
                if !group.variants.iter().any(|variant| variant == name) {
                    group.variants.push(name.to_owned());
                }
            } else {
                let mut variant_counts = HashMap::new();
                variant_counts.insert(name.to_owned(), 1);
                by_key.insert(key.clone(), groups.len());
                groups.push(NamedGroup {
                    title: name.to_owned(),
                    key,
                    rows: vec![row],
                    featured_rows: Vec::new(),
                    variants: vec![name.to_owned()],
                    variant_counts,
                });
            }
        }
        for credit in credits
            .credits
            .iter()
            .filter(|credit| credit.role == eternal_core::artist_credits::CreditRole::Featured)
        {
            let name = credit.name.trim();
            if name.is_empty() {
                continue;
            }
            let key = name.to_lowercase();
            if let Some(index) = by_key.get(&key).copied() {
                let group = &mut groups[index];
                if !group.featured_rows.contains(&row) {
                    group.featured_rows.push(row);
                }
            } else {
                let mut variant_counts = HashMap::new();
                variant_counts.insert(name.to_owned(), 1);
                by_key.insert(key.clone(), groups.len());
                groups.push(NamedGroup {
                    title: name.to_owned(),
                    key,
                    rows: Vec::new(),
                    featured_rows: vec![row],
                    variants: vec![name.to_owned()],
                    variant_counts,
                });
            }
        }
    }
    for group in &mut groups {
        group.title = preferred_variant(&group.variants, &group.variant_counts).to_owned();
    }
    let query = view::search_text(view.artist_query.trim());
    if !query.is_empty() {
        groups.retain(|group| view::search_text(&group.title).contains(&query));
    }
    // The default collection is primary performers. The all-credits view also
    // includes featured-only artists and includes featured appearances in the
    // songs list for artists who are both primary and featured.
    let primary = Rc::new(
        groups
            .iter()
            .filter(|group| !group.rows.is_empty())
            .cloned()
            .collect::<Vec<_>>(),
    );
    let mut all_groups = groups;
    for group in &mut all_groups {
        if group.rows.is_empty() {
            group.rows = group.featured_rows.clone();
        } else {
            for row in &group.featured_rows {
                if !group.rows.contains(row) {
                    group.rows.push(*row);
                }
            }
        }
    }
    let all = Rc::new(all_groups);
    ARTIST_INDEX_CACHE.with(|cache| {
        *cache.borrow_mut() = Some(ArtistIndexCache {
            key,
            primary: primary.clone(),
            all: all.clone(),
        });
    });
    if view.artist_all_credits {
        all
    } else {
        primary
    }
}

fn artist_lava_palette(view: &LibraryView, group: &NamedGroup) -> [[u8; 3]; 8] {
    let portrait = view.artist_portraits.get(&group.title).cloned().flatten();
    let fallback = group
        .rows
        .first()
        .and_then(|row| view.track_at(*row as i32))
        .and_then(|id| view.library.track(id))
        .map(album_artwork::AlbumRef::from_track)
        .and_then(|album| album_artwork::primary(&album));
    let Some(path) = portrait.or(fallback) else {
        return lava::ambient();
    };
    let key = format!("{}\u{1f}{}", group.title, path.display());
    if let Some((cached_path, palette)) =
        ARTIST_PALETTE_CACHE.with(|cache| cache.borrow().get(&key).cloned())
    {
        if cached_path == path {
            return palette;
        }
    }
    let palette = artwork_palette::from_cover(&path)
        .map(|accent| accent.palette)
        .unwrap_or_else(lava::ambient);
    ARTIST_PALETTE_CACHE.with(|cache| {
        cache.borrow_mut().insert(key, (path, palette));
    });
    palette
}

fn group_entries(groups: &[NamedGroup], view: &LibraryView, portraits: bool) -> Vec<GroupEntry> {
    groups
        .iter()
        .map(|group| {
            let count = group.rows.len();
            let image = if portraits {
                view.artist_portraits
                    .get(&group.title)
                    .cloned()
                    .flatten()
                    .map(|path| artist_portrait_image(&path))
                    .unwrap_or_default()
            } else {
                slint::Image::default()
            };
            GroupEntry {
                title: group.title.clone().into(),
                subtitle: format!("{count} song{}", if count == 1 { "" } else { "s" }).into(),
                count: count as i32,
                has_portrait: image.size().width > 0,
                portrait: image,
            }
        })
        .collect()
}

fn artist_album_entries(group: &NamedGroup, view: &LibraryView) -> Vec<GroupAlbum> {
    // Only show albums owned by this artist. Albums by another album artist
    // where this artist only performs or guests on a track belong in Appears on.
    let main_rows: std::collections::HashSet<_> = group
        .rows
        .iter()
        .copied()
        .filter(|row| !group.featured_rows.contains(row))
        .collect();
    let mut albums: Vec<_> = view
        .album_groups()
        .iter()
        .cloned()
        .filter(|album| view.artist_album_matches(album))
        .filter(|album| !album.key.0.is_empty())
        .filter_map(|album| {
            let row = *album.rows.iter().find(|row| main_rows.contains(row))?;
            row_album_owned_by_artist(view, row, &group.title).then_some((album, row))
        })
        .collect();
    albums.sort_by(|(left, _), (right, _)| view.compare_artist_albums(left, right));
    albums
        .into_iter()
        .map(|(album, row)| {
            let count = album.track_ids.len();
            let artist = album_artist_label(&album.artist, album.year);
            let image = view
                .track_at(row as i32)
                .and_then(|id| {
                    view.album_cover_paths
                        .get(&id)
                        .and_then(Option::as_ref)
                        .cloned()
                        .or_else(|| view.cover_paths.get(&id).and_then(Option::as_ref).cloned())
                        .or_else(|| {
                            view.library
                                .track(id)
                                .map(album_artwork::AlbumRef::from_track)
                                .and_then(|album| album_artwork::primary(&album))
                        })
                })
                .map(|path| album_grid_image(&path))
                .unwrap_or_default();
            GroupAlbum {
                title: album.title.into(),
                subtitle: format!(
                    "{artist} \u{00b7} {count} track{}",
                    if count == 1 { "" } else { "s" },
                )
                .into(),
                library_row: row as i32,
                has_cover: image.size().width > 0,
                cover: image,
            }
        })
        .collect()
}

fn track_album_owned_by_artist(track: &eternal_core::Track, artist: &str) -> bool {
    let wanted = artist.trim();
    if wanted.is_empty() {
        return false;
    }
    let raw_album_artist = track.album_artist.as_deref().map(str::trim).unwrap_or("");
    let source = if raw_album_artist.is_empty() {
        track.artist.as_deref().unwrap_or("")
    } else {
        raw_album_artist
    };
    let performers = ArtistCredits::from_local(track.artist.as_deref().unwrap_or(""));
    ArtistCredits::from_album_artist(source, &performers)
        .credits
        .iter()
        .any(|credit| credit.role.owns_release() && credit.name.trim().eq_ignore_ascii_case(wanted))
}

fn row_album_owned_by_artist(view: &LibraryView, row: usize, artist: &str) -> bool {
    view.track_at(row as i32)
        .and_then(|id| view.library.track(id))
        .is_some_and(|track| track_album_owned_by_artist(track, artist))
}

/// Split an artist's non-owned album tracks into non-featured collaborations
/// and featured guest appearances. Owned albums never appear in either list.
fn artist_secondary_rows(group: &NamedGroup, view: &LibraryView) -> (Vec<usize>, Vec<usize>) {
    let mut collaborations = Vec::new();
    let mut appears = Vec::new();
    for row in group
        .rows
        .iter()
        .copied()
        .chain(group.featured_rows.iter().copied())
    {
        if row_album_owned_by_artist(view, row, &group.title) {
            continue;
        }
        let Some(track) = view
            .track_at(row as i32)
            .and_then(|id| view.library.track(id))
        else {
            continue;
        };
        let role = ArtistCredits::from_local(track.artist.as_deref().unwrap_or_default())
            .credits
            .iter()
            .find(|credit| credit.name.trim().eq_ignore_ascii_case(group.title.trim()))
            .map(|credit| credit.role);
        match role {
            Some(eternal_core::artist_credits::CreditRole::Featured) => {
                if !appears.contains(&row) {
                    appears.push(row);
                }
            }
            Some(_) => {
                if !collaborations.contains(&row) {
                    collaborations.push(row);
                }
            }
            None => {}
        }
    }
    collaborations.sort_unstable();
    appears.sort_unstable();
    (collaborations, appears)
}

/// Non-featured co-leads on releases owned by another artist.
fn artist_collaboration_rows(group: &NamedGroup, view: &LibraryView) -> Vec<usize> {
    artist_secondary_rows(group, view).0
}

/// Featured guests on releases owned by another artist.
fn artist_appears_rows(group: &NamedGroup, view: &LibraryView) -> Vec<usize> {
    artist_secondary_rows(group, view).1
}

fn tracks_for_rows(view: &LibraryView, rows: &[usize]) -> Vec<GroupTrack> {
    rows.iter()
        .filter_map(|row| {
            let track = view
                .track_at(*row as i32)
                .and_then(|id| view.library.track(id))?;
            Some((*row, track))
        })
        .map(|(row, track)| GroupTrack {
            library_row: row as i32,
            number: match (track.disc_number, track.track_number) {
                (Some(disc), Some(number)) if disc > 1 => format!("{disc}-{number:02}"),
                (_, Some(number)) => format!("{number:02}"),
                _ => String::new(),
            }
            .into(),
            title: track.display_name().into(),
            album: track.album.clone().unwrap_or_default().into(),
            duration: track
                .duration_ms
                .map(|ms| clock(ms as f64 / 1000.0))
                .unwrap_or_default()
                .into(),
            plays: track.play_count.unwrap_or(0).min(i32::MAX as u32) as i32,
            explicit: track.explicit == Some(true)
                || (track.explicit.is_none()
                    && eternal_core::explicit::known_explicit_title_artist(
                        track.name.as_deref().unwrap_or_default(),
                        track.artist.as_deref().unwrap_or_default(),
                    )),
        })
        .collect()
}

fn group_tracks(groups: &[NamedGroup], current: usize, view: &LibraryView) -> Vec<GroupTrack> {
    groups
        .get(current)
        .map(|group| tracks_for_rows(view, &group.rows))
        .unwrap_or_default()
}

fn top_group_tracks(groups: &[NamedGroup], current: usize, view: &LibraryView) -> Vec<GroupTrack> {
    let mut tracks = group_tracks(groups, current, view);
    tracks.sort_by(|left, right| {
        right
            .plays
            .cmp(&left.plays)
            .then_with(|| left.title.to_lowercase().cmp(&right.title.to_lowercase()))
    });
    tracks.truncate(5);
    tracks
}

fn request_selected_artist_assets(
    view: &LibraryView,
    portrait_tx: &mpsc::Sender<String>,
    portrait_pending: &RefCell<std::collections::HashSet<String>>,
    profile_tx: &mpsc::Sender<String>,
    profile_pending: &RefCell<std::collections::HashSet<String>>,
) {
    if view.presentation != view::LibraryPresentation::Artists {
        return;
    }
    let groups = artist_groups(view);
    let Some(group) = groups.get(view.artist_group_index) else {
        return;
    };
    let artist = group.title.clone();
    if !view.artist_portraits.contains_key(&artist) && !portrait_pending.borrow().contains(&artist)
    {
        portrait_pending.borrow_mut().insert(artist.clone());
        let _ = portrait_tx.send(artist.clone());
    }
    if !view.artist_profiles.contains_key(&artist) && !profile_pending.borrow().contains(&artist) {
        profile_pending.borrow_mut().insert(artist.clone());
        let _ = profile_tx.send(artist);
    }
}

fn play_named_group(
    window: &AppWindow,
    view: &LibraryView,
    player: &Player,
    group: &NamedGroup,
    track_index: usize,
) {
    match view.queue_for_rows(&group.rows, track_index) {
        Ok((queue, selected)) => match player.set_queue_at(queue, selected) {
            Ok(()) => player.play(),
            Err(error) => window.set_message(error.to_string().into()),
        },
        Err(error) => window.set_message(error.to_string().into()),
    }
}

fn playlist_library_items(view: &LibraryView) -> Vec<PlaylistLibraryItem> {
    ordered_visible_playlists(view)
        .into_iter()
        .map(|playlist| {
            let (count, smart) = match &playlist.membership {
                Membership::Explicit(items) => (items.len(), false),
                Membership::Smart { cached, .. } => (cached.len(), true),
            };
            PlaylistLibraryItem {
                name: playlist.name.clone().into(),
                detail: format!("{count} song{}", if count == 1 { "" } else { "s" }).into(),
                smart,
                pinned: playlist.pinned,
            }
        })
        .collect()
}

fn playlist_at(view: &LibraryView, index: usize) -> Option<(PlaylistId, String)> {
    ordered_visible_playlists(view)
        .get(index)
        .map(|playlist| (playlist.playlist_id, playlist.name.clone()))
}

fn playlist_context_entries(name: &str, is_library: bool, pinned: bool) -> Vec<ui::MenuEntry> {
    let mut entries = menus::source_context_entries(name, is_library);
    if !is_library {
        let at = entries
            .iter()
            .position(|entry| entry.separator)
            .unwrap_or(entries.len());
        entries.insert(
            at,
            ui::MenuEntry {
                title: if pinned {
                    "Unpin Playlist"
                } else {
                    "Pin Playlist"
                }
                .into(),
                id: "toggle-playlist-pin".into(),
                enabled: true,
                checked: pinned,
                separator: false,
                submenu: false,
            },
        );
    }
    entries
}

fn festive_track(track: &eternal_core::Track) -> bool {
    let haystack = format!(
        "{} {} {} {}",
        track.name.as_deref().unwrap_or_default(),
        track.album.as_deref().unwrap_or_default(),
        track.genre.as_deref().unwrap_or_default(),
        track.grouping.as_deref().unwrap_or_default(),
    )
    .to_lowercase();
    ["christmas", "xmas", "holiday", "winter", "noel"]
        .iter()
        .any(|word| haystack.contains(word))
}

fn current_month() -> u32 {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    if mp < 10 {
        (mp + 3) as u32
    } else {
        (mp - 9) as u32
    }
}

fn table_format(track: &eternal_core::Track) -> String {
    track
        .path
        .as_deref()
        .and_then(|path| std::path::Path::new(path).extension())
        .and_then(|extension| extension.to_str())
        .map(str::to_uppercase)
        .unwrap_or_default()
}

fn table_date(value: Option<&str>) -> String {
    value
        .map(|value| value.get(..10).unwrap_or(value).to_owned())
        .unwrap_or_default()
}

fn table_rating(rating: Option<u8>) -> String {
    let Some(rating) = rating else {
        return String::new();
    };
    let stars = usize::from(rating.min(100) / 20);
    format!(
        "{}{}",
        "\u{2605}".repeat(stars),
        "\u{2606}".repeat(5 - stars)
    )
}

fn album_artist_label(artist: &str, year: Option<i32>) -> String {
    let artist = artist.trim();
    match (artist.is_empty(), year) {
        (false, Some(year)) => format!("{artist} ({year})"),
        (true, Some(year)) => year.to_string(),
        (false, None) => artist.to_owned(),
        (true, None) => String::new(),
    }
}

fn album_grid_item(
    view: &LibraryView,
    group: &view::AlbumGroup,
    playing_row: i32,
) -> AlbumGridItem {
    let cover_id = cover_flow_track_id(view, group);
    let accent = cover_id.and_then(|id| view.album_cover_accents.get(&id));
    let requested_cover = cover_id
        .and_then(|id| {
            view.album_cover_paths
                .get(&id)
                .and_then(Option::as_ref)
                .cloned()
        })
        .or_else(|| {
            album_artwork::primary(&album_artwork::AlbumRef::new(&group.title, &group.artist))
        });
    let image = requested_cover
        .as_deref()
        .map(album_grid_image)
        .filter(|image| image.size().width > 0)
        .or_else(|| {
            cover_id.and_then(|id| {
                view.cover_paths
                    .get(&id)
                    .and_then(Option::as_ref)
                    .map(|path| album_grid_image(path))
            })
        })
        .unwrap_or_default();
    AlbumGridItem {
        title: group.title.clone().into(),
        artist: album_artist_label(&group.artist, group.year).into(),
        has_cover: image.size().width > 0,
        cover: image,
        has_accent: accent.is_some(),
        cover_accent: accent
            .map(|palette| {
                let (r, g, b) = palette.accent;
                slint::Color::from_rgb_u8(r, g, b)
            })
            .unwrap_or_default(),
        track_count: group.rows.len() as i32,
        playing: playing_row >= 0 && group.rows.contains(&(playing_row as usize)),
        selected: view.album_selected(group),
    }
}

fn album_grid_items_range(
    view: &LibraryView,
    groups: &[view::AlbumGroup],
    playing_row: i32,
    start: usize,
    end: usize,
) -> Vec<AlbumGridItem> {
    groups
        .iter()
        .skip(start)
        .take(end.saturating_sub(start))
        .map(|group| album_grid_item(view, group, playing_row))
        .collect()
}

fn sync_album_grid(window: &AppWindow, view: &LibraryView, requested: Option<(usize, usize)>) {
    if ALBUM_GRID_SYNCING.with(|syncing| syncing.replace(true)) {
        return;
    }
    let _guard = AlbumGridSyncGuard;
    let groups = view.album_groups();
    let total = groups.len();
    ALBUM_GRID_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let span = state.end.saturating_sub(state.start).max(80);
        let mut start = state.start.min(total);
        let mut end = state.end.min(total);
        if let Some((request_start, request_end)) = requested {
            let request_start = request_start.min(total);
            let request_end = request_end.min(total);
            if state.total == total && request_start >= state.start && request_end <= state.end {
                return;
            }
            let request_span = request_end.saturating_sub(request_start).max(1);
            start = request_start.saturating_sub(request_span / 2);
            end = (request_end + request_span / 2).min(total);
        } else if state.total != total || start >= total || end > total {
            end = (start + span).min(total);
        }
        if total == 0 {
            start = 0;
            end = 0;
        } else if end <= start {
            start = 0;
            end = total.min(span.max(80));
        }
        if state.start != start || state.end != end || state.total != total {
            crate::diagnostics::log("album-grid", &format!("window {start}..{end} of {total}"));
        }
        let items = album_grid_items_range(view, &groups, window.get_playing_row(), start, end);
        state.model.set_vec(items);
        state.start = start;
        state.end = end;
        state.total = total;
        window.set_album_grid_total_items(total.min(i32::MAX as usize) as i32);
        window.set_album_grid_window_start(start.min(i32::MAX as usize) as i32);
        if !state.attached {
            window.set_album_grid_items(state.model.clone().into());
            state.attached = true;
        }

        let mut selected_index = window.get_album_grid_current().max(0) as usize;
        if total > 0 && selected_index >= total {
            selected_index = total - 1;
            window.set_album_grid_current(selected_index.min(i32::MAX as usize) as i32);
        }
        publish_album_grid_selected(window, view, groups.get(selected_index));
    });
}

/// Publish the expanded panel's cover, accent and track count for one album.
///
/// Both the full grid sync and the selection-only refresh use this so the
/// panel header can never keep the previous album's artwork or palette.
fn publish_album_grid_selected(
    window: &AppWindow,
    view: &LibraryView,
    group: Option<&view::AlbumGroup>,
) {
    if let Some(group) = group {
        let item = album_grid_item(view, group, window.get_playing_row());
        window.set_album_grid_selected_has_cover(item.has_cover);
        window.set_album_grid_selected_cover(item.cover);
        window.set_album_grid_selected_has_accent(item.has_accent);
        window.set_album_grid_selected_cover_accent(item.cover_accent);
        window.set_album_grid_selected_track_count(item.track_count);
    } else {
        window.set_album_grid_selected_has_cover(false);
        window.set_album_grid_selected_cover(slint::Image::default());
        window.set_album_grid_selected_has_accent(false);
        window.set_album_grid_selected_cover_accent(slint::Color::default());
        window.set_album_grid_selected_track_count(0);
    }
}

fn album_grid_tracks(
    groups: &[view::AlbumGroup],
    current: usize,
    view: &LibraryView,
    playing_row: i32,
    selected_row: i32,
    text_scale: f32,
) -> (Vec<AlbumGridTrack>, f32) {
    let Some(group) = groups.get(current) else {
        return (Vec::new(), 0.0);
    };
    let scale = text_scale.max(1.0);
    let disc_height = 24.0 + 8.0 * (scale - 1.0);
    let track_height = 28.0 + 12.0 * (scale - 1.0);
    let split_discs = group
        .rows
        .iter()
        .filter_map(|row| view.visible.get(*row))
        .filter_map(|id| view.library.track(*id))
        .map(|track| track.disc_number.unwrap_or(1))
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        > 1;
    let mut tracks = Vec::new();
    let mut offset = 0.0f32;
    let mut last_disc = None;
    for (track_index, row) in group.rows.iter().enumerate() {
        let Some(id) = view.visible.get(*row) else {
            continue;
        };
        let Some(track) = view.library.track(*id) else {
            continue;
        };
        let disc = track.disc_number.unwrap_or(1);
        if split_discs && last_disc != Some(disc) {
            tracks.push(AlbumGridTrack {
                library_row: -1,
                number: String::new().into(),
                title: format!("Disc {disc}").into(),
                duration: String::new().into(),
                rating: 0,
                playing: false,
                selected: false,
                track_index: -1,
                disc_heading: true,
                y: offset as f32,
                height: disc_height,
            });
            offset += disc_height;
            last_disc = Some(disc);
        }
        let number = match (track.disc_number, track.track_number) {
            (Some(disc), Some(number)) if disc > 1 && !split_discs => {
                format!("{disc}-{number:02}")
            }
            (_, Some(number)) => format!("{number:02}"),
            _ => String::new(),
        };
        tracks.push(AlbumGridTrack {
            library_row: *row as i32,
            number: number.into(),
            title: track.display_name().into(),
            duration: track
                .duration_ms
                .map(|ms| clock(ms as f64 / 1000.0))
                .unwrap_or_default()
                .into(),
            rating: track.rating.unwrap_or(0) as i32 / 20,
            playing: *row as i32 == playing_row,
            selected: *row as i32 == selected_row,
            track_index: track_index as i32,
            disc_heading: false,
            y: offset as f32,
            height: track_height,
        });
        offset += track_height;
    }
    (tracks, offset)
}

fn cover_flow_items(
    view: &LibraryView,
    groups: &[view::AlbumGroup],
    current: usize,
) -> Vec<CoverFlowItem> {
    groups
        .iter()
        .enumerate()
        .map(|(index, group)| {
            let cover =
                album_artwork::primary(&album_artwork::AlbumRef::new(&group.title, &group.artist))
                    .or_else(|| {
                        cover_flow_track_id(view, group).and_then(|id| {
                            view.cover_paths
                                .get(&id)
                                .cloned()
                                .flatten()
                                .or_else(|| artwork::fetched_cover(id))
                        })
                    })
                    .filter(|_| index.abs_diff(current) <= 2);
            let image = cover
                .as_deref()
                .and_then(|path| slint::Image::load_from_path(path).ok())
                .unwrap_or_default();
            CoverFlowItem {
                title: group.title.clone().into(),
                artist: group.artist.clone().into(),
                has_cover: image.size().width > 0,
                cover: image,
            }
        })
        .collect()
}

fn cover_flow_tracks(
    groups: &[view::AlbumGroup],
    current: usize,
    view: &LibraryView,
) -> Vec<CoverFlowTrack> {
    groups
        .get(current)
        .map(|group| {
            group
                .rows
                .iter()
                .filter_map(|row| view.visible.get(*row))
                .filter_map(|id| view.library.track(*id))
                .map(|track| CoverFlowTrack {
                    title: track.display_name().into(),
                    duration: track
                        .duration_ms
                        .map(|ms| clock(ms as f64 / 1000.0))
                        .unwrap_or_default()
                        .into(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn request_cover_flow_covers(
    view: &LibraryView,
    current: usize,
    cover_tx: &mpsc::Sender<(TrackId, PathBuf)>,
    pending: &RefCell<std::collections::HashSet<(TrackId, PathBuf)>>,
) {
    let groups = view.album_groups();
    if groups.is_empty() {
        return;
    }
    let current = current.min(groups.len() - 1);
    // Extract only the covers the carousel can currently show. Walking the
    // whole library here made the selected album wait behind dozens of FFmpeg
    // jobs that were not visible yet.
    let start = current.saturating_sub(2);
    let end = (current + 2).min(groups.len() - 1);
    for group in &groups[start..=end] {
        let Some(id) = cover_flow_track_id(view, group) else {
            continue;
        };
        if view.cover_paths.contains_key(&id) || artwork::fetched_cover(id).is_some() {
            continue;
        }
        let Some(path) = view
            .library
            .track(id)
            .and_then(|track| track.path.as_deref())
            .and_then(media_import::source_path)
        else {
            continue;
        };
        let key = (id, path.clone());
        if pending.borrow().contains(&key) {
            continue;
        }
        pending.borrow_mut().insert(key);
        if cover_tx.send((id, path)).is_err() {
            break;
        }
    }
}

fn request_album_grid_covers(
    view: &LibraryView,
    cover_tx: &mpsc::Sender<(TrackId, PathBuf)>,
    pending: &RefCell<std::collections::HashSet<(TrackId, PathBuf)>>,
    start: usize,
    end: usize,
) {
    // Keep room for playback work and re-evaluate the viewport as each job
    // finishes. A fast scroll must not queue every album it passes.
    let mut available = 2usize.saturating_sub(pending.borrow().len());
    if available == 0 {
        return;
    }
    let groups = view.album_groups();
    for group in groups.iter().skip(start).take(end.saturating_sub(start)) {
        let Some(id) = cover_flow_track_id(view, group) else {
            continue;
        };
        if view.album_cover_paths.contains_key(&id) {
            continue;
        }
        let Some(path) = view
            .library
            .track(id)
            .and_then(|track| track.path.as_deref())
            .and_then(media_import::source_path)
        else {
            continue;
        };
        let key = (id, path.clone());
        if pending.borrow().contains(&key) {
            continue;
        }
        pending.borrow_mut().insert(key);
        if cover_tx.send((id, path)).is_err() {
            break;
        }
        available -= 1;
        if available == 0 {
            break;
        }
    }
}

fn request_artist_album_covers(
    view: &LibraryView,
    cover_tx: &mpsc::Sender<(TrackId, PathBuf)>,
    pending: &RefCell<std::collections::HashSet<(TrackId, PathBuf)>>,
) {
    if view.presentation != view::LibraryPresentation::Artists {
        return;
    }
    let mut available = 2usize.saturating_sub(pending.borrow().len());
    if available == 0 {
        return;
    }
    let groups = artist_groups(view);
    let Some(group) = groups.get(view.artist_group_index) else {
        return;
    };
    let artist_rows: std::collections::HashSet<_> = group.rows.iter().copied().collect();
    for album in view.album_groups().iter() {
        if album.key.0.is_empty() {
            continue;
        }
        let Some(row) = album
            .rows
            .iter()
            .copied()
            .find(|row| artist_rows.contains(row))
        else {
            continue;
        };
        let Some(id) = view.track_at(row as i32) else {
            continue;
        };
        if view.album_cover_paths.contains_key(&id) {
            continue;
        }
        let Some(track) = view.library.track(id) else {
            continue;
        };
        if album_artwork::primary(&album_artwork::AlbumRef::from_track(track)).is_some() {
            continue;
        }
        let Some(path) = track.path.as_deref().and_then(media_import::source_path) else {
            continue;
        };
        let key = (id, path.clone());
        if pending.borrow().contains(&key) {
            continue;
        }
        pending.borrow_mut().insert(key);
        if cover_tx.send((id, path)).is_err() {
            break;
        }
        available -= 1;
        if available == 0 {
            break;
        }
    }
}

fn cover_flow_index_for_row(view: &LibraryView, row: i32) -> Option<usize> {
    let row = usize::try_from(row).ok()?;
    view.album_groups()
        .iter()
        .position(|group| group.rows.contains(&row))
}

fn play_album_group(
    window: &AppWindow,
    view: &LibraryView,
    player: &Player,
    group: &view::AlbumGroup,
    track_index: usize,
    shuffle: bool,
) {
    let result = view.queue_for_rows(&group.rows, track_index);
    match result {
        Ok((queue, selected)) => {
            if shuffle {
                player.set_shuffle(true);
            }
            match player.set_queue_at(queue, selected) {
                Ok(()) => player.play(),
                Err(error) => window.set_message(error.to_string().into()),
            }
        }
        Err(error) => window.set_message(error.to_string().into()),
    }
}

/// Pick and append one local mix batch for the track that is ending. Returns
/// the number of queue entries actually appended. This never edits metadata or
/// saved playlists.
fn extend_queue_with_mix(
    view: &LibraryView,
    player: &Player,
    seed: TrackId,
    seen: &mut HashSet<TrackId>,
) -> usize {
    let mix_tracks: Vec<eternal_core::MixTrack> = view
        .library
        .tracks
        .values()
        .filter_map(|track| {
            track.path.as_deref().and_then(media_import::source_path)?;
            if track.media.disabled == Some(true) {
                return None;
            }
            let artist = track.artist.clone().unwrap_or_default();
            let explicit = track.explicit == Some(true)
                || (track.explicit.is_none()
                    && eternal_core::explicit::known_explicit_title_artist(
                        track.display_name(),
                        &artist,
                    ));
            Some(eternal_core::MixTrack {
                track_id: track.track_id.0,
                artist,
                album: track.album.clone().unwrap_or_default(),
                genre: track.genre.clone(),
                year: track.year,
                rating: track.rating,
                play_count: track.play_count.unwrap_or(0),
                skip_count: track.skip_count.unwrap_or(0),
                explicit,
                available: true,
            })
        })
        .collect();
    let mut exclude: Vec<u64> = seen.iter().map(|id| id.0).collect();
    exclude.push(seed.0);
    let seed_value = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or(0)
        ^ seed.0;
    let picks = eternal_core::select_mix(
        &mix_tracks,
        &eternal_core::MixRequest {
            seed_tracks: vec![seed.0],
            count: 5,
            exclude,
            exclude_explicit: false,
            seed: seed_value,
        },
    );
    let ids: Vec<TrackId> = picks.iter().map(|pick| TrackId(pick.track_id)).collect();
    let items = view.queue_items_for_library(&ids);
    let added = items.len();
    if added > 0 {
        player.queue_append(items);
        for id in ids {
            seen.insert(id);
        }
    }
    added
}

/// Keep a user-chosen window frame while a library surface changes shape.
///
/// Slint's layout pass can otherwise grow a normal window to the preferred
/// width of the table or column browser. The frame belongs to the user, so the
/// layout is allowed to clip or reflow inside it, never to resize it.
fn refresh_preserving_frame(window: &AppWindow, view: &LibraryView) {
    let size = window.window().size();
    let position = window.window().position();
    refresh(window, view);
    if window.window().size() != size {
        let _ = window.window().set_size(size);
    }
    if window.window().position() != position {
        let _ = window.window().set_position(position);
    }
}

/// Refresh only the folded album panel: its title, palette and tracks.
///
/// Selecting a card does not change any album's cover, artist, year, playing
/// state or track count, so rebuilding the whole grid model there threw away
/// and re-uploaded every cover for a one-row selection change. On a large
/// library that could show a frame with blank card images. The full `refresh`
/// is still used when the filter, sort or selection model actually changes.
fn refresh_album_grid_panel(window: &AppWindow, view: &LibraryView) {
    let groups = view.album_groups();
    let current = if groups.is_empty() {
        0
    } else {
        view.album_grid_index.min(groups.len() - 1)
    };
    let current_group = groups.get(current);
    window.set_album_grid_current(current as i32);
    publish_album_grid_selected(window, view, current_group);
    let album_lava: Vec<slint::Color> = current_group
        .and_then(|group| cover_flow_track_id(view, group))
        .and_then(|id| view.album_cover_accents.get(&id))
        .map(|accent| {
            accent
                .palette
                .iter()
                .map(|colour| slint::Color::from_rgb_u8(colour[0], colour[1], colour[2]))
                .collect()
        })
        .unwrap_or_default();
    window.set_album_lava_palette(Rc::new(VecModel::from(album_lava)).into());
    window.set_album_grid_title(
        current_group
            .map(|group| group.title.clone())
            .unwrap_or_default()
            .into(),
    );
    window.set_album_grid_artist(
        current_group
            .map(|group| album_artist_label(&group.artist, group.year))
            .unwrap_or_default()
            .into(),
    );
    let (tracks, tracks_height) = album_grid_tracks(
        &groups,
        current,
        view,
        window.get_playing_row(),
        window.get_selected_row(),
        window.get_text_scale(),
    );
    // The row model first, then the height it occupies. Reversing these let a
    // repaint use the new height with the previous album's rows, leaving the
    // bottom of the panel empty.
    window.set_album_grid_tracks(Rc::new(VecModel::from(tracks)).into());
    window.set_album_grid_tracks_height(tracks_height);
}

fn refresh(window: &AppWindow, view: &LibraryView) {
    thread_local! {
        static LAST_TABLE_SIG: std::cell::Cell<u64> = std::cell::Cell::new(0);
    }
    fn table_sig(view: &LibraryView, override_sig: u64) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        override_sig.hash(&mut h);
        crate::feature_billing_marker().hash(&mut h);
        view.presentation.tab_index().hash(&mut h);
        view.visible.len().hash(&mut h);
        view.visible.first().hash(&mut h);
        view.visible.last().hash(&mut h);
        view.effective_sort_column().hash(&mut h);
        view.effective_sort_ascending().hash(&mut h);
        view.album_filter.active_count().hash(&mut h);
        view.active_playlist_id().hash(&mut h);
        view.selected_source.hash(&mut h);
        // sample visible tracks to catch in-place metadata/play-count/rating changes
        let step = (view.visible.len() / 32).max(1);
        for id in view.visible.iter().step_by(step) {
            id.hash(&mut h);
            if let Some(t) = view.library.track(*id) {
                t.name.hash(&mut h);
                t.artist.hash(&mut h);
                t.album.hash(&mut h);
                t.rating.hash(&mut h);
                t.play_count.hash(&mut h);
                t.skip_count.hash(&mut h);
                t.explicit.hash(&mut h);
                t.media.disabled.hash(&mut h);
            }
        }
        h.finish()
    }
    let credit_overrides = crate::artist_credit_overrides();
    let override_sig = {
        use std::hash::{Hash, Hasher};
        let mut entries: Vec<_> = credit_overrides.iter().collect();
        entries.sort_by_key(|(key, _)| key.as_str());
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        if let Ok(bytes) = serde_json::to_vec(&entries) {
            bytes.hash(&mut hasher);
        }
        hasher.finish()
    };
    let sig = table_sig(view, override_sig);
    let rows_changed = LAST_TABLE_SIG.with(|c| {
        let prev = c.get();
        if prev == sig {
            false
        } else {
            c.set(sig);
            true
        }
    });

    // The sidebar derives from the view rather than holding its own copy of the
    // selection. Without this, a source click rebuilt the table but left the
    // sidebar believing the previous source was current - and the next repaint
    // re-fired that belief, sending the library back to where it came from.
    window.set_selected_source(match view.presentation {
        view::LibraryPresentation::Albums
        | view::LibraryPresentation::Artists
        | view::LibraryPresentation::Genres => -1,
        view::LibraryPresentation::Playlists => {
            if view.active_playlist_id().is_some() {
                view.selected_source as i32
            } else {
                -1
            }
        }
        view::LibraryPresentation::Songs => 0,
    });
    if rows_changed {
        let rows: Vec<ModelRc<SharedString>> = view
            .visible
            .iter()
            .filter_map(|id| view.library.track(*id))
            .enumerate()
            .map(|(index, t)| {
                let time = t
                    .duration_ms
                    .map(|v| format!("{}:{:02}", v / 60000, v / 1000 % 60))
                    .unwrap_or_default();
                // The first cell is the play status column: the visible position, which
                // the table replaces with the player's mark while that row plays.
                // The second is the checked mark; the original keeps the two apart.
                let number = if view.presentation == view::LibraryPresentation::Playlists
                    && view.effective_sort_column() == 0
                {
                    (index + 1).to_string()
                } else {
                    String::new()
                };
                // The background checker owns this answer. Statting every visible
                // row here made each repaint wake the library's drive, and a sleeping
                // or unplugged volume looked exactly like a deleted file.
                let number = match view.availability_of(t.track_id) {
                    availability::State::Gone | availability::State::Offline => {
                        if number.is_empty() {
                            "!".into()
                        } else {
                            format!("{number} !")
                        }
                    }
                    _ => number,
                };
                let checked = if t.media.disabled == Some(true) {
                    ""
                } else {
                    "✓"
                };
                let display_credit = |raw: &str, title: &str, album: &str| {
                    let key = eternal_sync::artist_credit_key(raw, title, album);
                    credit_overrides
                        .get(&key)
                        .map(crate::credit_display)
                        .unwrap_or_else(|| crate::credit_display(&ArtistCredits::from_local(raw)))
                };
                let performers = ArtistCredits::from_local(t.artist.as_deref().unwrap_or_default());
                let album_artist = crate::credit_display(&ArtistCredits::from_album_artist(
                    t.album_artist.as_deref().unwrap_or_default(),
                    &performers,
                ));
                let values: Vec<SharedString> = [
                    number,
                    checked.to_owned(),
                    t.display_name().to_owned(),
                    time,
                    display_credit(
                        t.artist.as_deref().unwrap_or_default(),
                        t.display_name(),
                        t.display_album(),
                    ),
                    t.album.clone().unwrap_or_default(),
                    t.genre.clone().unwrap_or_default(),
                    String::new(),
                    t.play_count.map(|n| n.to_string()).unwrap_or_default(),
                    album_artist,
                    t.composer.clone().unwrap_or_default(),
                    t.year.map(|year| year.to_string()).unwrap_or_default(),
                    t.kind.clone().unwrap_or_default(),
                    table_format(t),
                    t.bit_rate_kbps
                        .map(|value| format!("{value} kbps"))
                        .unwrap_or_default(),
                    t.sample_rate_hz
                        .map(|value| format!("{:.1} kHz", value as f32 / 1000.0))
                        .unwrap_or_default(),
                    t.bit_depth
                        .map(|value| format!("{value} bit"))
                        .unwrap_or_default(),
                    t.channels
                        .map(|value| format!("{value} ch"))
                        .unwrap_or_default(),
                    t.size_bytes
                        .map(crate::get_info::format_file_size)
                        .unwrap_or_default(),
                    table_date(t.date_added.as_deref()),
                    table_date(t.date_modified.as_deref()),
                    t.track_number
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    t.disc_number
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    t.grouping.clone().unwrap_or_default(),
                    t.comment.clone().unwrap_or_default(),
                    match t.media.is_compilation() {
                        Ok(Some(true)) => "Yes".to_owned(),
                        Ok(Some(false)) => "No".to_owned(),
                        _ => String::new(),
                    },
                    t.skip_count
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    table_date(t.skip_date_utc.as_deref()),
                    table_date(t.play_date_utc.as_deref()),
                    table_rating(t.album_rating),
                    t.path
                        .as_deref()
                        .and_then(media_import::source_path)
                        .map(|path| path.display().to_string())
                        .unwrap_or_default(),
                ]
                .into_iter()
                .map(SharedString::from)
                .collect();
                Rc::new(VecModel::from(values)).into()
            })
            .collect();
        window.set_rows(Rc::new(VecModel::from(rows)).into());
        let row_explicit: Vec<bool> = view
            .visible
            .iter()
            .filter_map(|id| view.library.track(*id))
            .map(|track| {
                track.explicit == Some(true)
                    || (track.explicit.is_none()
                        && eternal_core::explicit::known_explicit_title_artist(
                            track.name.as_deref().unwrap_or_default(),
                            track.artist.as_deref().unwrap_or_default(),
                        ))
            })
            .collect();
        window.set_row_explicit(Rc::new(VecModel::from(row_explicit)).into());
        let row_artworks: Vec<slint::Image> = if view.presentation
            == view::LibraryPresentation::Playlists
            && view.active_playlist_id().is_some()
        {
            view.visible
                .iter()
                .map(|id| {
                    view.album_cover_paths
                        .get(id)
                        .and_then(Option::as_ref)
                        .cloned()
                        .or_else(|| {
                            view.library.track(*id).and_then(|track| {
                                album_artwork::primary(&album_artwork::AlbumRef::from_track(track))
                            })
                        })
                        .map(|path| playlist_row_image(&path))
                        .unwrap_or_default()
                })
                .collect()
        } else {
            Vec::new()
        };
        window.set_row_artworks(Rc::new(VecModel::from(row_artworks)).into());
        let ratings: Vec<i32> = view
            .visible
            .iter()
            .map(|id| {
                view.library
                    .track(*id)
                    .and_then(|track| track.rating)
                    .map_or(0, |rating| i32::from(rating.min(100) / 20))
            })
            .collect();
        window.set_rating_stars(Rc::new(VecModel::from(ratings)).into());
    }
    window.set_library_view(view.presentation.tab_index());
    window.set_artist_all_credits(view.artist_all_credits);
    window.set_view_title(view.title().into());
    window.set_album_filter_count(view.album_filter.active_count() as i32);
    window.set_album_sort_label(album_sort_label(view.album_sort).into());
    window.set_album_sort_ascending(!view.album_sort_descending);
    window.set_playlist_library_visible(
        view.presentation == view::LibraryPresentation::Playlists
            && view.active_playlist_id().is_none(),
    );
    window.set_playlist_library_items(Rc::new(VecModel::from(playlist_library_items(view))).into());
    refresh_playlist_hero(window, view);
    let count = if view.presentation == view::LibraryPresentation::Albums {
        view.album_groups()
            .iter()
            .map(|group| group.rows.len())
            .sum()
    } else {
        view.visible.len()
    };
    window.set_summary(
        match view.presentation {
            view::LibraryPresentation::Albums => {
                let albums = view.album_count();
                format!(
                    "{albums} album{} \u{00b7} {count} song{}",
                    if albums == 1 { "" } else { "s" },
                    if count == 1 { "" } else { "s" },
                )
            }
            view::LibraryPresentation::Artists => {
                let artists = view.artist_count();
                format!(
                    "{artists} artist{} \u{00b7} {count} song{}",
                    if artists == 1 { "" } else { "s" },
                    if count == 1 { "" } else { "s" },
                )
            }
            view::LibraryPresentation::Genres => {
                let genres = view.genre_count();
                format!(
                    "{genres} genre{} \u{00b7} {count} song{}",
                    if genres == 1 { "" } else { "s" },
                    if count == 1 { "" } else { "s" },
                )
            }
            view::LibraryPresentation::Playlists if view.active_playlist_id().is_none() => {
                let playlists = playlist_library_items(view).len();
                format!(
                    "{playlists} playlist{}",
                    if playlists == 1 { "" } else { "s" },
                )
            }
            _ => format!("{count} {}", if count == 1 { "song" } else { "songs" }),
        }
        .into(),
    );
    let cover_flow = view.cover_flow
        && !matches!(
            view.presentation,
            view::LibraryPresentation::Artists | view::LibraryPresentation::Genres
        );
    window.set_cover_flow(cover_flow);
    if cover_flow {
        let groups = view.album_groups();
        let current = if groups.is_empty() {
            0
        } else {
            view.cover_flow_index.min(groups.len() - 1)
        };
        let current_group = groups.get(current);
        window.set_cover_flow_current(current as i32);
        window.set_cover_flow_title(
            current_group
                .map(|group| group.title.clone())
                .unwrap_or_default()
                .into(),
        );
        window.set_cover_flow_artist(
            current_group
                .map(|group| group.artist.clone())
                .unwrap_or_default()
                .into(),
        );
        window.set_cover_flow_items(
            Rc::new(VecModel::from(cover_flow_items(view, &groups, current))).into(),
        );
        window.set_cover_flow_tracks(
            Rc::new(VecModel::from(cover_flow_tracks(&groups, current, view))).into(),
        );
    } else {
        window.set_cover_flow_items(Rc::new(VecModel::from(Vec::<CoverFlowItem>::new())).into());
        window.set_cover_flow_tracks(Rc::new(VecModel::from(Vec::<CoverFlowTrack>::new())).into());
    }
    let album_grid = view.presentation == view::LibraryPresentation::Albums && !cover_flow;
    if album_grid {
        sync_album_grid(window, view, None);
        refresh_album_grid_panel(window, view);
    } else {
        window.set_album_lava_palette(Rc::new(VecModel::from(Vec::<slint::Color>::new())).into());
        ALBUM_GRID_STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.model.set_vec(Vec::<AlbumGridItem>::new());
            state.start = 0;
            state.end = 0;
            state.total = 0;
            state.attached = false;
        });
        window.set_album_grid_total_items(0);
        window.set_album_grid_window_start(0);
        window.set_album_grid_items(Rc::new(VecModel::from(Vec::<AlbumGridItem>::new())).into());
        window.set_album_grid_tracks(Rc::new(VecModel::from(Vec::<AlbumGridTrack>::new())).into());
        window.set_album_grid_tracks_height(0.0);
    }
    let grouped = matches!(
        view.presentation,
        view::LibraryPresentation::Artists | view::LibraryPresentation::Genres
    ) && !cover_flow;
    if grouped {
        let groups = match view.presentation {
            view::LibraryPresentation::Artists => (*artist_groups(view)).clone(),
            _ => named_groups(view, "Unknown Genre", |track| track.genre.as_deref()),
        };
        let artist_mode = view.presentation == view::LibraryPresentation::Artists;
        let focused = if artist_mode {
            view.artist_group_index
        } else {
            view.genre_group_index
        };
        let current = if groups.is_empty() {
            0
        } else {
            focused.min(groups.len() - 1)
        };
        let count = groups
            .get(current)
            .map(|group| group.rows.len())
            .unwrap_or(0);
        let current_group = groups.get(current);
        window.set_group_browser_current(current as i32);
        window.set_group_browser_artist_query(view.artist_query.clone().into());
        window.set_group_browser_title(
            current_group
                .map(|group| group.title.clone())
                .unwrap_or_default()
                .into(),
        );
        window.set_group_browser_subtitle(
            format!("{count} song{}", if count == 1 { "" } else { "s" }).into(),
        );
        window.set_group_browser_profile_visible(artist_mode);
        let profile = current_group.and_then(|group| view.artist_profiles.get(&group.title));
        let portrait = current_group
            .and_then(|group| view.artist_portraits.get(&group.title))
            .cloned()
            .flatten()
            .map(|path| artist_portrait_full_image(&path))
            .unwrap_or_default();
        window.set_group_browser_has_portrait(portrait.size().width > 0);
        window.set_group_browser_portrait(portrait);
        let palette = current_group
            .map(|group| artist_lava_palette(view, group))
            .unwrap_or_else(lava::ambient);
        let palette: Vec<slint::Color> = palette
            .iter()
            .map(|colour| slint::Color::from_rgb_u8(colour[0], colour[1], colour[2]))
            .collect();
        window.set_artist_lava_palette(Rc::new(VecModel::from(palette)).into());
        window.set_group_browser_tags(
            profile
                .map(|profile| {
                    let mut tags = profile.tags.join(" \u{00b7} ");
                    if !profile.similar.is_empty() {
                        if !tags.is_empty() {
                            tags.push_str(" \u{00b7} ");
                        }
                        tags.push_str("Similar: ");
                        tags.push_str(&profile.similar.join(", "));
                    }
                    tags
                })
                .unwrap_or_default()
                .into(),
        );
        window.set_group_browser_profile(
            profile
                .map(|profile| {
                    if profile.bio.trim().is_empty() {
                        profile.status.clone()
                    } else {
                        profile.bio.clone()
                    }
                })
                .unwrap_or_default()
                .into(),
        );
        window.set_group_browser_groups(
            Rc::new(VecModel::from(group_entries(&groups, view, artist_mode))).into(),
        );
        window.set_group_browser_tracks(
            Rc::new(VecModel::from(group_tracks(&groups, current, view))).into(),
        );
        window.set_group_browser_top_tracks(
            Rc::new(VecModel::from(top_group_tracks(&groups, current, view))).into(),
        );
        let (collaborations, appears) = current_group
            .map(|group| {
                (
                    tracks_for_rows(view, &artist_collaboration_rows(group, view)),
                    tracks_for_rows(view, &artist_appears_rows(group, view)),
                )
            })
            .unwrap_or_default();
        window.set_group_browser_has_collaborations(!collaborations.is_empty());
        window
            .set_group_browser_collaboration_tracks(Rc::new(VecModel::from(collaborations)).into());
        window.set_group_browser_has_appears_on(!appears.is_empty());
        window.set_group_browser_appears_tracks(Rc::new(VecModel::from(appears)).into());
        let albums = current_group
            .filter(|_| artist_mode)
            .map(|group| artist_album_entries(group, view))
            .unwrap_or_default();
        window.set_group_browser_albums(Rc::new(VecModel::from(albums)).into());
        window.set_group_browser_album_filter_count(view.artist_album_filter.active_count() as i32);
        window.set_group_browser_album_sort_label(
            artist_album_sort_label(view.artist_album_sort).into(),
        );
        window.set_group_browser_album_sort_ascending(!view.artist_album_sort_descending);
    } else {
        window.set_group_browser_groups(Rc::new(VecModel::from(Vec::<GroupEntry>::new())).into());
        window.set_group_browser_tracks(Rc::new(VecModel::from(Vec::<GroupTrack>::new())).into());
        window.set_group_browser_albums(ModelRc::default());
    }
    let browser_visible =
        view.column_browser && view.presentation == view::LibraryPresentation::Songs;
    window.set_column_browser(browser_visible);
    if browser_visible {
        window.set_browser_genres(
            Rc::new(VecModel::from(browser_entries(&view.browser_genres))).into(),
        );
        window.set_browser_artists(
            Rc::new(VecModel::from(browser_entries(&view.browser_artists))).into(),
        );
        window.set_browser_albums(
            Rc::new(VecModel::from(browser_entries(&view.browser_albums))).into(),
        );
        window.set_browser_composers(
            Rc::new(VecModel::from(browser_entries(&view.browser_composers))).into(),
        );
        window.set_browser_groupings(
            Rc::new(VecModel::from(browser_entries(&view.browser_groupings))).into(),
        );
        window.set_browser_genre_selected(browser_selected_index(
            &view.browser_genres,
            &view.browser_genre,
        ));
        window.set_browser_artist_selected(browser_selected_index(
            &view.browser_artists,
            &view.browser_artist,
        ));
        window.set_browser_album_selected(browser_selected_index(
            &view.browser_albums,
            &view.browser_album,
        ));
        window.set_browser_composer_selected(browser_selected_index(
            &view.browser_composers,
            &view.browser_composer,
        ));
        window.set_browser_grouping_selected(browser_selected_index(
            &view.browser_groupings,
            &view.browser_grouping,
        ));
        window.set_browser_show_genres(view.browser_show_genres);
        window.set_browser_show_artists(view.browser_show_artists);
        window.set_browser_show_albums(view.browser_show_albums);
        window.set_browser_show_composers(view.browser_show_composers);
        window.set_browser_show_groupings(view.browser_show_groupings);
        window.set_browser_lead_artists_only(view.browser_lead_artists_only);
    } else {
        window.set_browser_genres(Rc::new(VecModel::from(Vec::<BrowserEntry>::new())).into());
        window.set_browser_artists(Rc::new(VecModel::from(Vec::<BrowserEntry>::new())).into());
        window.set_browser_albums(Rc::new(VecModel::from(Vec::<BrowserEntry>::new())).into());
        window.set_browser_composers(Rc::new(VecModel::from(Vec::<BrowserEntry>::new())).into());
        window.set_browser_groupings(Rc::new(VecModel::from(Vec::<BrowserEntry>::new())).into());
    }
    window.set_selected_row(
        view.row_keys()
            .iter()
            .position(|key| view.selection.contains(*key))
            .map(|row| row as i32)
            .unwrap_or(-1),
    );
    publish_selection(window, view);
    publish_new_popular(window, &view.library);
    window.set_can_play(cfg!(feature = "native-ffmpeg") && !view.visible.is_empty());
}

/// The operating system's text-size zoom, as a multiplier.
///
/// Windows keeps the accessibility "Text size" setting (100-225 %) in the
/// current user's hive, separate from display scaling. Display scaling is
/// already honoured, because the process is per-monitor DPI aware and the
/// interface is laid out in logical pixels; the text size is not, because the
/// interface embeds its own fonts at fixed sizes. A value that cannot be read
/// means the normal size, which is what the setting means when it is absent.
#[cfg(windows)]
fn os_text_scale() -> f32 {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let subkey: Vec<u16> = "Software\\Microsoft\\Accessibility"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value: Vec<u16> = "TextScaleFactor"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: every pointer refers to a live local buffer, and `size` starts as
    // that buffer's length and is written back with the bytes filled.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    if status != 0 || !(50..=225).contains(&data) {
        return 1.0;
    }
    (data as f32 / 100.0).clamp(1.0, 2.25)
}

#[cfg(not(windows))]
fn os_text_scale() -> f32 {
    1.0
}

fn display_build_date(iso: &str) -> String {
    let mut parts = iso.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return iso.to_owned();
    };
    let month = match month.parse::<usize>() {
        Ok(index) if (1..=12).contains(&index) => [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ][index - 1],
        _ => return iso.to_owned(),
    };
    let Ok(day) = day.parse::<u32>() else {
        return iso.to_owned();
    };
    format!("{day} {month} {year}")
}

fn log_startup(started: Instant, stage: &str) {
    diagnostics::log(
        "startup",
        &format!("{stage} at {} ms", started.elapsed().as_millis()),
    );
}

static FEATURE_BILLING_FT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn feature_billing_marker() -> &'static str {
    if FEATURE_BILLING_FT.load(std::sync::atomic::Ordering::Relaxed) {
        "ft."
    } else {
        "feat."
    }
}

fn apply_feature_billing_preference(value: &str) {
    let ft = matches!(value.trim(), "ft." | "ft" | "FT." | "FT");
    FEATURE_BILLING_FT.store(ft, std::sync::atomic::Ordering::Relaxed);
}

/// Format credits for desktop presentation using the current billing style.
/// Stored credits and raw tags stay canonical/unchanged.
pub(crate) fn credit_display(credits: &ArtistCredits) -> String {
    credits.display_credit_with_feature_marker(feature_billing_marker())
}

fn main() -> anyhow::Result<()> {
    let startup_started = Instant::now();
    // One instance per interactive session. A second launch raises the window
    // that already exists and returns before any window is created, so two
    // copies cannot share the remembered state file or the output device.
    #[cfg(windows)]
    let _instance = match eternal_windows::SingleInstance::acquire(eternal_windows::APP_MUTEX)? {
        eternal_windows::SingleInstance::Acquired(guard) => {
            diagnostics::log("instance", "acquired the single-instance lock");
            log_startup(startup_started, "instance ready");
            Some(guard)
        }
        eternal_windows::SingleInstance::AlreadyRunning => {
            // The other instance may still be loading when this one starts, so
            // its window can be a moment away. Wait briefly instead of leaving
            // the operator with no window at all. Observed: a cold first launch
            // took twelve seconds, and the second launch reached this point
            // before the first window existed.
            let mut focused = false;
            for _ in 0..20 {
                if eternal_windows::focus_existing_window("Eternal") {
                    focused = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if focused {
                let self_pid = std::process::id();
                let other_eternal = std::process::Command::new("tasklist")
                    .args(["/FI", "IMAGENAME eq eternal-app.exe", "/FO", "CSV", "/NH"])
                    .output()
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                    .unwrap_or_default();
                let other_live = other_eternal
                    .lines()
                    .filter(|l| l.to_ascii_lowercase().contains("eternal-app.exe"))
                    .any(|l| !l.contains(&format!("\"{self_pid}\"")));
                if other_live {
                    diagnostics::log(
                        "instance",
                        "another instance is running; focused its window",
                    );
                    return Ok(());
                }
                diagnostics::log(
                    "instance",
                    "focused an Eternal window but no other eternal-app.exe process is live; continuing",
                );
            } else {
                // A crashed instance can leave the named mutex object alive until
                // the last stale handle is released, while no window exists. Do not
                // strand the user in that state; continue without the guard.
                diagnostics::log(
                "instance",
                "another instance reported but no window found; continuing without single-instance guard",
            );
            }
            None
        }
    };
    // The window manager has to know that the application scales its own
    // sizes, and that has to be settled before the first window exists.
    set_dpi_awareness();
    let window = AppWindow::new()?;
    log_startup(startup_started, "window created");
    diagnostics::log(
        "build",
        &format!(
            "Eternal {} native-ffmpeg={}",
            env!("CARGO_PKG_VERSION"),
            cfg!(feature = "native-ffmpeg"),
        ),
    );
    if !cfg!(feature = "native-ffmpeg") {
        window.set_message(
            "This build has no audio decoder. Rebuild with scripts\\build.ps1 before playback."
                .into(),
        );
    }
    let notice_timer = Rc::new(slint::Timer::default());
    {
        let weak = window.as_weak();
        let timer = notice_timer.clone();
        window.on_status_notice(move |message| {
            let Some(w) = weak.upgrade() else { return };
            w.set_message(message.clone());
            let weak = weak.clone();
            timer.start(
                slint::TimerMode::SingleShot,
                std::time::Duration::from_secs(3),
                move || {
                    if let Some(w) = weak.upgrade() {
                        if w.get_message() == message {
                            w.set_message("".into());
                        }
                    }
                },
            );
        });
    }
    {
        let weak = window.as_weak();
        window.on_artwork_context_requested(move |at| {
            let Some(w) = weak.upgrade() else { return };
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_entries(
                Rc::new(VecModel::from(vec![
                    ui::MenuEntry {
                        title: "Paste Artwork".into(),
                        id: "paste-info-artwork".into(),
                        enabled: true,
                        checked: false,
                        separator: false,
                        submenu: false,
                    },
                    ui::MenuEntry {
                        title: "Find Artwork Online…".into(),
                        id: "find-info-artwork".into(),
                        enabled: true,
                        checked: false,
                        separator: false,
                        submenu: false,
                    },
                ]))
                .into(),
            );
            w.set_context_open(true);
        });
    }
    // The operating system's text-size zoom, applied to the interface fonts.
    window.set_text_scale(os_text_scale());
    // What the last launch left behind: which library was open, which source was
    // selected. The library itself stays in Apple XML; this only remembers where
    // to find it, so a launch does not start empty every time.
    let remembered = Rc::new(RefCell::new(state::AppState::load()));
    window.set_sync_name(remembered.borrow().sync_library_name().into());
    window.set_sync_auto_start(remembered.borrow().sync_auto_start.unwrap_or(false));
    window.set_sync_login_supported(cfg!(windows));
    window.set_sync_login_start(startup::enabled());
    // Resolve appearance before the accent. Libraries without an explicit
    // appearance start on Eternal Light, including older state files.
    {
        let mut state = remembered.borrow_mut();
        if state.theme.is_none() {
            state.theme = Some(theme::DEFAULT_NEW.into());
        }
        let chosen = theme::normalize(state.theme_choice().unwrap_or(theme::DEFAULT_NEW));
        drop(state);
        apply_theme(&window, chosen);
    }
    // The platform's own accent colour, which the Settings menu can ask for
    // instead of the reference tone.
    let platform_accent = Rc::new(RefCell::new(Some(platform_accent_color())));
    // The stock Fluent widgets take their accent from the platform's system
    // accent colour, which on Windows is the personalization colour - purple on
    // this machine, and not a third-party tone. The classic accent is the
    // traditional Eternal blue tone. Setting the context accent
    // changes the tone only: the widget geometry and behaviour are untouched.
    // The Settings menu offers the platform's own tone as the alternative.
    {
        let state = remembered.borrow();
        let accent = if state.accent_choice() == Some("system") {
            platform_accent.borrow().unwrap_or(REFERENCE_ACCENT)
        } else {
            theme_accent_rgb(&window)
        };
        set_accent_color(accent);
        window.set_accent_choice(
            match state.accent_choice() {
                Some("system") => "system",
                _ => "itunes",
            }
            .into(),
        );
        window.set_show_menu_bar(state.menu_bar_shown());
        window.set_show_album_year(state.show_album_year());
        apply_feature_billing_preference(state.feature_billing_marker());
        window.set_feature_billing(state.feature_billing_marker().into());
        window.set_discord_presence(state.discord_presence.unwrap_or(false));
        window.set_album_lava_choice(state.album_lava_choice().into());
        window.set_winter_frost_choice("off".into());
        let font = state.font_choice().unwrap_or(DEFAULT_FONT).to_owned();
        apply_font(&window, &font);
        window.set_font_choice(font.into());
    }
    window.set_lastfm_configured(lastfm::shared().configured());
    window.set_artist_all_credits(false);
    let discord = Rc::new(RefCell::new(discord_presence::DiscordPresence::new(
        remembered.borrow().discord_presence.unwrap_or(false),
    )));
    let discord_covers = Rc::new(RefCell::new(discord_cover::CoverResolver::new()));

    // Restore the size and the place the window was left at. The sizes are
    // kept in logical pixels, which the window manager applies the same way
    // on every display, so a window remembered on one display is not blown up
    // on another.
    // The place the window was left at is restored straight away: the window
    // manager applies it while the window is being made. The size is applied
    // once the window exists, because a size asked for before that is dropped
    // and the window comes up at the smallest size its contents allow.
    // One decision about where the window goes, taken before it is shown. The
    // planner owns the rectangle; nothing after this moves the window, because a
    // correction after the fact is how a wrong plan survives.
    let planned = {
        let state = remembered.borrow();
        let displays = monitors();
        let saved = saved_geometry(&state, &displays);
        // Logical sizes: the planner scales them by the display it chooses, which
        // is the only place the scale is known before a window exists.
        window_plan::plan_restore(&saved, &displays, (1180, 760), (700, 294))
    };
    let border = {
        // A border recorded at save time is exact; before the first save it is
        // taken from the system metrics of the display the plan chose, so the
        // frame is clamped correctly even on the very first launch.
        match remembered.borrow().window_border {
            Some(border) => border,
            None => {
                let point = match &planned {
                    window_plan::Plan::Place { frame } | window_plan::Plan::Default { frame } => {
                        (frame.x, frame.y)
                    }
                    window_plan::Plan::Maximize { .. } => (0, 0),
                };
                let dpi = monitors()
                    .into_iter()
                    .find(|monitor| {
                        let work = monitor.work;
                        point.0 >= work.x
                            && point.0 < work.right()
                            && point.1 >= work.y
                            && point.1 < work.bottom()
                    })
                    .map(|monitor| monitor.dpi)
                    .unwrap_or(96);
                frame_border(dpi)
            }
        }
    };
    apply_plan(&window, &planned, border);
    window_log(&format!("window plan: {planned:?}"));
    let view = Rc::new(RefCell::new(LibraryView::default()));
    let availability_checker = Rc::new(RefCell::new(availability::Checker::new()));
    // One-step recovery for a relink or a removal. The whole library is kept
    // because removing an explicit playlist member loses membership that a
    // track-only snapshot could not restore.
    let undo = Rc::new(RefCell::new(None::<UndoState>));
    let sync: Rc<RefCell<Option<SyncServer>>> = Rc::new(RefCell::new(None));
    let play_events: Arc<Mutex<Vec<PlayEvent>>> = Arc::new(Mutex::new(Vec::new()));
    // Session continuation preference and the tracks already heard or picked
    // for the active mix. This is intentionally not a saved playlist.
    let mix_enabled = Rc::new(Cell::new(false));
    let mix_seen = Rc::new(RefCell::new(std::collections::HashSet::<TrackId>::new()));
    publish_sync(
        &window,
        &sync,
        None,
        remembered.borrow().sync_lan.unwrap_or(false),
    );
    {
        let state = remembered.borrow();
        let mut view = view.borrow_mut();
        view.presentation =
            view::LibraryPresentation::from_saved(state.library_presentation.as_deref());
        // The column the operator last sorted by is set before the first
        // rebuild, so the first paint is already in that order and the header
        // carries its arrow from the start. A column that is no longer a sort
        // key is not restored: an arrow over a column that cannot sort would
        // claim an order the table is not in.
        let column = state.sort_column.unwrap_or(0);
        view.sort_column = if view::SortColumn::from_index(column).is_some() {
            column
        } else {
            0
        };
        view.sort_ascending = state.sort_ascending.unwrap_or(true);
        view.playlists_expanded = state.playlists_expanded.unwrap_or(false);
    }
    view.borrow_mut().replace(Default::default());
    view.borrow_mut().column_browser = remembered.borrow().column_browser.unwrap_or(false);
    let visible = {
        let state = remembered.borrow();
        let presentation = view.borrow().presentation;
        window.set_show_column_headers(state.show_column_headers.unwrap_or(true));
        apply_table_layout(&window, &state, presentation);
        visible_columns(&state, presentation)
    };
    {
        let mut current = view.borrow_mut();
        if current.sort_column != 0 && !visible.contains(&current.sort_column) {
            current.sort_column = 0;
            current.sort_ascending = true;
            current.rebuild();
        }
    }
    window.set_sort_column(view.borrow().effective_sort_column());
    window.set_sort_ascending(view.borrow().effective_sort_ascending());
    refresh_sources(&window, &view.borrow());
    refresh(&window, &view.borrow());
    window.set_message(
        "Import a library XML file. Your original library and music stay unchanged.".into(),
    );
    #[cfg(windows)]
    let cdda = Some(Arc::new(
        |drive: char| -> anyhow::Result<Box<dyn eternal_core::CddaReader + Send>> {
            Ok(Box::new(eternal_windows::CdromDevice::open(drive)?))
        },
    ) as Arc<CddaOpener>);
    #[cfg(not(windows))]
    let cdda: Option<Arc<CddaOpener>> = None;
    let player = Rc::new(Player::spawn_with_cdda(
        eternal_audio::CpalOutput::new()?,
        cdda,
    ));
    // Covers extracted from the playing file, so the display can show one.
    let artwork = Rc::new(RefCell::new(artwork::ArtworkCache::new()));
    // A saved artwork edit must make the playing track resolve its cover again;
    // the display otherwise keeps the old bitmap until the track changes.
    let cover_refresh = Rc::new(std::cell::Cell::new(false));
    // Cover extraction is deliberately off the UI thread: ffmpeg may have to
    // wake a sleeping drive. A small pool keeps an album grid from filling one
    // row at a time while the visible cards still show placeholders. Receiving
    // from the shared channel is the only serialised step; extraction and
    // thumbnail encoding run in parallel.
    let (cover_tx, cover_rx) = mpsc::channel::<(TrackId, PathBuf)>();
    let (cover_result_tx, cover_result_rx) = mpsc::channel::<(
        TrackId,
        PathBuf,
        Option<PathBuf>,
        Option<PathBuf>,
        Option<artwork_palette::ArtworkAccent>,
    )>();
    let cover_pending = Rc::new(RefCell::new(
        std::collections::HashSet::<(TrackId, PathBuf)>::new(),
    ));
    let cover_rx = Arc::new(Mutex::new(cover_rx));
    for _ in 0..3 {
        let cover_rx = cover_rx.clone();
        let cover_result_tx = cover_result_tx.clone();
        std::thread::spawn(move || loop {
            let job = {
                let receiver = cover_rx.lock().expect("cover receiver poisoned");
                receiver.recv()
            };
            let Ok((track, source)) = job else {
                break;
            };
            let cover = artwork::resolve_cover(track, &source);
            let thumbnail = cover
                .as_deref()
                .and_then(|cover| artwork::cover_thumbnail_at(cover, 256));
            let accent = thumbnail.as_deref().and_then(artwork_palette::from_cover);
            if cover_result_tx
                .send((track, source, cover, thumbnail, accent))
                .is_err()
            {
                break;
            }
        });
    }
    // Artwork colour extraction is also off the UI thread. The path cache means
    // revisiting a song does not decode the same cover again.
    let (palette_tx, palette_rx) = mpsc::channel::<(TrackId, PathBuf)>();
    let (palette_result_tx, palette_result_rx) =
        mpsc::channel::<(TrackId, PathBuf, Option<artwork_palette::ArtworkAccent>)>();
    std::thread::spawn(move || {
        let mut cache = std::collections::HashMap::<
            (PathBuf, Option<std::time::SystemTime>),
            Option<artwork_palette::ArtworkAccent>,
        >::new();
        while let Ok((track, path)) = palette_rx.recv() {
            let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            let accent = *cache
                .entry((path.clone(), stamp))
                .or_insert_with(|| artwork_palette::from_cover(&path));
            if palette_result_tx.send((track, path, accent)).is_err() {
                break;
            }
        }
    });
    let (portrait_tx, portrait_rx) = mpsc::channel::<String>();
    let (portrait_result_tx, portrait_result_rx) = mpsc::channel::<(String, Option<PathBuf>)>();
    std::thread::spawn(move || {
        let source = artist_portraits::shared_audio_db_first();
        while let Ok(artist) = portrait_rx.recv() {
            let path = source
                .lookup(&artist, true)
                .and_then(|portrait| store_artist_portrait(&artist, &portrait));
            if portrait_result_tx.send((artist, path)).is_err() {
                break;
            }
        }
    });
    let (profile_tx, profile_rx) = mpsc::channel::<String>();
    let (profile_result_tx, profile_result_rx) =
        mpsc::channel::<(String, eternal_sync::ArtistProfileReply)>();
    std::thread::spawn(move || {
        while let Ok(artist) = profile_rx.recv() {
            let reply = lastfm::shared().lookup(&artist);
            if profile_result_tx.send((artist, reply)).is_err() {
                break;
            }
        }
    });
    let portrait_pending = Rc::new(RefCell::new(std::collections::HashSet::<String>::new()));
    let profile_pending = Rc::new(RefCell::new(std::collections::HashSet::<String>::new()));
    let info_session = Rc::new(RefCell::new(None::<get_info::InfoSession>));
    let album_info_session = Rc::new(RefCell::new(None::<album_info::AlbumInfoSession>));
    let identify_state: Arc<
        std::sync::Mutex<Option<(Vec<TrackId>, Vec<album_identify::ReleaseCandidate>)>>,
    > = std::sync::Arc::new(std::sync::Mutex::new(None));
    let identify_pending: std::sync::Arc<
        std::sync::Mutex<Option<Result<Vec<album_identify::TrackProposal>, String>>>,
    > = std::sync::Arc::new(std::sync::Mutex::new(None));
    let identify_track_state: std::sync::Arc<
        std::sync::Mutex<Option<(TrackId, Vec<album_identify::RecordingCandidate>)>>,
    > = std::sync::Arc::new(std::sync::Mutex::new(None));
    let identify_track_pending: std::sync::Arc<
        std::sync::Mutex<Option<album_identify::RecordingCandidate>>,
    > = std::sync::Arc::new(std::sync::Mutex::new(None));
    // The artwork editor's pending list for the open Get Info panel. Dropped on
    // dismissal, which is what makes Cancel discard rather than apply.
    let artwork_editor = Rc::new(RefCell::new(None::<artwork_edit::Session>));
    let artwork_jobs = Rc::new(artwork_worker::Worker::new(
        window.as_weak(),
        artwork_editor.clone(),
    ));
    let deferred_artwork_lookup = Rc::new(RefCell::new(None::<(u64, TrackId)>));
    let pending_artwork_confirmation = Rc::new(RefCell::new(None::<artwork_edit::Confirmation>));
    let authorized_artwork_save = Rc::new(RefCell::new(None::<artwork_edit::Confirmation>));
    // The file the library was imported from, kept as the tree it arrived as.
    // `None` until a library is imported: files added without one have nowhere
    // to be written.
    let document = Rc::new(RefCell::new(None::<Document>));

    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_selection_requested(move |row, control, shift, context| {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            if row == -2 {
                if w.get_disc_open() {
                    return;
                }
                let keys = current.row_keys();
                current.selection.select_all(&keys);
                if w.get_selected_row() < 0 && !keys.is_empty() {
                    w.set_selected_row(0);
                }
            } else if row == -3 {
                current.selection.clear();
            } else {
                let keys = current.row_keys();
                current
                    .selection
                    .select(&keys, row, control, shift, context);
            }
            if current.selected_tracks().is_empty() {
                w.set_selected_row(-1);
            }
            publish_selection(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_album_grid_window_requested(move |start, end| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            sync_album_grid(
                &w,
                &current,
                Some((start.max(0) as usize, end.max(0) as usize)),
            );
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_album_grid_album_selected(move |index, control, shift| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let mut current = view.borrow_mut();
            let Some(first) = current.select_album(index, control, shift, false) else {
                return;
            };
            if !current.selected_tracks().is_empty() {
                w.set_selected_row(first);
            }
            publish_selection(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let remembered = remembered.clone();
        window.on_sync_auto_start_changed(move |enabled| {
            let Some(w) = weak.upgrade() else { return };
            let mut updated = remembered.borrow().clone();
            updated.sync_auto_start = Some(enabled);
            if let Err(error) = updated.save_checked() {
                w.set_sync_name_message(format!("Could not save startup choice: {error}").into());
                return;
            }
            *remembered.borrow_mut() = updated;
            w.set_sync_auto_start(enabled);
            w.set_sync_name_message("Sharing startup preference saved.".into());
        });
    }
    {
        let weak = window.as_weak();
        window.on_sync_login_start_changed(move |enabled| {
            let Some(w) = weak.upgrade() else { return };
            match startup::set_enabled(enabled) {
                Ok(()) => {
                    w.set_sync_login_start(enabled);
                    w.set_sync_name_message("Sign-in startup preference saved.".into());
                }
                Err(error) => w.set_sync_name_message(
                    format!("Could not change sign-in startup: {error}").into(),
                ),
            }
        });
    }
    {
        let weak = window.as_weak();
        let remembered = remembered.clone();
        let sync = sync.clone();
        window.on_sync_name_save(move |name| {
            let Some(w) = weak.upgrade() else { return };
            let name = name.trim();
            if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
                w.set_sync_name_message("Use a library name of 1–80 characters.".into());
                return;
            }
            if remembered.borrow().sync_library_name() == name {
                w.set_sync_name_message("Library name is unchanged.".into());
                return;
            }
            let mut updated = remembered.borrow().clone();
            updated.sync_name = Some(name.to_owned());
            if let Err(error) = updated.save_checked() {
                w.set_sync_name_message(format!("Could not save library name: {error}").into());
                return;
            }
            *remembered.borrow_mut() = updated;
            w.set_sync_name(name.into());
            if let Some(server) = sync.borrow().as_ref() {
                server.rename_library(name);
            }
            w.set_sync_name_message(
                "Library name saved. Paired devices see it on their next library refresh.".into(),
            );
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        window.on_sync_lan_changed(move |enabled| {
            let Some(w) = weak.upgrade() else { return };
            if w.get_sync_busy() {
                return;
            }
            let mut updated = remembered.borrow().clone();
            updated.sync_lan = Some(enabled);
            if let Err(error) = updated.save_checked() {
                w.set_sync_message(format!("Could not save LAN sharing: {error}").into());
                w.set_sync_lan_enabled(!enabled);
                return;
            }
            *remembered.borrow_mut() = updated;
            w.set_sync_lan_enabled(enabled);
            if !w.get_sync_running() {
                publish_sync(&w, &sync, None, enabled);
                return;
            }

            // A listener set cannot be changed in place. Restart the host so a
            // disabled LAN route is actually closed and an enabled one is
            // actually opened, rather than merely changing a label.
            w.set_sync_busy(true);
            w.set_sync_message(
                if enabled {
                    "Enabling LAN sharing…"
                } else {
                    "Disabling LAN sharing…"
                }
                .into(),
            );
            let weak = weak.clone();
            let view = view.clone();
            let sync = sync.clone();
            let play_events = play_events.clone();
            let name = remembered.borrow().sync_library_name();
            slint::Timer::single_shot(Duration::from_millis(25), move || {
                let Some(w) = weak.upgrade() else { return };
                // Dropping the old server closes every listener before the new
                // configuration is attempted. If the new bind fails, the saved
                // preference remains and the panel reports the unavailable
                // listener rather than claiming it is active.
                *sync.borrow_mut() = None;
                let result = start_sync_host(&view, &sync, &name, &play_events, enabled);
                w.set_sync_busy(false);
                publish_sync(&w, &sync, result.err(), enabled);
            });
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        window.on_sync_start(move || {
            let Some(w) = weak.upgrade() else { return };
            if w.get_sync_busy() {
                return;
            }
            w.set_sync_busy(true);
            w.set_sync_message("Starting library sharing…".into());
            let weak = weak.clone();
            let view = view.clone();
            let sync = sync.clone();
            let play_events = play_events.clone();
            let name = remembered.borrow().sync_library_name();
            let lan_enabled = sync_lan_enabled(&remembered);
            slint::Timer::single_shot(Duration::from_millis(25), move || {
                let Some(w) = weak.upgrade() else { return };
                let result = start_sync_host(&view, &sync, &name, &play_events, lan_enabled);
                w.set_sync_busy(false);
                publish_sync(&w, &sync, result.err(), lan_enabled);
            });
        });
    }
    {
        let weak = window.as_weak();
        let sync = sync.clone();
        let remembered = remembered.clone();
        window.on_sync_stop(move || {
            let Some(w) = weak.upgrade() else { return };
            if w.get_sync_busy() {
                return;
            }
            w.set_sync_busy(true);
            w.set_sync_message("Stopping library sharing…".into());
            let weak = weak.clone();
            let sync = sync.clone();
            let remembered = remembered.clone();
            slint::Timer::single_shot(Duration::from_millis(25), move || {
                let Some(w) = weak.upgrade() else { return };
                *sync.borrow_mut() = None;
                w.set_sync_busy(false);
                publish_sync(&w, &sync, None, sync_lan_enabled(&remembered));
            });
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        window.on_playlist_expander_toggled({
            let weak = weak.clone();
            let view = view.clone();
            let remembered = remembered.clone();
            move || {
                let Some(w) = weak.upgrade() else { return };
                let expanded = {
                    let mut current = view.borrow_mut();
                    current.playlists_expanded = !current.playlists_expanded;
                    current.playlists_expanded
                };
                remembered.borrow_mut().playlists_expanded = Some(expanded);
                remembered.borrow().save();
                refresh_sources(&w, &view.borrow());
            }
        });
        let pop_player = player.clone();
        window.on_new_popular_highlight_clicked({
            let weak = weak.clone();
            let view = view.clone();
            let player = pop_player.clone();
            move || {
                let Some(w) = weak.upgrade() else { return };
                let ids = {
                    let current = view.borrow();
                    let now = eternal_core::freshness::now();
                    new_popular_snapshot(&current.library, now)
                        .0
                        .map(|album| album.tracks)
                        .unwrap_or_default()
                };
                if !ids.is_empty() {
                    play_library_track_ids(&w, &view.borrow(), &player, &ids);
                }
            }
        });
        window.on_new_popular_row_clicked({
            let weak = weak.clone();
            let view = view.clone();
            move |index| {
                let Some(w) = weak.upgrade() else { return };
                let ids = {
                    let current = view.borrow();
                    let now = eternal_core::freshness::now();
                    new_popular_snapshot(&current.library, now)
                        .1
                        .get(index.max(0) as usize)
                        .map(|album| album.tracks.clone())
                        .unwrap_or_default()
                };
                if !ids.is_empty() {
                    play_library_track_ids(&w, &view.borrow(), &pop_player, &ids);
                }
            }
        });
        window.on_sync_refresh(move || {
            let Some(w) = weak.upgrade() else { return };
            let lan_enabled = sync_lan_enabled(&remembered);
            match start_sync_host(
                &view,
                &sync,
                &remembered.borrow().sync_library_name(),
                &play_events,
                lan_enabled,
            ) {
                Ok(()) => publish_sync(&w, &sync, None, lan_enabled),
                Err(error) => publish_sync(&w, &sync, Some(error), lan_enabled),
            }
        });
    }
    {
        let weak = window.as_weak();
        let sync = sync.clone();
        let remembered = remembered.clone();
        window.on_sync_devices_refresh(move || {
            let Some(w) = weak.upgrade() else { return };
            publish_sync(&w, &sync, None, sync_lan_enabled(&remembered));
        });
    }
    {
        let weak = window.as_weak();
        let sync = sync.clone();
        window.on_sync_diagnostics_export(move || {
            let Some(w) = weak.upgrade() else { return };
            let borrowed = sync.borrow();
            let Some(server) = borrowed.as_ref() else {
                w.set_sync_diagnostics_message(
                    "Start sharing before exporting network diagnostics.".into(),
                );
                return;
            };
            match export_sync_diagnostics(&server.diagnostics()) {
                Ok(path) => w.set_sync_diagnostics_message(
                    format!("Diagnostics written to {}", path.display()).into(),
                ),
                Err(error) => w.set_sync_diagnostics_message(error.into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let sync = sync.clone();
        let remembered = remembered.clone();
        window.on_sync_revoke(move |name| {
            let Some(w) = weak.upgrade() else { return };
            {
                let borrowed = sync.borrow();
                let devices = borrowed
                    .as_ref()
                    .map(SyncServer::devices)
                    .unwrap_or_else(SyncServer::saved_devices);
                for device in devices
                    .into_iter()
                    .filter(|device| device.name == name.as_str())
                {
                    let result = match borrowed.as_ref() {
                        Some(server) => server.revoke_device(&device.id),
                        None => SyncServer::revoke_saved_device(&device.id),
                    };
                    if let Err(error) = result {
                        w.set_sync_message(
                            format!("Could not remove device access: {error}").into(),
                        );
                        return;
                    }
                }
            }
            publish_sync(&w, &sync, None, sync_lan_enabled(&remembered));
        });
    }

    {
        let weak = window.as_weak();
        let view = view.clone();
        let session = info_session.clone();
        let jobs = artwork_jobs.clone();
        window.on_open_info(move || {
            let Some(w) = weak.upgrade() else { return };
            let view = view.borrow();
            let Some(opened) = get_info::InfoSession::open(&view, w.get_selected_row()) else {
                w.set_message("Select a song to view its information.".into());
                return;
            };
            if get_info::populate(&w, &view, &opened) {
                // The editor works on the same file the panel is showing, and
                // starts from what that file carries.
                let track = view.library.track(opened.current());
                let source = track
                    .and_then(|track| track.path.as_deref())
                    .and_then(media_import::source_path);
                let album = track.map(album_artwork::AlbumRef::from_track);
                jobs.open(source, album);
                *session.borrow_mut() = Some(opened);
                w.set_get_info_open(true);
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let session = info_session.clone();
        let editor = artwork_editor.clone();
        let jobs = artwork_jobs.clone();
        window.on_navigate_info(move |delta| {
            let Some(w) = weak.upgrade() else { return };
            if jobs.busy() {
                w.set_info_artwork_status(
                    "Wait for artwork preparation, or cancel it before changing songs.".into(),
                );
                return;
            }
            if editor
                .borrow()
                .as_ref()
                .is_some_and(artwork_edit::Session::is_dirty)
            {
                w.set_info_artwork_status(
                    "Save or cancel artwork changes before moving to another song.".into(),
                );
                w.set_message(
                    "Save or cancel artwork changes before moving to another song.".into(),
                );
                return;
            }
            let mut session = session.borrow_mut();
            let Some(current) = session.as_mut() else {
                return;
            };
            if !current.navigate(delta) {
                return;
            }
            if !get_info::populate(&w, &view.borrow(), current) {
                drop(session);
                w.set_get_info_open(false);
                return;
            }
            let track = view.borrow().library.track(current.current()).cloned();
            let source = track
                .as_ref()
                .and_then(|track| track.path.as_deref())
                .and_then(media_import::source_path);
            let album = track.as_ref().map(album_artwork::AlbumRef::from_track);
            jobs.open(source, album);
        });
    }

    {
        let session = info_session.clone();
        let editor = artwork_editor.clone();
        let pending_confirmation = pending_artwork_confirmation.clone();
        let authorized_save = authorized_artwork_save.clone();
        let jobs = artwork_jobs.clone();
        window.on_info_closed(move || {
            jobs.cancel(false);
            *pending_confirmation.borrow_mut() = None;
            *authorized_save.borrow_mut() = None;
            // A dismissal discards: dropping the session drops its edits and
            // its scratch copies, and nothing was written.
            *editor.borrow_mut() = None;
            *session.borrow_mut() = None;
        });
    }
    {
        let session = album_info_session.clone();
        window.on_album_info_closed(move || {
            *session.borrow_mut() = None;
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let session = album_info_session.clone();
        let document = document.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        window.on_album_info_accepted(move || {
            let Some(w) = weak.upgrade() else { return };
            let edit = match album_info::metadata_edit(&w.get_album_info_data()) {
                Ok(edit) => edit,
                Err(error) => {
                    w.set_album_info_status(error.into());
                    w.set_album_info_error(true);
                    return;
                }
            };
            let changed = {
                let borrowed = session.borrow();
                let Some(session) = borrowed.as_ref() else {
                    return;
                };
                let mut current = view.borrow_mut();
                match album_info::apply(&mut current, session, &edit) {
                    Ok(changed) => changed,
                    Err(error) => {
                        w.set_album_info_status(error.into());
                        w.set_album_info_error(true);
                        return;
                    }
                }
            };
            if changed {
                if !save_library(&w, &view, &document) {
                    return;
                }
                publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                refresh(&w, &view.borrow());
                w.set_album_info_status("Album metadata saved to the Eternal library.".into());
                w.set_album_info_error(false);
                w.set_message("Album metadata saved to the Eternal library.".into());
            }
            w.set_album_info_open(false);
            *session.borrow_mut() = None;
        });
    }
    {
        let identify_state = identify_state.clone();
        let identify_track_state = identify_track_state.clone();
        let identify_track_pending = identify_track_pending.clone();
        let identify_pending = identify_pending.clone();
        window.on_identify_closed(move || {
            *identify_state.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *identify_track_state
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            *identify_pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
        });
    }
    {
        let weak = window.as_weak();
        let identify_pending = identify_pending.clone();
        let identify_track_pending = identify_track_pending.clone();
        window.on_identify_select(move |idx| {
            if let Some(w) = weak.upgrade() {
                w.set_identify_selected(idx);
                *identify_pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *identify_track_pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                w.set_identify_status("Candidate selected. Click Apply to preview/apply.".into());
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let identify_state = identify_state.clone();
        let identify_track_state = identify_track_state.clone();
        let identify_track_pending = identify_track_pending.clone();
        let identify_pending = identify_pending.clone();
        let document = document.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        window.on_identify_apply(move || {
            let Some(w) = weak.upgrade() else { return; };
            // Track identify mode: preview then apply selected recording candidate.
            let track_mode = {
                let borrowed = identify_track_state.lock().unwrap_or_else(|e| e.into_inner());
                borrowed.clone()
            };
            if let Some((track_id, candidates)) = track_mode {
                let selected = w.get_identify_selected();
                if selected < 0 {
                    w.set_identify_status("Select a recording candidate first.".into());
                    return;
                }
                let Some(candidate) = candidates.get(selected as usize).cloned() else {
                    w.set_identify_status("Selected candidate is no longer available.".into());
                    return;
                };
                let pending_track = identify_track_pending.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if pending_track.as_ref().map(|p| p.id.as_str()) != Some(candidate.id.as_str()) {
                    let (cur_title, cur_artist, cur_album) = {
                        let current = view.borrow();
                        current.library.track(track_id).map(|t| {
                            (t.name.clone().unwrap_or_default(), t.artist.clone().unwrap_or_default(), t.album.clone().unwrap_or_default())
                        }).unwrap_or_default()
                    };
                    *identify_track_pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(candidate.clone());
                    w.set_identify_status(format!("Preview: {cur_title} -> {} | {} -> {} | {} -> {}. Click Apply again to save.", candidate.title, cur_artist, candidate.artist, cur_album, candidate.album).into());
                    return;
                }
                let changed = {
                    let mut current = view.borrow_mut();
                    let Some(track) = current.library.track(track_id).cloned() else {
                        w.set_identify_status("Track no longer exists.".into());
                        return;
                    };
                    let edit = eternal_core::model::TrackMetadataEdit {
                        name: Some(candidate.title.clone()),
                        artist: Some(candidate.artist.clone()),
                        album: Some(candidate.album.clone()),
                        album_artist: Some(candidate.album_artist.clone()),
                        composer: track.composer.clone(),
                        grouping: track.grouping.clone(),
                        comment: track.comment.clone(),
                        genre: track.genre.clone(),
                        year: candidate.year.or(track.year),
                        track_number: candidate.track_number.or(track.track_number),
                        disc_number: candidate.disc_number.or(track.disc_number),
                        compilation: track.media.compilation,
                        explicit: eternal_core::model::ExplicitEdit::Unchanged,
                        alternate_titles: None,
                    };
                    let mut changed = match current.library.set_track_metadata(track_id, &edit) {
                        Ok(updated) => updated,
                        Err(e) => {
                            w.set_identify_status(format!("Metadata apply failed: {e}").into());
                            return;
                        }
                    };
                    let mut date_changed = false;
                    if let Some(date) = candidate.release_date.as_deref() {
                        if let Some(track) = current.library.tracks.get_mut(&track_id) {
                            if track.release_date.as_deref() != Some(date) {
                                track.release_date = Some(date.to_owned());
                                date_changed = true;
                            }
                        }
                    }
                    if date_changed {
                        current.library.revision = current.library.revision.saturating_add(1);
                        changed = true;
                    }
                    if changed {
                        refresh_smart_playlists(&mut current.library);
                        current.rebuild();
                    }
                    changed
                };
                if changed {
                    if !save_library(&w, &view, &document) {
                        return;
                    }
                    publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                    refresh(&w, &view.borrow());
                }
                *identify_track_state.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *identify_track_pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
                w.set_identify_open(false);
                w.invoke_status_notice(if changed { "Track metadata updated from MusicBrainz.".into() } else { "No metadata changes were needed.".into() });
                return;
            }
            let pending = identify_pending.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(result) = pending {
                match result {
                    Ok(proposals) => {
                        if proposals.is_empty() {
                            w.set_identify_status("No tracks could be mapped to this release (check track numbers/titles).".into());
                            return;
                        }
                        let mut changed_count = 0usize;
                        {
                            let mut current = view.borrow_mut();
                            for p in &proposals {
                                let edit = eternal_core::model::TrackMetadataEdit {
                                    name: Some(p.proposed_title.clone()),
                                    artist: Some(p.proposed_artist.clone()),
                                    album: Some(p.proposed_album.clone()),
                                    album_artist: Some(p.proposed_album_artist.clone()),
                                    composer: current.library.track(p.track_id).and_then(|t| t.composer.clone()),
                                    grouping: current.library.track(p.track_id).and_then(|t| t.grouping.clone()),
                                    comment: current.library.track(p.track_id).and_then(|t| t.comment.clone()),
                                    genre: current.library.track(p.track_id).and_then(|t| t.genre.clone()),
                                    year: p.proposed_year.or_else(|| current.library.track(p.track_id).and_then(|t| t.year)),
                                    track_number: p.proposed_track_number.or_else(|| current.library.track(p.track_id).and_then(|t| t.track_number)),
                                    disc_number: p.proposed_disc_number.or_else(|| current.library.track(p.track_id).and_then(|t| t.disc_number)),
                                    compilation: current.library.track(p.track_id).and_then(|t| t.media.compilation),
                                    explicit: eternal_core::model::ExplicitEdit::Unchanged,
                                    alternate_titles: None,
                                };
                                let updated = matches!(
                                    current.library.set_track_metadata(p.track_id, &edit),
                                    Ok(true)
                                );
                                let date_changed = p
                                    .proposed_release_date
                                    .as_deref()
                                    .is_some_and(|date| {
                                        current
                                            .library
                                            .tracks
                                            .get_mut(&p.track_id)
                                            .is_some_and(|track| {
                                                if track.release_date.as_deref() == Some(date) {
                                                    false
                                                } else {
                                                    track.release_date = Some(date.to_owned());
                                                    true
                                                }
                                            })
                                    });
                                if date_changed {
                                    current.library.revision =
                                        current.library.revision.saturating_add(1);
                                }
                                if updated || date_changed {
                                    changed_count += 1;
                                }
                            }
                            if changed_count > 0 {
                                refresh_smart_playlists(&mut current.library);
                                current.rebuild();
                            }
                        }
                        if changed_count > 0 {
                            if !save_library(&w, &view, &document) {
                                return;
                            }
                            publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                            refresh(&w, &view.borrow());
                        }
                        *identify_state.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        w.set_identify_open(false);
                        w.invoke_status_notice(format!("Applied MusicBrainz metadata to {changed_count} track(s).").into());
                        return;
                    }
                    Err(e) => {
                        w.set_identify_status(format!("Metadata fetch failed: {e}").into());
                        return;
                    }
                }
            }

            let selected = w.get_identify_selected();
            if selected < 0 {
                w.set_identify_status("Select a release candidate first.".into());
                return;
            }
            let (ids, candidate) = {
                let borrowed = identify_state.lock().unwrap_or_else(|e| e.into_inner());
                let Some(state) = borrowed.as_ref() else {
                    w.set_identify_status("No identify session is open.".into());
                    return;
                };
                let Some(candidate) = state.1.get(selected as usize).cloned() else {
                    w.set_identify_status("Selected candidate is no longer available.".into());
                    return;
                };
                (state.0.clone(), candidate)
            };
            let tracks: Vec<eternal_core::model::Track> = {
                let current = view.borrow();
                ids.iter().filter_map(|id| current.library.track(*id).cloned()).collect()
            };
            w.set_identify_status("Fetching release details\u{2026}".into());
            let weak2 = w.as_weak();
            let pending2 = identify_pending.clone();
            std::thread::spawn(move || {
                let result = album_identify::fetch_release_tracks(&candidate.id).map(|(rel_title, rel_artist, rel_year, rel_date, rel_tracks)| {
                    album_identify::build_proposals(&tracks, &candidate.id, &rel_title, &rel_artist, rel_year, rel_date.as_deref(), &rel_tracks)
                });
                let message = match &result {
                    Ok(proposals) => {
                        let mut lines = format!("Mapped {} of {} track(s). Click Apply to save.\n", proposals.len(), tracks.len());
                        for p in proposals.iter().take(8) {
                            lines.push_str(&format!("{} -> {} | {} | {}\n", p.current_title, p.proposed_title, p.proposed_artist, p.proposed_album));
                        }
                        if proposals.len() > 8 { lines.push_str(&format!("... and {} more", proposals.len()-8)); }
                        lines
                    }
                    Err(e) => format!("Metadata fetch failed: {e}"),
                };
                *pending2.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                let _ = weak2.upgrade_in_event_loop(move |w| {
                    w.set_identify_status(message.into());
                });
            });
        });
    }
    {
        let weak = window.as_weak();
        let jobs = artwork_jobs.clone();
        window.on_artwork_add(move || {
            let Some(w) = weak.upgrade() else { return };
            match picker::choose_images("Add Artwork") {
                Ok(paths) if !paths.is_empty() => {
                    jobs.submit(artwork_worker::Action::Add(paths), None)
                }
                Ok(_) => {}
                Err(error) => w.set_message(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let jobs = artwork_jobs.clone();
        window.on_artwork_replace(move || {
            let Some(w) = weak.upgrade() else { return };
            let selected = w.get_info_artwork_selected().max(0) as usize;
            match picker::choose_images("Replace Artwork") {
                Ok(paths) if !paths.is_empty() => {
                    jobs.submit(artwork_worker::Action::Replace(selected, paths), None)
                }
                Ok(_) => {}
                Err(error) => w.set_message(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let jobs = artwork_jobs.clone();
        window.on_artwork_remove(move || {
            let Some(w) = weak.upgrade() else { return };
            jobs.submit(
                artwork_worker::Action::Remove(w.get_info_artwork_selected().max(0) as usize),
                None,
            );
        });
    }
    {
        let weak = window.as_weak();
        let jobs = artwork_jobs.clone();
        window.on_artwork_paste(move || {
            let Some(w) = weak.upgrade() else { return };
            match eternal_windows::clipboard::get_dib() {
                Ok(dib) => jobs.submit(artwork_worker::Action::Paste(dib), None),
                Err(error) => w.set_message(format!("Could not paste: {error:#}").into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let session = info_session.clone();
        let editor = artwork_editor.clone();
        let jobs = artwork_jobs.clone();
        let cover_refresh = cover_refresh.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        window.on_artwork_set_primary(move || {
            let Some(w) = weak.upgrade() else { return };
            if jobs.busy() {
                w.set_info_artwork_status("Wait for artwork preparation before choosing a primary image.".into());
                return;
            }
            if editor
                .borrow()
                .as_ref()
                .is_some_and(artwork_edit::Session::is_dirty)
            {
                w.set_info_artwork_status("Save the artwork changes before choosing a primary image.".into());
                return;
            }
            let Some(track_id) = session.borrow().as_ref().map(get_info::InfoSession::current) else {
                return;
            };
            let track = view.borrow().library.track(track_id).cloned();
            let Some(track) = track else { return };
            let album = album_artwork::AlbumRef::from_track(&track);
            let Some(source) = track
                .path
                .as_deref()
                .and_then(media_import::source_path)
            else {
                w.set_info_artwork_status("The displayed song has no artwork source.".into());
                return;
            };
            if album_artwork::gallery(&album).is_none() {
                if let Err(error) = album_artwork::import_from_source(&album, &source) {
                    let message = format!("Could not build the album gallery: {error:#}");
                    w.set_info_artwork_status(message.clone().into());
                    w.set_message(message.into());
                    return;
                }
            }
            let selected = w.get_info_artwork_selected().max(0) as usize;
            match album_artwork::set_primary(&album, selected) {
                Ok(true) => {
                    w.set_info_artwork_primary(selected as i32);
                    cover_refresh.set(true);
                    if sync.borrow().is_some() {
                        let lan_enabled = sync_lan_enabled(&remembered);
                        let result = start_sync_host(
                            &view,
                            &sync,
                            &remembered.borrow().sync_library_name(),
                            &play_events,
                            lan_enabled,
                        );
                        publish_sync(&w, &sync, result.err(), lan_enabled);
                    }
                    w.set_message("Album cover primary updated.".into());
                }
                Ok(false) => {
                    w.set_info_artwork_status("That image is not in the album gallery yet. Save the artwork changes first.".into());
                }
                Err(error) => {
                    let message = format!("Could not update the primary image: {error:#}");
                    w.set_info_artwork_status(message.clone().into());
                    w.set_message(message.into());
                }
            }
        });
    }
    {
        let jobs = artwork_jobs.clone();
        window.on_artwork_cancel_work(move || jobs.cancel(true));
    }
    {
        let weak = window.as_weak();
        let editor = artwork_editor.clone();
        let pending = pending_artwork_confirmation.clone();
        let authorized = authorized_artwork_save.clone();
        window.on_artwork_save_decision(move |accepted| {
            let Some(w) = weak.upgrade() else { return };
            if !w.get_artwork_confirm_open() {
                return;
            }
            w.set_artwork_confirm_open(false);
            let confirmation = pending.borrow_mut().take();
            if !accepted {
                return;
            }
            let valid = confirmation.as_ref().is_some_and(|confirmation| {
                editor
                    .borrow()
                    .as_ref()
                    .is_some_and(|session| session.matches_confirmation(confirmation))
            });
            if !valid {
                w.set_info_artwork_status(
                    "Artwork changed while confirmation was open. Review it and press OK again."
                        .into(),
                );
                return;
            }
            *authorized.borrow_mut() = confirmation;
            w.invoke_info_accepted();
        });
    }
    {
        let weak = window.as_weak();
        window.on_info_artists_committed(move |text| {
            let Some(w) = weak.upgrade() else { return };
            let mut info = w.get_info_data();
            match get_info::add_artist_text(&mut info, text.as_str()) {
                Ok(added) => {
                    w.set_info_data(info);
                    w.set_info_metadata_status(
                        format!(
                            "Added {added} artist{} to the draft.",
                            if added == 1 { "" } else { "s" }
                        )
                        .into(),
                    );
                    w.set_info_metadata_error(false);
                }
                Err(error) => {
                    w.set_info_metadata_status(error.into());
                    w.set_info_metadata_error(true);
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_info_performer_removed(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let mut info = w.get_info_data();
            if get_info::remove_artist_chip(&mut info, index) {
                w.set_info_data(info);
                w.set_info_metadata_status("Artist removed from the draft.".into());
                w.set_info_metadata_error(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_info_performer_role_toggled(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let mut info = w.get_info_data();
            if get_info::toggle_artist_role(&mut info, index) {
                w.set_info_data(info);
                w.set_info_metadata_status("Artist role updated in the draft.".into());
                w.set_info_metadata_error(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_info_album_artists_committed(move |text| {
            let Some(w) = weak.upgrade() else { return };
            let mut info = w.get_info_data();
            match get_info::add_album_artist_text(&mut info, text.as_str()) {
                Ok(added) => {
                    w.set_info_data(info);
                    w.set_info_metadata_status(
                        format!(
                            "Added {added} album artist{} to the draft.",
                            if added == 1 { "" } else { "s" }
                        )
                        .into(),
                    );
                    w.set_info_metadata_error(false);
                }
                Err(error) => {
                    w.set_info_metadata_status(error.into());
                    w.set_info_metadata_error(true);
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_info_album_artist_removed(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let mut info = w.get_info_data();
            if get_info::remove_album_artist_chip(&mut info, index) {
                w.set_info_data(info);
                w.set_info_metadata_status("Album artist removed from the draft.".into());
                w.set_info_metadata_error(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_info_album_artist_role_toggled(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let mut info = w.get_info_data();
            if get_info::toggle_album_artist_role(&mut info, index) {
                w.set_info_data(info);
                w.set_info_metadata_status("Album artist role updated in the draft.".into());
                w.set_info_metadata_error(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_info_collaboration_style_chosen(move |style| {
            let Some(w) = weak.upgrade() else { return };
            let mut info = w.get_info_data();
            get_info::set_collaboration_style(&mut info, style.as_str());
            w.set_info_data(info);
            w.set_info_metadata_status("Collaboration credit updated in the draft.".into());
            w.set_info_metadata_error(false);
        });
    }
    {
        let weak = window.as_weak();
        let editor = artwork_editor.clone();
        let artwork = artwork.clone();
        let cover_refresh = cover_refresh.clone();
        let view = view.clone();
        let document = document.clone();
        let info = info_session.clone();
        let player = player.clone();
        let pending_confirmation = pending_artwork_confirmation.clone();
        let authorized_save = authorized_artwork_save.clone();
        let jobs = artwork_jobs.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        window.on_info_accepted(move || {
            let Some(w) = weak.upgrade() else { return };
            let track = info.borrow().as_ref().map(get_info::InfoSession::current);
            if let Some(track_id) = track {
                let info_data = w.get_info_data();
                let edit = match get_info::metadata_edit(&info_data) {
                    Ok(edit) => edit,
                    Err(error) => {
                        w.set_info_metadata_status(error.clone().into());
                        w.set_info_metadata_error(true);
                        w.set_info_artwork_status(error.clone().into());
                        w.set_message(error.into());
                        return;
                    }
                };
                let changed = {
                    let mut current = view.borrow_mut();
                    match current.library.set_track_metadata(track_id, &edit) {
                        Ok(changed) => {
                            if changed {
                                current.rebuild();
                            }
                            changed
                        }
                        Err(error) => {
                            w.set_info_metadata_status(error.clone().into());
                            w.set_info_metadata_error(true);
                            w.set_info_artwork_status(error.clone().into());
                            w.set_message(error.into());
                            return;
                        }
                    }
                };
                let mut style_saved = false;
                if info_data.collaboration_style_custom {
                    let (key, base_credits) = {
                        let current = view.borrow();
                        let Some(track) = current.library.track(track_id) else {
                            return;
                        };
                        let raw = track.artist.clone().unwrap_or_default();
                        let key = eternal_sync::artist_credit_key(
                            &raw,
                            track.display_name(),
                            track.display_album(),
                        );
                        let base = crate::artist_credit_overrides()
                            .get(&key)
                            .cloned()
                            .unwrap_or_else(|| ArtistCredits::from_local(&raw));
                        (key, base)
                    };
                    let styled = get_info::apply_collaboration_style(
                        &base_credits,
                        info_data.collaboration_style.as_str(),
                    );
                    if let Some(path) = artist_credits_path() {
                        match credit_enrich::set_user_credit_override(&path, &key, &styled) {
                            Ok(()) => {
                                style_saved = true;
                            }
                            Err(error) => {
                                w.set_info_metadata_status(
                                    format!("Could not save collaboration credit: {error}").into(),
                                );
                                w.set_info_metadata_error(true);
                            }
                        }
                    }
                }
                if changed && !save_library(&w, &view, &document) {
                    return;
                }
                if changed || style_saved {
                    publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                    refresh(&w, &view.borrow());
                    if changed {
                        w.set_info_metadata_status("Metadata saved to the Eternal library.".into());
                        w.set_message("Metadata saved to the Eternal library.".into());
                    } else if style_saved {
                        w.set_info_metadata_status("Collaboration credit saved.".into());
                    }
                    w.set_info_metadata_error(false);
                }
            }
            if jobs.busy() {
                authorized_save.borrow_mut().take();
                w.set_info_artwork_status(
                    "Wait for artwork preparation to finish before saving.".into(),
                );
                return;
            }
            // Inspection and duplicate-only intake must not rewrite either file.
            if !editor.borrow().as_ref().is_some_and(artwork_edit::Session::is_dirty) {
                w.set_get_info_open(false);
                return;
            }
            let expected = info.borrow().as_ref().and_then(|session| {
                view.borrow().library.track(session.current())
                    .and_then(|track| track.path.as_deref()).and_then(media_import::source_path)
            });
            let dirty = {
                let borrowed = editor.borrow();
                match borrowed.as_ref() {
                    Some(session) => {
                        if expected.as_deref() != Some(session.source()) {
                            w.set_info_artwork_status("The artwork editor no longer matches this song. Cancel and reopen Get Info.".into());
                            return;
                        }
                        session.is_dirty()
                    }
                    None => false,
                }
            };
            if !dirty { w.set_get_info_open(false); return; }
            {
                let borrowed = editor.borrow();
                if let Some(session) = borrowed.as_ref() {
                    let approval = authorized_save.borrow_mut().take();
                    let approved = approval.as_ref().is_some_and(|approval| session.matches_confirmation(approval));
                    let count = session.destructive_count();
                    if count > 0 && !approved {
                        *pending_confirmation.borrow_mut() = Some(session.confirmation());
                        w.set_artwork_confirm_count(count as i32); w.set_context_open(false);
                        w.set_artwork_confirm_open(true); return;
                    }
                }
            }
            // Taken out of the cell before committing, so the borrow is not held
            // while the library is borrowed below.
            let outcome = {
                let borrowed = editor.borrow();
                match borrowed.as_ref() {
                    Some(session) => match expected.as_deref() {
                        Some(source) => player.with_file_released(source, || session.commit_for(source)),
                        None => Err(anyhow::anyhow!("The displayed song has no artwork source")),
                    },
                    None => Ok(0),
                }
            };
            match outcome {
                Ok(pictures) => {
                    // The file's artwork has changed, so the library's own count
                    // of it has to change with it. Left stale, a track whose
                    // artwork was just removed would refuse "Get Album Artwork",
                    // and one that just gained artwork would be offered a cover
                    // it does not need.
                    let track = info.borrow().as_ref().map(|session| session.current());
                    let mut persisted = true;
                    if let Some(id) = track {
                        let changed = {
                            let mut current = view.borrow_mut();
                            match current.library.tracks.get_mut(&id) {
                                Some(track) => {
                                    track.artwork_count = Some(pictures as u32);
                                    true
                                }
                                None => false,
                            }
                        };
                        if changed {
                            persisted = save_library(&w, &view, &document);
                        }
                    }
                    // An album cover is shared by every track on the release.
                    // Copy the saved picture list into the album gallery so
                    // another track cannot fall back to a stale first frame.
                    if let (Some(id), Some(source)) = (track, expected.as_deref()) {
                        let album = view
                            .borrow()
                            .library
                            .track(id)
                            .map(album_artwork::AlbumRef::from_track);
                        if let Some(album) = album {
                            if let Err(error) = album_artwork::import_from_source(&album, source) {
                                diagnostics::log(
                                    "artwork",
                                    &format!("could not update album artwork: {error:#}"),
                                );
                            }
                        }
                    }
                    // The display's cache answers with the file it last read, so
                    // it is thrown away rather than allowed to show the old cover.
                    *artwork.borrow_mut() = artwork::ArtworkCache::new();
                    {
                        let mut current = view.borrow_mut();
                        current.cover_paths.clear();
                        // The new cover must be allowed to replace the old
                        // palette in the album panel and lava field.
                        current.album_cover_accents.clear();
                        current.album_cover_paths.clear();
                    }
                    if w.get_cover_flow()
                        || w.get_library_view() == 1
                        || (w.get_library_view() == 4 && w.get_playlist_hero_visible())
                    {
                        refresh(&w, &view.borrow());
                    }
                    cover_refresh.set(true);
                    // The phone caches derivatives by artwork revision. Invalidate
                    // only the artwork caches and advance that revision; ordinary
                    // play-count catalog refreshes must not flush every cover.
                    if let Some(server) = sync.borrow().as_ref() {
                        server.clear_artwork();
                    }
                    if sync.borrow().is_some() {
                        let lan_enabled = sync_lan_enabled(&remembered);
                        let result = start_sync_host(
                            &view,
                            &sync,
                            &remembered.borrow().sync_library_name(),
                            &play_events,
                            lan_enabled,
                        );
                        publish_sync(&w, &sync, result.err(), lan_enabled);
                    }
                    if persisted { w.set_message("Cover art saved.".into()); }
                    else { w.set_message("Artwork saved to the music file, but its library update could not be saved. Reopen the library to resolve the conflict.".into()); }
                    // Closing is what tells the panel's handler to drop the
                    // session, which is the same path Cancel takes.
                    w.set_get_info_open(false);
                }
                Err(error) => {
                    let message=format!("Cover art was not saved: {error:#}");
                    w.set_info_artwork_status(message.clone().into()); w.set_message(message.into());
                    diagnostics::log("artwork", &format!("save failed: {error:#}"));
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        window.window().on_close_requested(move || {
            if let Some(w) = weak.upgrade() {
                if w.get_artwork_confirm_open() {
                    w.invoke_artwork_save_decision(false);
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
                if w.get_conversion_busy() {
                    w.invoke_conversion_stop();
                    w.set_conversion_open(true);
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
                if w.get_conversion_open() {
                    w.set_conversion_open(false);
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
                if w.get_get_info_open() {
                    w.set_get_info_open(false);
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    // The last user action, so a window that moves can be reported with what
    // preceded it.
    let last_action = Rc::new(RefCell::new(String::from("start")));
    // The moment playback was dispatched, so a slow first sound can be
    // attributed without logging every normal start.
    let play_requested = Rc::new(RefCell::new(None::<std::time::Instant>));
    let (sender, receiver) = mpsc::channel::<ImportMessage>();
    let rating_target = Rc::new(RefCell::new(None::<TrackId>));
    // Tracks represented by the open song/album context menu. Playlist writes
    // must use this snapshot, not whatever row happens to be selected later.
    let context_tracks = Rc::new(RefCell::new(Vec::<TrackId>::new()));
    // The entries the recovery panel is about, so its buttons act on the same
    // selection after the panel has replaced the context menu.
    let missing_target = Rc::new(RefCell::new(Vec::<TrackId>::new()));
    let context_source = Rc::new(RefCell::new(None::<usize>));
    let context_group_rows = Rc::new(RefCell::new(None::<Vec<usize>>));
    let playlist_seed = Rc::new(RefCell::new(Vec::<TrackId>::new()));
    let playlist_rename_target = Rc::new(RefCell::new(None::<PlaylistId>));
    let playlist_delete_target = Rc::new(RefCell::new(None::<PlaylistId>));
    let playlist_new_smart = Rc::new(Cell::new(false));
    let row_clicks = Rc::new(RefCell::new(activation::RowClicks::new()));
    let activate_row = Rc::new({
        let weak = window.as_weak();
        let player = player.clone();
        let view = view.clone();
        let missing_target = missing_target.clone();
        move |row: i32| {
            if !cfg!(feature = "native-ffmpeg") {
                if let Some(w) = weak.upgrade() {
                    w.set_message(
                        "Playback is unavailable in this build. Rebuild with scripts\\build.ps1 so the native FFmpeg decoder is included."
                            .into(),
                    );
                }
                return;
            }
            if row < 0 {
                return;
            }
            // Opening a known-missing entry is a recovery question, not a
            // decode attempt. The check may be stale, so the panel offers
            // "Locate" rather than claiming the file is deleted.
            let known_missing = {
                let current = view.borrow();
                current
                    .track_at(row)
                    .filter(|id| current.availability_of(*id).is_unavailable())
            };
            if let Some(id) = known_missing {
                *missing_target.borrow_mut() = vec![id];
                if let Some(w) = weak.upgrade() {
                    show_missing_panel(&w, &view.borrow(), missing_target.borrow().as_slice());
                }
                return;
            }
            match view
                .borrow()
                .playback_queue(row as usize)
                .and_then(|(queue, selected)| player.set_queue_at(queue, selected))
            {
                Ok(()) => player.play(),
                Err(error) => {
                    let text = error.to_string();
                    // The queue builder is the first thing that notices a file
                    // that left after the background check. Record it now so the
                    // row and the missing view agree, then offer recovery
                    // instead of only printing a path.
                    if text.starts_with("File not found") {
                        let found = {
                            let mut current = view.borrow_mut();
                            let id = current.track_at(row);
                            if let Some(id) = id {
                                current.set_track_availability(id, availability::State::Gone);
                            }
                            id
                        };
                        if let Some(id) = found {
                            *missing_target.borrow_mut() = vec![id];
                            if let Some(w) = weak.upgrade() {
                                refresh(&w, &view.borrow());
                                show_missing_panel(
                                    &w,
                                    &view.borrow(),
                                    missing_target.borrow().as_slice(),
                                );
                            }
                            return;
                        }
                    }
                    if let Some(w) = weak.upgrade() {
                        w.set_message(text.into());
                    }
                }
            }
        }
    });
    {
        let activate = activate_row.clone();
        window.on_activate_row(move |row| activate(row));
    }
    {
        let weak = window.as_weak();
        let activate = activate_row.clone();
        window.on_play_view(move || {
            let Some(w) = weak.upgrade() else { return };
            // The original plays the selection, or the view from its top when
            // nothing is selected. This starts a row even when another track is
            // playing; it is not the transport toggle.
            let row = w.get_selected_row().max(0);
            activate(row);
        });
    }
    {
        let player = player.clone();
        window.on_toggle_shuffle(move || {
            let shuffle = player.status().shuffle;
            player.set_shuffle(!shuffle);
        });
    }

    {
        let player = player.clone();
        window.on_cycle_repeat(move || {
            let next = match player.status().repeat {
                RepeatMode::Off => RepeatMode::All,
                RepeatMode::All => RepeatMode::One,
                RepeatMode::One => RepeatMode::Off,
            };
            player.set_repeat(next);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let remembered = remembered.clone();
        window.on_header_clicked(move |column| {
            let Some(w) = weak.upgrade() else { return };
            sort_by_column(&w, &view, &remembered, column);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_album_filter_requested(move |at| {
            let Some(w) = weak.upgrade() else { return };
            let entries = album_filter_entries(&view.borrow());
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_stay_open(true);
            w.set_context_entries(Rc::new(VecModel::from(entries)).into());
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_album_sort_requested(move |at| {
            let Some(w) = weak.upgrade() else { return };
            let entries = album_sort_entries(&view.borrow());
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_stay_open(true);
            w.set_context_entries(Rc::new(VecModel::from(entries)).into());
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_group_browser_album_filter_requested(move |at| {
            let Some(w) = weak.upgrade() else { return };
            let entries = artist_album_filter_entries(&view.borrow());
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_stay_open(true);
            w.set_context_entries(Rc::new(VecModel::from(entries)).into());
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_group_browser_album_sort_requested(move |at| {
            let Some(w) = weak.upgrade() else { return };
            let entries = artist_album_sort_entries(&view.borrow());
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_stay_open(true);
            w.set_context_entries(Rc::new(VecModel::from(entries)).into());
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let remembered = remembered.clone();
        window.on_header_context_clicked(move |column, at| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let columns = visible_columns(&remembered.borrow(), current.presentation);
            let entries = column_context_entries(
                column,
                &columns,
                current.effective_sort_column(),
                current.effective_sort_ascending(),
            );
            drop(current);
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_entries(Rc::new(VecModel::from(entries)).into());
            w.set_context_open(true);
        });
    }
    {
        let view = view.clone();
        let remembered = remembered.clone();
        window.on_column_resized(move |column, width| {
            let presentation = view.borrow().presentation;
            let mut state = remembered.borrow_mut();
            let mut widths = column_widths(&state, presentation);
            if let Some(slot) = widths.get_mut(column.max(0) as usize) {
                *slot = width;
            }
            if let Some(widths) = state::normalize_column_widths(&widths) {
                if playlist_layout(presentation) {
                    state.playlist_column_widths = Some(widths);
                } else {
                    state.column_widths = Some(widths);
                }
                state.save();
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let remembered = remembered.clone();
        window.on_column_reordered(move |column, insert| {
            let Some(w) = weak.upgrade() else { return };
            move_visible_column(&w, &view, &remembered, column, insert);
        });
    }
    // Deleting. The Delete key asks unless the operator has already answered;
    // the Edit menu's verbs name their outcome and are carried out as named.
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        let remembered = remembered.clone();
        let document = document.clone();
        window.on_delete_requested(move |kind| {
            let Some(w) = weak.upgrade() else { return };
            if view.borrow().presentation == view::LibraryPresentation::Playlists {
                remove_from_playlist(&w, &view, &document);
                return;
            }
            let count = w.get_selection_count().max(1) as usize;
            if count > LARGE_DELETE_THRESHOLD {
                let recycle = match kind.as_str() {
                    "library" => false,
                    "recycle" => true,
                    _ => remembered.borrow().delete_kind.as_deref() == Some("recycle"),
                };
                w.set_delete_count(count.min(i32::MAX as usize) as i32);
                w.set_delete_kind(if recycle { 1 } else { 0 });
                w.set_delete_remember(false);
                w.set_delete_open(true);
                diagnostics::log(
                    "delete",
                    &format!("large selection requires confirmation: {count} songs"),
                );
                return;
            }
            match kind.as_str() {
                "library" => delete_selection(&w, &view, &player, &document, &remembered, false),
                "recycle" => delete_selection(&w, &view, &player, &document, &remembered, true),
                _ => match remembered.borrow().delete_kind.as_deref() {
                    Some("library") => {
                        diagnostics::log("delete", "remembered: library only");
                        delete_selection(&w, &view, &player, &document, &remembered, false);
                    }
                    Some("recycle") => {
                        diagnostics::log("delete", "remembered: recycle bin");
                        delete_selection(&w, &view, &player, &document, &remembered, true);
                    }
                    // No answer yet, so ask. The dialog opens on the
                    // non-destructive outcome every time it is shown: a
                    // remembered "recycle" never becomes the default for a
                    // question that is being asked precisely because nothing is
                    // remembered.
                    _ => {
                        ask_to_delete(&w);
                        diagnostics::log("delete", "asked");
                    }
                },
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let checker = availability_checker.clone();
        let undo = undo.clone();
        let document = document.clone();
        let missing_target = missing_target.clone();
        window.on_missing_locate_file({
            let weak = weak.clone();
            let view = view.clone();
            let checker = checker.clone();
            let undo = undo.clone();
            let document = document.clone();
            let missing_target = missing_target.clone();
            move || {
                let Some(w) = weak.upgrade() else { return };
                let ids = missing_target.borrow().clone();
                w.set_missing_open(false);
                locate_files(&w, &view, &checker, &undo, &document, &ids);
            }
        });
        window.on_missing_locate_folder({
            let weak = weak.clone();
            let view = view.clone();
            let checker = checker.clone();
            let undo = undo.clone();
            let document = document.clone();
            let missing_target = missing_target.clone();
            move || {
                let Some(w) = weak.upgrade() else { return };
                let ids = missing_target.borrow().clone();
                w.set_missing_open(false);
                locate_folder(&w, &view, &checker, &undo, &document, &ids);
            }
        });
        window.on_missing_check_again({
            let weak = weak.clone();
            let view = view.clone();
            let checker = checker.clone();
            let missing_target = missing_target.clone();
            move || {
                let Some(w) = weak.upgrade() else { return };
                let ids = missing_target.borrow().clone();
                {
                    let mut current = view.borrow_mut();
                    for id in &ids {
                        current.availability.remove(id);
                    }
                }
                request_availability(&view.borrow(), &mut checker.borrow_mut());
                w.set_message("Checking the selected files again\u{2026}".into());
            }
        });
        window.on_missing_remove(move || {
            let Some(w) = weak.upgrade() else { return };
            let ids = missing_target.borrow().clone();
            w.set_missing_open(false);
            remove_missing_entries(&w, &view, &undo, &document, &ids);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        let remembered = remembered.clone();
        let document = document.clone();
        window.on_delete_confirmed(move || {
            let Some(w) = weak.upgrade() else { return };
            let recycle = w.get_delete_kind() == 1;
            let bulk = w.get_delete_count() as usize > LARGE_DELETE_THRESHOLD;
            if w.get_delete_remember() && !bulk {
                let mut state = remembered.borrow_mut();
                state.delete_kind = Some(if recycle { "recycle" } else { "library" }.into());
                state.save();
                diagnostics::log(
                    "delete",
                    &format!(
                        "will not ask again: {}",
                        if recycle {
                            "recycle bin"
                        } else {
                            "library only"
                        }
                    ),
                );
            }
            w.set_delete_open(false);
            delete_selection(&w, &view, &player, &document, &remembered, recycle);
        });
    }
    {
        let activate = activate_row.clone();
        let weak = window.as_weak();
        let clicks = row_clicks.clone();
        window.on_row_pointer(move |row, eligible, position| {
            let mut clicks = clicks.borrow_mut();
            if !eligible {
                clicks.reset();
                return;
            }
            {
                let scale = weak
                    .upgrade()
                    .map(|w| w.window().scale_factor())
                    .unwrap_or(1.0);
                if clicks.released(
                    row,
                    position.x * scale,
                    position.y * scale,
                    std::time::Instant::now(),
                ) {
                    activate(row);
                }
            }
        });
    }
    let import_from_xml = |path: &Path| {
        import_itunes_xml(path)
            .map(|mut library| {
                let dates = known_musicbrainz_release_dates();
                let dated = apply_known_release_dates(&mut library, &dates);
                if dated > 0 {
                    diagnostics::log(
                        "library",
                        &format!("applied {dated} cached MusicBrainz release date(s)"),
                    );
                }
                let album_dates = load_album_release_date_cache();
                let album_dated = apply_album_release_dates(&mut library, &album_dates);
                if album_dated > 0 {
                    diagnostics::log(
                        "library",
                        &format!("applied {album_dated} known album release date(s)"),
                    );
                }
                // Eternal-native rolling smart playlists are created before the
                // load-time refresh, then the original's refresh contract runs.
                eternal_core::ensure_fresh_releases_playlist(
                    &mut library,
                    eternal_core::FRESH_RELEASES_MONTHS,
                );
                // The original refreshes its smart playlists when a library is
                // loaded, so the membership on screen is the one its rules
                // produce rather than the one the file happened to cache.
                refresh_smart_playlists(&mut library);
                library
            })
            .map_err(|e| {
                eprintln!("Could not import {}: {e:#}", path.display());
                "Could not import this library. Choose a valid library XML file.".to_owned()
            })
    };
    let begin_import = Rc::new({
        let sender = sender.clone();
        let weak = window.as_weak();
        let clicks = row_clicks.clone();
        move |path: PathBuf, prefer_shadow: bool| {
            clicks.borrow_mut().reset();
            if let Some(window) = weak.upgrade() {
                window.set_busy(true);
                window.set_message("Importing library\u{2026}".into());
            }
            let sender = sender.clone();
            std::thread::spawn(move || {
                let started = Instant::now();
                let result = if prefer_shadow {
                    if let Some(library) = load_current_shadow(&path) {
                        Ok(library)
                    } else {
                        import_from_xml(&path)
                    }
                } else {
                    import_from_xml(&path)
                };
                diagnostics::log(
                    "startup",
                    &format!(
                        "library load completed in {} ms",
                        started.elapsed().as_millis()
                    ),
                );
                let _ = sender.send(ImportMessage::Library(path, result));
            });
        }
    });
    // Probing chosen files happens off the UI thread; the library is only
    // touched when the result comes back through the same channel as an XML
    // import, so the two cannot interleave inside the view.
    let begin_add_files = Rc::new({
        let sender = sender.clone();
        let weak = window.as_weak();
        move |paths: Vec<PathBuf>, remember: bool| {
            if paths.is_empty() {
                return;
            }
            if let Some(window) = weak.upgrade() {
                window.set_busy(true);
                window.set_message(if paths.len() == 1 {
                    slint::SharedString::from("Adding file\u{2026}")
                } else {
                    slint::SharedString::from(format!("Adding {} files\u{2026}", paths.len()))
                });
            }
            let sender = sender.clone();
            std::thread::spawn(move || {
                // Archives are unpacked first: what they hold is what gets
                // probed, and the picture they carried becomes its cover.
                let expanded = archive_import::expand(&paths);
                let prober = eternal_core::FfprobeBackend::discover().ok();
                let mut prepared = media_import::prepare(
                    &expanded.audio,
                    prober
                        .as_ref()
                        .map(|prober| prober as &dyn eternal_core::Prober),
                );
                // An archive that could not be opened is reported the same way
                // an unreadable track is, so one bad file does not hide the rest.
                for (path, error) in expanded.failures {
                    prepared.push(media_import::Prepared {
                        path,
                        track: None,
                        error: Some(error),
                    });
                }
                let _ = sender.send(ImportMessage::Files {
                    prepared,
                    remember,
                    covers: expanded.covers,
                    skipped: expanded.skipped,
                });
            });
        }
    });
    let _disc_monitor = disc::connect(&window, player.clone());
    let artwork_search_timer = slint::Timer::default();
    {
        let (sender, receiver) =
            mpsc::channel::<(u64, PathBuf, Result<(PathBuf, String), String>)>();
        let weak = window.as_weak();
        let editor = artwork_editor.clone();
        let info = info_session.clone();
        let view = view.clone();
        let jobs = artwork_jobs.clone();
        let deferred = deferred_artwork_lookup.clone();
        window.on_artwork_find_online(move || {
            let Some(w) = weak.upgrade() else { return };
            if editor.borrow().is_none() && jobs.busy() {
                if let Some(id) = info.borrow().as_ref().map(|session| session.current()) {
                    *deferred.borrow_mut() = Some((jobs.generation(), id));
                }
                return;
            }
            let Some(directory) = editor.borrow().as_ref().map(|session| session.scratch()) else {
                w.set_message("Reopen Get Info for a supported local music file.".into());
                return;
            };
            let Some(id) = info.borrow().as_ref().map(|session| session.current()) else {
                return;
            };
            let (artist, album) = {
                let view = view.borrow();
                let Some(track) = view.library.track(id) else {
                    return;
                };
                (
                    track.artist.clone().unwrap_or_default(),
                    track.album.clone().unwrap_or_default(),
                )
            };
            if artist.trim().is_empty() || album.trim().is_empty() {
                w.set_info_artwork_status(
                    "An artist and album are required to search online.".into(),
                );
                return;
            }
            w.set_info_artwork_status("Searching online for original-resolution artwork…".into());
            let generation = jobs.generation();
            let sender = sender.clone();
            std::thread::spawn(move || {
                let result = enrich::find_original_cover(&artist, &album).and_then(|candidate| {
                    let Some((bytes, provenance)) = candidate else {
                        return Err("No matching online artwork was found.".into());
                    };
                    let nonce = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos();
                    let path = directory.join(format!("online-{nonce}.jpg"));
                    std::fs::write(&path, bytes)
                        .map_err(|error| format!("Could not retain downloaded artwork: {error}"))?;
                    Ok((path, provenance))
                });
                let _ = sender.send((generation, directory, result));
            });
        });
        let weak = window.as_weak();
        let editor = artwork_editor.clone();
        let jobs = artwork_jobs.clone();
        let deferred = deferred_artwork_lookup.clone();
        let info = info_session.clone();
        artwork_search_timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(150),
            move || {
                let Some(w) = weak.upgrade() else { return };
                let pending_lookup = *deferred.borrow();
                if let Some((generation, id)) = pending_lookup {
                    let current = w.get_get_info_open()
                        && generation == jobs.generation()
                        && info
                            .borrow()
                            .as_ref()
                            .is_some_and(|session| session.current() == id);
                    if !current {
                        deferred.borrow_mut().take();
                    } else if !jobs.busy() {
                        deferred.borrow_mut().take();
                        w.invoke_artwork_find_online();
                    }
                }
                while let Ok((generation, directory, result)) = receiver.try_recv() {
                    let same_session = w.get_get_info_open()
                        && generation == jobs.generation()
                        && editor
                            .borrow()
                            .as_ref()
                            .is_some_and(|session| session.scratch() == directory);
                    if !same_session {
                        continue;
                    }
                    match result {
                        Ok((path, provenance)) => jobs.submit(
                            artwork_worker::Action::Add(vec![path]),
                            Some(format!(
                                "Online artwork source: {provenance}. Changes remain pending until OK."
                            )),
                        ),
                        Err(error) => {
                            w.set_info_artwork_status(error.clone().into());
                            w.invoke_status_notice(error.into());
                        }
                    }
                }
            },
        );
    }
    let _conversion = conversion::connect(&window, begin_add_files.clone(), remembered.clone());
    // Filling in what the library does not know, from the open catalogue.
    let enrich_stop: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    let (enrich_sender, enrich_receiver) = mpsc::channel::<enrich::Update>();
    let credit_stop: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    let (credit_sender, credit_receiver) = mpsc::channel::<credit_enrich::Update>();
    let release_scan_stop: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    let (release_scan_sender, release_scan_receiver) = mpsc::channel::<Vec<(TrackId, String)>>();
    let album_release_stop: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    let (album_release_sender, album_release_receiver) =
        mpsc::channel::<Vec<(Vec<TrackId>, String)>>();
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        let info = info_session.clone();
        let jobs = artwork_jobs.clone();
        window.on_open_playing_artwork(move |paste| {
            let Some(w) = weak.upgrade() else { return };
            if w.get_get_info_open() {
                w.invoke_status_notice("Finish the current Get Info edits first.".into());
                return;
            }
            let Some(id) = player.status().current_track else {
                return;
            };
            let opened = get_info::InfoSession::for_track(id);
            let view = view.borrow();
            let track = view.library.track(id);
            let source = track
                .and_then(|track| track.path.as_deref())
                .and_then(media_import::source_path);
            let Some(source) = source else {
                w.invoke_status_notice("This song has no local file.".into());
                return;
            };
            let album = track.map(album_artwork::AlbumRef::from_track);
            if !get_info::populate(&w, &view, &opened) {
                return;
            }
            jobs.open(Some(source), album);
            *info.borrow_mut() = Some(opened);
            w.set_info_tab(6);
            w.set_get_info_open(true);
            if paste {
                w.invoke_artwork_paste();
            } else {
                w.invoke_artwork_find_online();
            }
        });
    }
    // The cover file behind the corner box, so its context menu can copy the
    // picture the operator is looking at.
    let current_cover: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    {
        let weak = window.as_weak();
        let view = view.clone();
        let current_cover = current_cover.clone();
        window.on_artwork_lightbox_requested(move || {
            let Some(w) = weak.upgrade() else { return };
            let row = w.get_playing_row();
            let track = view
                .borrow()
                .track_at(row)
                .and_then(|id| view.borrow().library.track(id).cloned());
            let album = track.as_ref().map(album_artwork::AlbumRef::from_track);
            let gallery = album.as_ref().and_then(album_artwork::gallery);
            let primary = gallery.as_ref().map(|gallery| gallery.primary).unwrap_or(0);
            let paths: Vec<PathBuf> = gallery
                .map(|gallery| gallery.images)
                .unwrap_or_default()
                .into_iter()
                .filter(|path| path.is_file())
                .collect();
            let paths = if paths.is_empty() {
                current_cover.borrow().iter().cloned().collect()
            } else {
                paths
            };
            let items: Vec<ArtworkItem> = paths
                .into_iter()
                .enumerate()
                .map(|(index, path)| {
                    let image = slint::Image::load_from_path(&path).unwrap_or_default();
                    ArtworkItem {
                        readable: image.size().width > 0,
                        preview: image,
                        caption: format!("Cover {}", index + 1).into(),
                    }
                })
                .collect();
            w.set_artwork_lightbox_items(Rc::new(VecModel::from(items)).into());
            w.set_artwork_lightbox_selected(primary as i32);
        });
    }
    // The active PlayerBar's complete artwork palette. It is kept outside the
    // Slint theme properties so a track change cannot fall back to chrome
    // colours while the palette worker is still resolving the new sleeve.
    let current_palette: Rc<RefCell<Option<artwork_palette::ArtworkAccent>>> =
        Rc::new(RefCell::new(None));
    {
        let weak = window.as_weak();
        let cover = current_cover.clone();
        let player = player.clone();
        let context_tracks = context_tracks.clone();
        let rating_target = rating_target.clone();
        window.on_cover_context_clicked(move |at| {
            let Some(w) = weak.upgrade() else { return };
            if let Some(track) = player.status().current_track {
                *rating_target.borrow_mut() = Some(track);
                *context_tracks.borrow_mut() = vec![track];
            }
            // The menu is about the picture, so there is no row behind it.
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            let has_cover = cover.borrow().is_some();
            let entries = vec![
                ui::MenuEntry {
                    title: "Paste Artwork".into(),
                    id: "paste-playing-artwork".into(),
                    enabled: player.status().current_track.is_some(),
                    checked: false,
                    separator: false,
                    submenu: false,
                },
                ui::MenuEntry {
                    title: "Find Artwork Online…".into(),
                    id: "find-playing-artwork".into(),
                    enabled: player.status().current_track.is_some(),
                    checked: false,
                    separator: false,
                    submenu: false,
                },
                ui::MenuEntry {
                    title: "Copy Cover Art".into(),
                    id: "copy-cover".into(),
                    enabled: has_cover,
                    checked: false,
                    separator: false,
                    submenu: false,
                },
                ui::MenuEntry {
                    title: "Show in Windows Explorer".into(),
                    id: "open-cover-folder".into(),
                    enabled: has_cover,
                    checked: false,
                    separator: false,
                    submenu: false,
                },
                ui::MenuEntry {
                    title: String::new().into(),
                    id: String::new().into(),
                    enabled: false,
                    checked: false,
                    separator: true,
                    submenu: false,
                },
                ui::MenuEntry {
                    title: "Add to Playlist\u{2026}".into(),
                    id: "add-to-playlist".into(),
                    enabled: player.status().current_track.is_some(),
                    checked: false,
                    separator: false,
                    submenu: true,
                },
            ];
            w.set_context_entries(Rc::new(VecModel::from(entries)).into());
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        window.on_disc_header_clicked(move |column| {
            let Some(w) = weak.upgrade() else { return };
            // A second click on the same header reverses it, as the library's
            // own columns do.
            let ascending = if w.get_disc_sort_column() == column {
                !w.get_disc_sort_ascending()
            } else {
                true
            };
            w.set_disc_sort_column(column);
            w.set_disc_sort_ascending(ascending);
            sort_disc_rows(&w, column, ascending);
        });
    }
    {
        let weak = window.as_weak();
        window.on_disc_context_clicked(move |row, at| {
            let Some(w) = weak.upgrade() else { return };
            w.set_context_row(row);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_entries(Rc::new(VecModel::from(menus::disc_context_entries())).into());
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        window.on_disc_source_context_requested(move |drive, at| {
            let Some(w) = weak.upgrade() else { return };
            if drive < 0 {
                return;
            }
            // Right-clicking the device is a selection, not an activation. The
            // Import CD entry uses selected-disc, so it must name this drive.
            w.set_selected_disc(drive);
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_entries(
                Rc::new(VecModel::from(menus::disc_source_context_entries())).into(),
            );
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let remembered = remembered.clone();
        window.on_playlist_opened(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let (source, name, expanded) = {
                let mut current = view.borrow_mut();
                let Some((playlist_id, name)) = playlist_at(&current, index) else {
                    return;
                };
                let Some(source) = current
                    .sources
                    .iter()
                    .position(|source| *source == Some(playlist_id))
                else {
                    return;
                };
                current.missing_only = false;
                current.selected_source = source;
                current.presentation = view::LibraryPresentation::Playlists;
                current.reset_playlist_sort();
                current.reveal_selected_playlist_in_sidebar();
                let expanded = current.playlists_expanded;
                current.rebuild();
                (source, name, expanded)
            };
            let _ = source;
            remembered.borrow_mut().source = Some(name);
            remembered.borrow_mut().library_presentation =
                Some(view::LibraryPresentation::Playlists.saved().into());
            remembered.borrow_mut().playlists_expanded = Some(expanded);
            remembered.borrow().save();
            {
                let current = view.borrow();
                refresh_sources(&w, &current);
                w.set_library_view(current.presentation.tab_index());
                refresh(&w, &current);
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let source_target = context_source.clone();
        window.on_playlist_library_context(move |index, at| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let current = view.borrow();
            let Some((playlist_id, name)) = playlist_at(&current, index) else {
                return;
            };
            let Some(source) = current
                .sources
                .iter()
                .position(|source| *source == Some(playlist_id))
            else {
                return;
            };
            let pinned = current
                .library
                .playlists
                .get(&playlist_id)
                .is_some_and(|playlist| playlist.pinned);
            drop(current);
            *source_target.borrow_mut() = Some(source);
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_entries(
                Rc::new(VecModel::from(playlist_context_entries(
                    &name, false, pinned,
                )))
                .into(),
            );
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let tracks_target = context_tracks.clone();
        let rows_target = context_group_rows.clone();
        window.on_group_context_clicked(move |index, at| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let current = view.borrow();
            let groups = match current.presentation {
                view::LibraryPresentation::Artists => (*artist_groups(&current)).clone(),
                view::LibraryPresentation::Genres => {
                    named_groups(&current, "Unknown Genre", |track| track.genre.as_deref())
                }
                _ => return,
            };
            let Some(group) = groups.get(index) else {
                return;
            };
            let ids: Vec<TrackId> = group
                .rows
                .iter()
                .filter_map(|row| current.visible.get(*row).copied())
                .collect();
            *tracks_target.borrow_mut() = ids;
            *rows_target.borrow_mut() = Some(group.rows.clone());
            drop(current);
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_entries(
                Rc::new(VecModel::from(menus::group_context_entries(&group.title))).into(),
            );
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let source_target = context_source.clone();
        window.on_source_context_requested(move |source, at| {
            let Some(w) = weak.upgrade() else { return };
            if source < 0 {
                return;
            }
            let current = view.borrow();
            let source = source as usize;
            let Some(playlist) = current
                .sources
                .get(source)
                .copied()
                .flatten()
                .and_then(|id| current.library.playlists.get(&id))
            else {
                if source != 0 {
                    return;
                }
                drop(current);
                *source_target.borrow_mut() = Some(source);
                w.set_context_row(-1);
                w.set_context_x(at.x);
                w.set_context_y(at.y);
                w.set_context_entries(
                    Rc::new(VecModel::from(playlist_context_entries(
                        "Music", true, false,
                    )))
                    .into(),
                );
                w.set_context_open(true);
                return;
            };
            let name = playlist.name.clone();
            let pinned = playlist.pinned;
            drop(current);
            *source_target.borrow_mut() = Some(source);
            w.set_context_row(-1);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_entries(
                Rc::new(VecModel::from(playlist_context_entries(
                    &name, false, pinned,
                )))
                .into(),
            );
            w.set_context_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let player = player.clone();
        let rating_target = rating_target.clone();
        window.on_player_rating_requested(move |stars| {
            let Some(w) = weak.upgrade() else { return };
            if !(1..=5).contains(&stars) {
                return;
            }
            let Some(track) = player.status().current_track else {
                return;
            };
            *rating_target.borrow_mut() = Some(track);
            w.invoke_context_chosen(format!("set-rating-{stars}").into());
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let target = rating_target.clone();
        let clicks = row_clicks.clone();
        window.on_rating_requested(move |row, stars| {
            clicks.borrow_mut().reset();
            let Some(w) = weak.upgrade() else { return };
            let id = view.borrow().track_at(row);
            let Some(id) = id else {
                return;
            };
            *target.borrow_mut() = Some(id);
            w.set_context_row(row);
            w.invoke_context_chosen(format!("set-rating-{stars}").into());
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let target = rating_target.clone();
        let context_tracks = context_tracks.clone();
        window.on_album_context_clicked(move |row, at| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let Some(id) = current.track_at(row) else {
                return;
            };
            let Some(first_row) = current
                .album_groups()
                .iter()
                .find(|album| album.track_ids.contains(&id))
                .and_then(|album| album.rows.first().copied())
            else {
                return;
            };
            *target.borrow_mut() = Some(id);
            *context_tracks.borrow_mut() = current
                .album_groups()
                .iter()
                .find(|album| album.track_ids.contains(&id))
                .map(|album| album.track_ids.clone())
                .unwrap_or_default();
            let album_count = current.selected_album_count().max(1);
            let song_count = current.selected_tracks().len();
            w.invoke_open_context(
                first_row as i32,
                at,
                Rc::new(VecModel::from(menus::album_context_entries(
                    album_count,
                    song_count,
                )))
                .into(),
            );
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_album_card_context_clicked(move |index, at| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let row = {
                let mut current = view.borrow_mut();
                let row = current
                    .album_groups()
                    .get(index)
                    .and_then(|album| album.rows.first().copied());
                if row.is_some() {
                    current.select_album(index, false, false, true);
                    publish_selection(&w, &current);
                }
                row
            };
            if let Some(row) = row {
                w.invoke_album_context_clicked(row as i32, at);
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let target = rating_target.clone();
        let context_tracks = context_tracks.clone();
        window.on_row_context_clicked(move |row, at| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let Some(id) = current.track_at(row) else {
                return;
            };
            let Some(track) = current.library.track(id) else {
                return;
            };
            *target.borrow_mut() = Some(id);
            *context_tracks.borrow_mut() = action_tracks(&current, row);
            let checked = track.media.disabled != Some(true);
            let album = track.album.as_deref().unwrap_or("").trim();
            let artist = track.display_artist();
            let mut entries = menus::context_entries(track.display_name(), checked, album, artist);
            let count = action_tracks(&current, row).len();
            if count > 1 {
                for entry in &mut entries {
                    entry.title = match entry.id.as_str() {
                        "play" => "Play from Focused Song".into(),
                        "play-next" => format!("Play {count} Songs Next").into(),
                        "add-to-queue" => format!("Add {count} Songs to Queue").into(),
                        "get-info" => "Get Info for Focused Song".into(),
                        "reveal" => "Show Focused Song in Explorer".into(),
                        "convert" => "Convert Focused Song…".into(),
                        "artwork" => "Get Artwork for Focused Song".into(),
                        "album-rating-menu" => "Album Rating\u{2026}".into(),
                        "rating-menu" => format!("Rate {count} Songs…").into(),
                        "copy" => format!("Copy Details for {count} Songs").into(),
                        "delete" => format!("Remove {count} Songs…").into(),
                        "toggle-check" => {
                            format!("{} {count} Songs", if checked { "Untick" } else { "Tick" })
                                .into()
                        }
                        _ => entry.title.clone(),
                    };
                }
            }
            if current.presentation == view::LibraryPresentation::Playlists
                && current.active_playlist_id().is_some()
            {
                for entry in &mut entries {
                    if entry.id == "delete" {
                        entry.id = "remove-from-playlist".into();
                        entry.title = if count > 1 {
                            format!("Remove {count} Songs from Playlist\u{2026}").into()
                        } else {
                            "Remove from Playlist\u{2026}".into()
                        };
                    }
                }
                if count == 1 {
                    let insert = entries
                        .iter()
                        .position(|entry| entry.id == "remove-from-playlist")
                        .unwrap_or(entries.len());
                    entries.insert(
                        insert,
                        ui::MenuEntry {
                            title: "Move Down in Playlist".into(),
                            id: "move-playlist-down".into(),
                            enabled: true,
                            checked: false,
                            separator: false,
                            submenu: false,
                        },
                    );
                    entries.insert(
                        insert,
                        ui::MenuEntry {
                            title: "Move Up in Playlist".into(),
                            id: "move-playlist-up".into(),
                            enabled: true,
                            checked: false,
                            separator: false,
                            submenu: false,
                        },
                    );
                }
            }
            // Recovery comes first for an entry whose file cannot be reached.
            // It is added here rather than in `menus` because only the app
            // knows what the checker last saw.
            let missing = unavailable_ids(&current, &action_tracks(&current, row));
            let playlist_view = current.presentation == view::LibraryPresentation::Playlists
                && current.active_playlist_id().is_some();
            if !missing.is_empty() {
                let mut recovery = vec![
                    ui::MenuEntry {
                        title: if missing.len() == 1 {
                            "Locate File\u{2026}".into()
                        } else {
                            format!("Locate {} Missing Files\u{2026}", missing.len()).into()
                        },
                        id: "locate-file".into(),
                        enabled: true,
                        checked: false,
                        separator: false,
                        submenu: false,
                    },
                    ui::MenuEntry {
                        title: "Locate Folder\u{2026}".into(),
                        id: "locate-folder".into(),
                        enabled: true,
                        checked: false,
                        separator: false,
                        submenu: false,
                    },
                    ui::MenuEntry {
                        title: "Check Again".into(),
                        id: "recheck-missing".into(),
                        enabled: true,
                        checked: false,
                        separator: false,
                        submenu: false,
                    },
                ];
                if missing.len() == 1 {
                    recovery.push(ui::MenuEntry {
                        title: "Copy File Path".into(),
                        id: "copy-missing-path".into(),
                        enabled: true,
                        checked: false,
                        separator: false,
                        submenu: false,
                    });
                }
                recovery.push(ui::MenuEntry {
                    title: String::new().into(),
                    id: String::new().into(),
                    enabled: false,
                    checked: false,
                    separator: true,
                    submenu: false,
                });
                entries.splice(0..0, recovery);
                if !playlist_view {
                    if let Some(entry) = entries.iter_mut().find(|entry| entry.id == "delete") {
                        entry.id = "remove-missing-entry".into();
                        entry.title = if missing.len() == 1 {
                            "Remove Missing Entry\u{2026}".into()
                        } else {
                            format!("Remove {} Missing Entries\u{2026}", missing.len()).into()
                        };
                    }
                }
                // The file itself is not there, but its folder may still be.
                let parent_exists = track
                    .path
                    .as_deref()
                    .and_then(media_import::source_path)
                    .and_then(|path| path.parent().map(|parent| parent.exists()))
                    .unwrap_or(false);
                if let Some(entry) = entries.iter_mut().find(|entry| entry.id == "reveal") {
                    entry.enabled = parent_exists;
                }
            }
            drop(current);
            w.set_context_row(row);
            w.set_context_x(at.x);
            w.set_context_y(at.y);
            w.set_context_entries(Rc::new(VecModel::from(entries)).into());
            w.set_context_open(true);
        });
    }
    {
        let view = view.clone();
        window.on_playlist_drag_data(move |row| {
            playlist_drag_payload(&action_tracks(&view.borrow(), row))
        });
    }
    window.on_playlist_can_accept(move |data| !playlist_drag_ids(&data).is_empty());
    {
        let weak = window.as_weak();
        window.on_open_lastfm(move || {
            let Some(w) = weak.upgrade() else { return };
            if let Err(error) = open_external_url("https://www.last.fm/login") {
                w.set_message(format!("Could not open sign-in page: {error}").into());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_scrobbling_panel_closed(move || {
            if let Some(w) = weak.upgrade() {
                w.set_scrobbling_panel_open(false);
            }
        });
        let weak = window.as_weak();
        window.on_lastfm_panel_closed(move || {
            if let Some(w) = weak.upgrade() {
                w.set_lastfm_panel_open(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let document = document.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        window.on_playlist_dropped(move |source, data| {
            let Some(w) = weak.upgrade() else { return };
            let tracks = playlist_drag_ids(&data);
            if tracks.is_empty() {
                return;
            }
            let playlist_id = view
                .borrow()
                .sources
                .get(source.max(0) as usize)
                .copied()
                .flatten();
            let Some(playlist_id) = playlist_id else {
                w.set_message("Drop onto a playlist in the sidebar.".into());
                return;
            };
            let outcome = {
                let mut current = view.borrow_mut();
                let Some(playlist) = current.library.playlists.get_mut(&playlist_id) else {
                    w.set_message("That playlist no longer exists.".into());
                    return;
                };
                let Membership::Explicit(items) = &mut playlist.membership else {
                    w.set_message("Smart playlists cannot accept a manual track drop.".into());
                    return;
                };
                let mut added = 0usize;
                for track in tracks {
                    if !items.contains(&track) {
                        items.push(track);
                        added += 1;
                    }
                }
                let name = playlist.name.clone();
                refresh_smart_playlists(&mut current.library);
                current.rebuild();
                (name, added)
            };
            refresh(&w, &view.borrow());
            if outcome.1 == 0 {
                w.set_message(format!("Already in \u{201c}{}\u{201d}.", outcome.0).into());
            } else if save_library(&w, &view, &document) {
                w.set_message(
                    format!(
                        "Added {} song{} to \u{201c}{}\u{201d}.",
                        outcome.1,
                        if outcome.1 == 1 { "" } else { "s" },
                        outcome.0
                    )
                    .into(),
                );
                publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_player_context_requested(move |at| {
            let Some(w) = weak.upgrade() else { return };
            let row = w.get_playing_row();
            if row >= 0 {
                w.invoke_row_context_clicked(row, at);
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_context_toggled(move |id| {
            let Some(w) = weak.upgrade() else { return };
            let id = id.to_string();
            if id == "artist-album-filter-close" || id == "artist-album-sort-close" {
                w.set_context_open(false);
                return;
            }
            if id == "artist-album-filter-clear" {
                view.borrow_mut().artist_album_filter.clear();
                refresh(&w, &view.borrow());
                let entries = artist_album_filter_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("artist-album-filter-genre:") {
                let mut current = view.borrow_mut();
                if value.is_empty() {
                    current.artist_album_filter.genres.clear();
                } else if let Some(existing) = current
                    .artist_album_filter
                    .genres
                    .iter()
                    .find(|active| active.eq_ignore_ascii_case(value))
                    .cloned()
                {
                    current.artist_album_filter.genres.remove(&existing);
                } else {
                    current.artist_album_filter.genres.insert(value.to_owned());
                }
                drop(current);
                refresh(&w, &view.borrow());
                let entries = artist_album_filter_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("artist-album-filter-decade:") {
                let mut current = view.borrow_mut();
                if value.is_empty() {
                    current.artist_album_filter.decades.clear();
                } else if let Ok(decade) = value.parse::<i32>() {
                    if !current.artist_album_filter.decades.remove(&decade) {
                        current.artist_album_filter.decades.insert(decade);
                    }
                }
                drop(current);
                refresh(&w, &view.borrow());
                let entries = artist_album_filter_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("artist-album-filter-rating:") {
                let mut current = view.borrow_mut();
                current.artist_album_filter.rating_min =
                    value.parse::<u8>().ok().filter(|stars| *stars > 0);
                drop(current);
                refresh(&w, &view.borrow());
                let entries = artist_album_filter_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("artist-album-sort:") {
                let sort = view::ArtistAlbumSort::from_saved(value);
                {
                    let mut current = view.borrow_mut();
                    current.artist_album_sort = sort;
                    if sort == view::ArtistAlbumSort::Rating {
                        current.artist_album_sort_descending = true;
                    }
                }
                refresh(&w, &view.borrow());
                let entries = artist_album_sort_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("artist-album-direction:") {
                view.borrow_mut().artist_album_sort_descending = value == "desc";
                refresh(&w, &view.borrow());
                let entries = artist_album_sort_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if id == "album-filter-close" || id == "album-sort-close" {
                w.set_context_open(false);
                return;
            }
            if id == "album-filter-clear" {
                view.borrow_mut().album_filter.clear();
                refresh(&w, &view.borrow());
                let entries = album_filter_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("album-filter-genre:") {
                let mut current = view.borrow_mut();
                if value.is_empty() {
                    current.album_filter.genres.clear();
                } else if let Some(existing) = current
                    .album_filter
                    .genres
                    .iter()
                    .find(|active| active.eq_ignore_ascii_case(value))
                    .cloned()
                {
                    current.album_filter.genres.remove(&existing);
                } else {
                    current.album_filter.genres.insert(value.to_owned());
                }
                drop(current);
                refresh(&w, &view.borrow());
                let entries = album_filter_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("album-filter-decade:") {
                let mut current = view.borrow_mut();
                if value.is_empty() {
                    current.album_filter.decades.clear();
                } else if let Ok(decade) = value.parse::<i32>() {
                    if !current.album_filter.decades.remove(&decade) {
                        current.album_filter.decades.insert(decade);
                    }
                }
                drop(current);
                refresh(&w, &view.borrow());
                let entries = album_filter_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("album-filter-rating:") {
                let mut current = view.borrow_mut();
                current.album_filter.rating_min =
                    value.parse::<u8>().ok().filter(|stars| *stars > 0);
                drop(current);
                refresh(&w, &view.borrow());
                let entries = album_filter_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("album-sort:") {
                let sort = view::AlbumSort::from_saved(value);
                {
                    let mut current = view.borrow_mut();
                    current.album_sort = sort;
                    if sort == view::AlbumSort::Rating {
                        current.album_sort_descending = true;
                    }
                }
                refresh(&w, &view.borrow());
                let entries = album_sort_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
                return;
            }
            if let Some(value) = id.strip_prefix("album-direction:") {
                view.borrow_mut().album_sort_descending = value == "desc";
                refresh(&w, &view.borrow());
                let entries = album_sort_entries(&view.borrow());
                w.set_context_entries(Rc::new(VecModel::from(entries)).into());
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        let document = document.clone();
        let enrich_stop = enrich_stop.clone();
        let enrich_sender = enrich_sender.clone();
        let current_cover = current_cover.clone();
        let rating_target = rating_target.clone();
        let context_tracks = context_tracks.clone();
        let context_source = context_source.clone();
        let context_group_rows = context_group_rows.clone();
        let activate = activate_row.clone();
        let sync = sync.clone();
        let remembered = remembered.clone();
        let play_events = play_events.clone();
        let availability_checker = availability_checker.clone();
        let undo = undo.clone();
        window.on_context_chosen(move |id| {
            let Some(w) = weak.upgrade() else { return };
            let row = w.get_context_row();
            let id = id.to_string();
            if id == "locate-file" || id == "locate-folder" {
                let ids = context_tracks.borrow().clone();
                if id == "locate-file" {
                    locate_files(&w, &view, &availability_checker, &undo, &document, &ids);
                } else {
                    locate_folder(&w, &view, &availability_checker, &undo, &document, &ids);
                }
                return;
            }
            if id == "recheck-missing" {
                let ids = context_tracks.borrow().clone();
                let mut current = view.borrow_mut();
                for id in &ids {
                    current.availability.remove(id);
                }
                drop(current);
                request_availability(&view.borrow(), &mut availability_checker.borrow_mut());
                w.set_message("Checking the selected files again\u{2026}".into());
                return;
            }
            if id == "copy-missing-path" {
                let ids = context_tracks.borrow().clone();
                let current = view.borrow();
                let text = ids
                    .iter()
                    .filter_map(|id| current.library.track(*id))
                    .filter_map(|track| track.path.as_deref().and_then(media_import::source_path))
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                drop(current);
                if text.is_empty() {
                    w.set_message("That entry has no file path to copy.".into());
                } else {
                    match eternal_windows::clipboard::set_text(&text) {
                        Ok(()) => w.set_message("File path copied.".into()),
                        Err(error) => {
                            w.set_message(format!("Could not copy the path: {error:#}").into())
                        }
                    }
                }
                return;
            }
            if id == "remove-missing-entry" {
                let ids = context_tracks.borrow().clone();
                remove_missing_entries(&w, &view, &undo, &document, &ids);
                return;
            }
            if let Some(raw) = id.strip_prefix("column-") {
                if let Ok(column) = raw.parse::<i32>() {
                    toggle_visible_column(&w, &view, &remembered, column);
                }
                return;
            }
            if id == "show-all-columns" {
                set_visible_columns(
                    &w,
                    &view,
                    &remembered,
                    state::ALL_VISIBLE_COLUMNS.to_vec(),
                );
                return;
            }
            if id == "reset-column-layout" {
                reset_column_layout(&w, &view, &remembered);
                return;
            }
            if let Some(raw) = id
                .strip_prefix("header-sort-asc-")
                .or_else(|| id.strip_prefix("header-sort-desc-"))
            {
                if let Ok(column) = raw.parse::<i32>() {
                    let ascending = id.starts_with("header-sort-asc-");
                    let current_column = view.borrow().effective_sort_column();
                    if current_column != column {
                        sort_by_column(&w, &view, &remembered, column);
                    }
                    if view.borrow().effective_sort_ascending() != ascending {
                        sort_by_column(&w, &view, &remembered, column);
                    }
                }
                return;
            }
            if let Some(raw) = id
                .strip_prefix("header-move-left-")
                .or_else(|| id.strip_prefix("header-move-right-"))
            {
                if let Ok(column) = raw.parse::<i32>() {
                    let presentation = view.borrow().presentation;
                    let columns = visible_columns(&remembered.borrow(), presentation);
                    if let Some(display) = columns.iter().position(|candidate| *candidate == column) {
                        let left = id.starts_with("header-move-left-");
                        let valid = if left {
                            display > 2
                        } else {
                            display + 1 < columns.len()
                        };
                        if valid {
                            let insert = if left { display - 1 } else { display + 2 };
                            move_visible_column(
                                &w,
                                &view,
                                &remembered,
                                column,
                                insert as i32,
                            );
                        }
                    }
                }
                return;
            }
            if let Some(raw) = id.strip_prefix("header-hide-") {
                if let Ok(column) = raw.parse::<i32>() {
                    toggle_visible_column(&w, &view, &remembered, column);
                }
                return;
            }
            if id == "header-show-all-columns" {
                set_visible_columns(
                    &w,
                    &view,
                    &remembered,
                    state::ALL_VISIBLE_COLUMNS.to_vec(),
                );
                return;
            }
            if id == "header-reset-column-layout" {
                reset_column_layout(&w, &view, &remembered);
                return;
            }
            if id == "play-group" || id == "shuffle-group" || id == "queue-group" {
                let rows = context_group_rows.borrow().clone().unwrap_or_default();
                if rows.is_empty() {
                    return;
                }
                let current = view.borrow_mut();
                if id == "queue-group" {
                    let ids: Vec<TrackId> = rows
                        .iter()
                        .filter_map(|row| current.visible.get(*row).copied())
                        .collect();
                    let items = current.queue_items_for(&ids);
                    drop(current);
                    match items {
                        Ok(items) => {
                            let count = items.len();
                            player.queue_append(items);
                            refresh(&w, &view.borrow());
                            w.set_message(format!("Added {count} song{} to the queue.", if count == 1 { "" } else { "s" }).into());
                        }
                        Err(error) => w.set_message(error.to_string().into()),
                    }
                } else {
                    let result = current.queue_for_rows(&rows, 0);
                    let shuffle = id == "shuffle-group";
                    drop(current);
                    match result {
                        Ok((queue, selected)) => {
                            if shuffle { player.set_shuffle(true); }
                            match player.set_queue_at(queue, selected) {
                                Ok(()) => {
                                    player.play();
                                    refresh(&w, &view.borrow());
                                }
                                Err(error) => w.set_message(error.to_string().into()),
                            }
                        }
                        Err(error) => w.set_message(error.to_string().into()),
                    }
                }
                return;
            }
            if id == "play-source" || id == "shuffle-source" || id == "queue-source" {
                let Some(source) = *context_source.borrow() else { return };
                let mut current = view.borrow_mut();
                if source >= current.sources.len() {
                    return;
                }
                current.missing_only = false;
                current.selected_source = source;
                current.presentation = if source == 0 {
                    view::LibraryPresentation::Songs
                } else {
                    view::LibraryPresentation::Playlists
                };
                current.rebuild();
                w.set_library_view(current.presentation.tab_index());
                remembered.borrow_mut().library_presentation =
                    Some(current.presentation.saved().into());
                remembered.borrow().save();
                let ids = current.visible.clone();
                if id == "queue-source" {
                    let items = current.queue_items_for(&ids);
                    drop(current);
                    match items {
                        Ok(items) => {
                            let count = items.len();
                            player.queue_append(items);
                            refresh(&w, &view.borrow());
                            w.set_message(format!("Added {count} song{} to the queue.", if count == 1 { "" } else { "s" }).into());
                        }
                        Err(error) => w.set_message(error.to_string().into()),
                    }
                } else {
                    let rows: Vec<usize> = (0..current.visible.len()).collect();
                    let result = current.queue_for_rows(&rows, 0);
                    let shuffle = id == "shuffle-source";
                    drop(current);
                    match result {
                        Ok((queue, selected)) => {
                            if shuffle { player.set_shuffle(true); }
                            match player.set_queue_at(queue, selected) {
                                Ok(()) => {
                                    player.play();
                                    refresh(&w, &view.borrow());
                                }
                                Err(error) => w.set_message(error.to_string().into()),
                            }
                        }
                        Err(error) => w.set_message(error.to_string().into()),
                    }
                }
                return;
            }
            if id == "toggle-playlist-pin" {
                let Some(source) = *context_source.borrow() else { return };
                let outcome = {
                    let mut current = view.borrow_mut();
                    let Some(playlist_id) =
                        current.sources.get(source).copied().flatten()
                    else {
                        return;
                    };
                    let Some(playlist) = current.library.playlists.get_mut(&playlist_id) else {
                        return;
                    };
                    playlist.pinned = !playlist.pinned;
                    let pinned = playlist.pinned;
                    let name = playlist.name.clone();
                    current.library.revision =
                        current.library.revision.saturating_add(1);
                    current.rebuild_sources(Some(playlist_id));
                    (name, pinned)
                };
                {
                    let current = view.borrow();
                    refresh_sources(&w, &current);
                    refresh(&w, &current);
                }
                if save_library(&w, &view, &document) {
                    w.set_message(
                        if outcome.1 {
                            format!("Pinned \u{201c}{}\u{201d} to Playlists.", outcome.0)
                        } else {
                            format!("Unpinned \u{201c}{}\u{201d}.", outcome.0)
                        }
                        .into(),
                    );
                    publish_library_to_sync(
                        &w,
                        &view,
                        &sync,
                        &remembered,
                        &play_events,
                    );
                }
                return;
            }
            if let Some(raw) = id.strip_prefix("add-to-playlist-") {
                let Ok(playlist_id) = raw.parse::<u64>().map(PlaylistId) else { return };
                let targets = context_tracks.borrow().clone();
                if targets.is_empty() { return; }
                let outcome = {
                    let mut current = view.borrow_mut();
                    let Some(playlist) = current.library.playlists.get_mut(&playlist_id) else {
                        w.set_message("That playlist no longer exists.".into());
                        return;
                    };
                    let Membership::Explicit(items) = &mut playlist.membership else {
                        w.set_message("Smart playlists cannot accept a manual track drop.".into());
                        return;
                    };
                    let mut added = 0usize;
                    for track in targets {
                        if !items.contains(&track) {
                            items.push(track);
                            added += 1;
                        }
                    }
                    let name = playlist.name.clone();
                    refresh_smart_playlists(&mut current.library);
                    current.rebuild();
                    (name, added)
                };
                refresh(&w, &view.borrow());
                if outcome.1 == 0 {
                    w.set_message(format!("Already in \u{201c}{}\u{201d}.", outcome.0).into());
                } else if save_library(&w, &view, &document) {
                    w.set_message(format!(
                        "Added {} song{} to \u{201c}{}\u{201d}.",
                        outcome.1,
                        if outcome.1 == 1 { "" } else { "s" },
                        outcome.0
                    ).into());
                    publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                }
                return;
            }
            if id == "paste-info-artwork" { w.invoke_artwork_paste(); return; }
            if id == "paste-playing-artwork" { w.invoke_open_playing_artwork(true); return; }
            if id == "find-info-artwork" { w.invoke_artwork_find_online(); return; }
            if id == "find-playing-artwork" { w.invoke_open_playing_artwork(false); return; }
            if w.get_disc_open() && id == "play" {
                w.invoke_disc_activate(row);
                return;
            }
            if id == "open-disc" {
                w.invoke_disc_selected(w.get_selected_disc());
                return;
            }
            w.set_selected_row(row);
            if let Some(stars) = id.strip_prefix("set-rating-").and_then(|value| value.parse::<u8>().ok()).filter(|stars| *stars <= 5) {
                let Some(track) = rating_target.borrow_mut().take() else { return };
                let ids = { let current = view.borrow();
                    if current.selected_tracks().contains(&track) { current.selected_tracks() } else { vec![track] }
                };
                for id in &ids {
                    if let Err(error) = view.borrow_mut().library.set_track_rating(*id, Some(stars * 20)) {
                        w.set_message(error.into()); return;
                    }
                }
                {
                    let mut current = view.borrow_mut();
                    refresh_smart_playlists(&mut current.library); current.rebuild();
                }
                refresh_sources(&w, &view.borrow()); refresh(&w, &view.borrow());
                let selected = view.borrow().visible.iter().position(|id| *id == track).map(|row| row as i32).unwrap_or(-1);
                w.set_selected_row(selected);
                if save_library(&w, &view, &document) {
                    w.set_message(if document.borrow().is_none() {
                        "Rating changed for this session only; no library file is open.".into()
                    } else if stars == 0 { "Rating cleared.".into() }
                    else { format!("Rating saved for {} song(s): {stars} star(s).", ids.len()).into() });
                }
                publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                return;
            }
            if let Some(stars) = id.strip_prefix("set-album-rating-").and_then(|value| value.parse::<u8>().ok()).filter(|stars| *stars <= 5) {
                let Some(track) = rating_target.borrow_mut().take() else { return };
                let album_ids = {
                    let current = view.borrow();
                    current
                        .album_groups()
                        .iter()
                        .find(|group| group.track_ids.contains(&track))
                        .map(|group| group.track_ids.clone())
                        .unwrap_or_default()
                };
                if album_ids.is_empty() {
                    w.set_message("The selected song has no album group.".into());
                    return;
                }
                if let Err(error) = view
                    .borrow_mut()
                    .library
                    .set_album_rating(&album_ids, Some(stars * 20))
                {
                    w.set_message(error.into());
                    return;
                }
                {
                    let mut current = view.borrow_mut();
                    refresh_smart_playlists(&mut current.library);
                    current.rebuild();
                }
                refresh_sources(&w, &view.borrow());
                refresh(&w, &view.borrow());
                let selected = view
                    .borrow()
                    .visible
                    .iter()
                    .position(|id| *id == track)
                    .map(|row| row as i32)
                    .unwrap_or(-1);
                w.set_selected_row(selected);
                if save_library(&w, &view, &document) {
                    w.set_message(if document.borrow().is_none() {
                        "Album rating changed for this session only; no library file is open.".into()
                    } else if stars == 0 {
                        "Album rating cleared.".into()
                    } else {
                        format!(
                            "Album rating saved for {} song(s): {stars} star(s).",
                            album_ids.len()
                        )
                        .into()
                    });
                }
                publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                return;
            }
            if id == "album-get-info" {
                let ids = context_tracks.borrow().clone();
                let current = view.borrow();
                let Some(opened) = album_info::AlbumInfoSession::for_tracks(&current, ids) else {
                    return;
                };
                if album_info::populate(&w, &current, &opened) {
                    *album_info_session.borrow_mut() = Some(opened);
                    w.set_album_info_open(true);
                }
                return;
            }
            if id == "identify-album" {
                let ids = context_tracks.borrow().clone();
                if ids.is_empty() {
                    return;
                }
                let (album, artist) = {
                    let current = view.borrow();
                    let first = ids.iter().find_map(|id| current.library.track(*id));
                    let album = first.and_then(|t| t.album.clone()).unwrap_or_default();
                    let artist = first
                        .and_then(|t| t.album_artist.clone().or_else(|| t.artist.clone()))
                        .unwrap_or_default();
                    (album, artist)
                };
                let weak = w.as_weak();
                let state = identify_state.clone();
                let track_state_clear = identify_track_state.clone();
                let track_pending_clear = identify_track_pending.clone();
                let pending_clear = identify_pending.clone();
                let ids_for_thread = ids.clone();
                *track_state_clear.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *track_pending_clear.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *pending_clear.lock().unwrap_or_else(|e| e.into_inner()) = None;
                w.set_identify_title("Identify Album".into());
                w.set_identify_status("Searching MusicBrainz\u{2026}".into());
                w.set_identify_candidates(Rc::new(VecModel::from(Vec::<SharedString>::new())).into());
                w.set_identify_selected(-1);
                w.set_identify_open(true);
                w.set_message("Searching MusicBrainz\u{2026}".into());
                std::thread::spawn(move || {
                    let result = album_identify::search_releases(&album, &artist);
                    let _ = weak.upgrade_in_event_loop(move |w| match result {
                        Ok(candidates) => {
                            let lines: Vec<SharedString> = candidates
                                .iter()
                                .map(|c| {
                                    let year = c.year.map(|y| y.to_string()).unwrap_or_else(|| "?".into());
                                    let tracks = c
                                        .track_count
                                        .map(|n| n.to_string())
                                        .unwrap_or_else(|| "?".into());
                                    format!(
                                        "{} \u{2014} {} ({year}, {tracks} tracks) [{}]",
                                        c.title, c.artist, c.id
                                    )
                                    .into()
                                })
                                .collect();
                            let status = if lines.is_empty() {
                                "No MusicBrainz release candidates found.".to_string()
                            } else {
                                format!("{} candidate(s). Select one, then Apply.", lines.len())
                            };
                            w.set_identify_status(status.into());
                            w.set_identify_candidates(Rc::new(VecModel::from(lines)).into());
                            w.set_identify_selected(if candidates.is_empty() { -1 } else { 0 });
                            *state.lock().unwrap_or_else(|e| e.into_inner()) = Some((ids_for_thread, candidates));
                        }
                        Err(e) => {
                            w.set_identify_status(format!("Metadata search failed: {e}").into());
                        }
                    });
                });
                return;
            }
            match id.as_str() {
                "rating-menu" => {
                    let Some(track) = *rating_target.borrow() else { return };
                    let current = view.borrow(); let Some(track) = current.library.track(track) else { return };
                    w.set_context_entries(Rc::new(VecModel::from(menus::rating_entries(track.rating))).into());
                    w.set_context_open(true);
                }
                "album-rating-menu" => {
                    let Some(track) = *rating_target.borrow() else { return };
                    let current = view.borrow(); let Some(track) = current.library.track(track) else { return };
                    w.set_context_entries(Rc::new(VecModel::from(menus::album_rating_entries(track.album_rating))).into());
                    w.set_context_open(true);
                }
                "play" => activate(row),
                "play-next" | "add-to-queue" => {
                    let ids = action_tracks(&view.borrow(), row);
                    if ids.is_empty() {
                        return;
                    }
                    let items = view.borrow().queue_items_for(&ids);
                    match items {
                        Ok(items) => {
                            let count = items.len();
                            if id == "play-next" {
                                player.queue_next(items);
                                w.set_message(
                                    if count == 1 {
                                        "Playing next.".to_owned()
                                    } else {
                                        format!("Playing {count} songs next.")
                                    }
                                    .into(),
                                );
                            } else {
                                player.queue_append(items);
                                w.set_message(
                                    if count == 1 {
                                        "Added to queue.".to_owned()
                                    } else {
                                        format!("Added {count} songs to the queue.")
                                    }
                                    .into(),
                                );
                            }
                        }
                        Err(error) => w.set_message(error.to_string().into()),
                    }
                }
                "play-album" | "shuffle-album" => {
                    let shuffle = id == "shuffle-album";
                    let result = {
                        let current = view.borrow();
                        let row = row.max(0) as usize;
                        let groups = current.album_groups();
                        let Some(group) = groups.iter().find(|group| group.rows.contains(&row)) else {
                            return;
                        };
                        let Some(track_index) = group.rows.iter().position(|candidate| *candidate == row) else {
                            return;
                        };
                        current.queue_for_rows(&group.rows, track_index)
                    };
                    match result {
                        Ok((queue, selected)) => {
                            if shuffle { player.set_shuffle(true); }
                            match player.set_queue_at(queue, selected) {
                                Ok(()) => player.play(),
                                Err(error) => w.set_message(error.to_string().into()),
                            }
                        }
                        Err(error) => w.set_message(error.to_string().into()),
                    }
                }
                "play-artist" | "shuffle-artist" => {
                    let shuffle = id == "shuffle-artist";
                    let result = {
                        let current = view.borrow();
                        let Some(track) = current.track_at(row).and_then(|id| current.library.track(id)) else {
                            return;
                        };
                        let artist = track.artist.as_deref().unwrap_or_default().to_lowercase();
                        let first = current.visible.iter().position(|id| {
                            current.library.track(*id).is_some_and(|candidate| {
                                candidate.artist.as_deref().unwrap_or_default().to_lowercase() == artist
                            })
                        });
                        first.map(|first| current.playback_queue(first))
                    };
                    match result {
                        Some(Ok((queue, selected))) => {
                            if shuffle { player.set_shuffle(true); }
                            match player.set_queue_at(queue, selected) {
                                Ok(()) => player.play(),
                                Err(error) => w.set_message(error.to_string().into()),
                            }
                        }
                        Some(Err(error)) => w.set_message(error.to_string().into()),
                        None => {}
                    }
                }
                "get-info" => {
                    if w.get_can_get_info() {
                        w.invoke_open_info();
                    }
                }
                "find-metadata" => {
                    let row_track = {
                        let current = view.borrow();
                        let row = row.max(0) as usize;
                        current
                            .visible
                            .get(row)
                            .copied()
                            .and_then(|id| current.library.track(id).cloned())
                    };
                    if let Some(track) = row_track {
                        let title = track.name.clone().unwrap_or_default();
                        let artist = track.artist.clone().unwrap_or_default();
                        let weak = w.as_weak();
                        let state = identify_track_state.clone();
                        let album_state = identify_state.clone();
                        let pending_clear = identify_pending.clone();
                        let track_pending_clear = identify_track_pending.clone();
                        *album_state.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        *state.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        *track_pending_clear.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        *pending_clear.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        w.set_identify_title("Identify Track".into());
                        w.set_identify_status("Searching MusicBrainz\u{2026}".into());
                        w.set_identify_candidates(Rc::new(VecModel::from(Vec::<SharedString>::new())).into());
                        w.set_identify_selected(-1);
                        w.set_identify_open(true);
                        w.set_message("Searching MusicBrainz\u{2026}".into());
                        let track_id = track.track_id;
                        std::thread::spawn(move || {
                            let result = album_identify::search_recordings(&title, &artist);
                            let _ = weak.upgrade_in_event_loop(move |w| {
                                match result {
                                Ok(candidates) => {
                                    let lines: Vec<SharedString> = candidates
                                        .iter()
                                        .map(|c| {
                                            let year = c.year.map(|y| y.to_string()).unwrap_or_else(|| "?".into());
                                            let dur = c.duration_ms.map(|ms| format!("{}:{:02}", ms / 60000, (ms / 1000) % 60)).unwrap_or_else(|| "?".into());
                                            format!("{} \u{2014} {} [{} / {year} / {dur}]", c.title, c.artist, c.album).into()
                                        })
                                        .collect();
                                    let status = if lines.is_empty() {
                                        "No MusicBrainz recording candidates found.".to_string()
                                    } else {
                                        format!("{} candidate(s). Select one, then Apply.", lines.len())
                                    };
                                    w.set_identify_status(status.clone().into());
                                    w.set_identify_candidates(Rc::new(VecModel::from(lines)).into());
                                    w.set_identify_selected(if candidates.is_empty() { -1 } else { 0 });
                                    w.set_message(status.into());
                                    *state.lock().unwrap_or_else(|e| e.into_inner()) = Some((track_id, candidates));
                                }
                                Err(e) => {
                                    let msg = format!("Metadata search failed: {e}");
                                    w.set_identify_status(msg.clone().into());
                                    w.set_message(msg.into());
                                }
                            }});

                        });
                    } else {
                        w.invoke_status_notice("Select a track to find metadata.".into());
                    }
                }
                "reveal" => {
                    if let Some(path) = selected_track_path(&view.borrow(), row) {
                        if let Err(error) = eternal_windows::shell::reveal(&path) {
                            w.set_message(error.to_string().into());
                        }
                    }
                }
                "convert" => {
                    if let Some(path) = convertible_selection(&w, &view, &player) {
                        w.set_conversion_source(0);
                        w.set_conversion_open(true);
                        w.invoke_conversion_queue_add(path.to_string_lossy().into_owned().into());
                    }
                }
                "artwork" => {
                    // One album, not the library: the operator pointed at this
                    // song, so only what it needs is looked up.
                    let (jobs, skipped) = {
                        let current = view.borrow();
                        let entries = current.track_at(row).and_then(|id| {
                            let track = current.library.track(id)?;
                            let needs_cover = track.artwork_count.unwrap_or(0) == 0
                                && artwork::fetched_cover(id).is_none();
                            Some((
                                id,
                                track.artist.as_deref(),
                                track.album.as_deref(),
                                track.display_name(),
                                needs_cover,
                                track.explicit.is_none(),
                            ))
                        });
                        entries.map(|entry| enrich::plan(std::iter::once(entry))).unwrap_or_default()
                    };
                    if jobs.is_empty() {
                        w.set_message(
                            "There is nothing to look up for this song: it has no artist to check a match against."
                                .into(),
                        );
                    } else if enrich_stop.borrow().is_some() {
                        w.set_message("A catalogue lookup is already running.".into());
                    } else {
                        let flag = Arc::new(AtomicBool::new(false));
                        *enrich_stop.borrow_mut() = Some(flag.clone());
                        enrich::spawn(jobs, skipped, flag, enrich_sender.clone());
                    }
                }
                "copy" => copy_song_details(&w, &view.borrow()),
                "import-disc" => open_cd_import(&w),
                "copy-disc-track" => {
                    // The row is [number, name, time, artist, album, genre] as
                    // the CD page lays it out; a disc that no catalogue named
                    // has empty artist and album, which is said rather than
                    // copied as a dangling dash.
                    let rows = w.get_disc_track_rows();
                    let Some(cells) = rows.row_data(row.max(0) as usize) else {
                        return;
                    };
                    let cell = |index: usize| {
                        cells
                            .row_data(index)
                            .map(|value| value.to_string())
                            .unwrap_or_default()
                    };
                    let name = cell(1);
                    let artist = cell(3);
                    let album = cell(4);
                    let mut text = name.clone();
                    if !artist.is_empty() {
                        text.push('\n');
                        text.push_str(&artist);
                        if !album.is_empty() {
                            text.push_str(" - ");
                            text.push_str(&album);
                        }
                    }
                    match eternal_windows::clipboard::set_text(&text) {
                        Ok(()) => w.set_message("Track details copied.".into()),
                        Err(error) => w.set_message(format!("Could not copy: {error:#}").into()),
                    }
                }
                "copy-cover" => {
                    let original = player.status().current_track.and_then(|id| view.borrow().library.track(id).and_then(|track| track.path.as_deref()).and_then(media_import::source_path));
                    if let Some(source) = original {
                        match artwork_edit::copy_primary(&source) {
                            Ok(true) => { w.set_message("Cover art copied.".into()); return; }
                            Ok(false) => {}
                            Err(error) => { w.set_message(format!("Could not copy original artwork: {error:#}").into()); return; }
                        }
                    }
                    let cover = current_cover.borrow().clone();
                    match cover {
                        Some(path) => match eternal_windows::clipboard::set_image(&path) {
                            Ok(()) => w.set_message("Cover art copied.".into()),
                            Err(error) => {
                                w.set_message(format!("Could not copy the cover: {error:#}").into())
                            }
                        },
                        None => w.set_message("There is no cover to copy.".into()),
                    }
                }
                "open-cover-folder" => {
                    let cover = current_cover.borrow().clone();
                    if let Some(path) = cover {
                        if let Err(error) = eternal_windows::shell::reveal(&path) {
                            w.set_message(error.to_string().into());
                        }
                    }
                }
                "delete" => ask_to_delete(&w),
                "toggle-check" => {
                    let outcome = {
                        let mut current = view.borrow_mut();
                        let Some(id) = current.track_at(row) else { return };
                        let checked = current
                            .library
                            .track(id)
                            .map(|track| track.media.disabled != Some(true))
                            .unwrap_or(true);
                        let ids = action_tracks(&current, row);
                        ids.into_iter().try_for_each(|id| current.library.set_track_checked(id, !checked)).map(|()| checked)
                    };
                    match outcome {
                        Ok(_) => {
                            {
                                let mut current = view.borrow_mut();
                                current.rebuild();
                            }
                            refresh(&w, &view.borrow());
                            save_library(&w, &view, &document);
                        }
                        Err(error) => w.set_message(error.into()),
                    }
                }
                _ => {}
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_conversion_add_selection(move || {
            let Some(w) = weak.upgrade() else { return };
            match convertible_selection(&w, &view, &player) {
                Some(path) => {
                    w.invoke_conversion_queue_add(path.to_string_lossy().into_owned().into())
                }
                None => w.set_conversion_status(
                    "Select a song in the library, or play one, then add it again.".into(),
                ),
            }
        });
    }

    {
        let weak = window.as_weak();
        let view = view.clone();
        let stop = enrich_stop.clone();
        let sender = enrich_sender.clone();
        window.on_get_missing_metadata(move || {
            let Some(w) = weak.upgrade() else { return };
            if stop.borrow().is_some() {
                w.set_message("A catalogue lookup is already running.".into());
                return;
            }
            let (jobs, skipped) = {
                let current = view.borrow();
                let entries = current.visible.iter().filter_map(|id| {
                    let track = current.library.track(*id)?;
                    // A file that already carries a picture keeps it, so only
                    // tracks that would otherwise show nothing are fetched for.
                    let needs_cover = track.artwork_count.unwrap_or(0) == 0
                        && artwork::fetched_cover(*id).is_none();
                    Some((
                        *id,
                        track.artist.as_deref(),
                        track.album.as_deref(),
                        track.display_name(),
                        needs_cover,
                        track.explicit.is_none(),
                    ))
                });
                enrich::plan(entries)
            };
            if jobs.is_empty() {
                diagnostics::log("metadata", "nothing to look up");
                w.set_message(
                    format!(
                        "Nothing to look up: {skipped} track(s) have no artist to check a match against."
                    )
                    .into(),
                );
                return;
            }
            let total = jobs.len();
            let flag = Arc::new(AtomicBool::new(false));
            *stop.borrow_mut() = Some(flag.clone());
            diagnostics::log("metadata", &format!("looking up {total} item(s)"));
            w.set_message(format!("Looking up {total} item(s)\u{2026}").into());
            enrich::spawn(jobs, skipped, flag, sender.clone());
        });
    }
    {
        let weak = window.as_weak();
        let import = begin_import.clone();
        window.on_import_library(move || match picker::choose_library() {
            Ok(Some(path)) => import(path, false),
            Ok(None) => {}
            Err(e) => {
                if let Some(w) = weak.upgrade() {
                    w.set_message(e.to_string().into());
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let clicks = row_clicks.clone();
        let remembered = remembered.clone();
        window.on_library_view_changed(move |index| {
            let Some(presentation) = view::LibraryPresentation::from_tab(index) else {
                return;
            };
            clicks.borrow_mut().reset();
            let Some(w) = weak.upgrade() else { return };
            close_cd_import_if_open(&w);
            let mut view = view.borrow_mut();
            if view.presentation == presentation {
                if presentation == view::LibraryPresentation::Playlists && view.selected_source != 0
                {
                    view.missing_only = false;
                    view.selected_source = 0;
                    view.rebuild();
                    refresh(&w, &view);
                }
                return;
            }
            let started = std::time::Instant::now();
            view.remember_position(w.get_selected_row(), w.get_table_scroll());
            view.missing_only = false;
            view.presentation = presentation;
            if presentation == view::LibraryPresentation::Playlists {
                view.selected_source = 0;
                view.reset_playlist_sort();
            }
            // Move the selected tab immediately; the model swap below can take
            // a few frames, and leaving the old tab highlighted makes a quick
            // switch look unresponsive.
            w.set_library_view(presentation.tab_index());
            view.rebuild();
            let rebuilt = started.elapsed();
            remembered.borrow_mut().library_presentation = Some(presentation.saved().into());
            remembered.borrow().save();
            apply_table_layout(&w, &remembered.borrow(), presentation);
            w.set_table_scroll(0.0);
            refresh(&w, &view);
            let elapsed = started.elapsed();
            diagnostics::log(
                "view",
                &format!(
                    "switched to {} in {} ms (rebuild {} ms)",
                    presentation.saved(),
                    elapsed.as_millis(),
                    rebuilt.as_millis()
                ),
            );
            let position = view.recalled_position();
            w.set_selected_row(position.row);
            w.set_table_scroll(position.scroll.min(w.get_table_scroll_limit()));
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let remembered = remembered.clone();
        window.on_toggle_column_browser(move || {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            if current.presentation == view::LibraryPresentation::Songs {
                current.column_browser = !current.column_browser;
                current.rebuild();
                remembered.borrow_mut().column_browser = Some(current.column_browser);
                remembered.borrow().save();
                refresh_preserving_frame(&w, &current);
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_browser_selected(move |column, index| {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            let value = {
                let choices = match column {
                    0 => &current.browser_genres,
                    1 => &current.browser_artists,
                    2 => &current.browser_albums,
                    3 => &current.browser_composers,
                    4 => &current.browser_groupings,
                    _ => return,
                };
                let Some(choice) = choices.get(index.max(0) as usize) else {
                    return;
                };
                (!choice.value.is_empty()).then(|| choice.value.clone())
            };
            match column {
                0 => {
                    current.browser_genre = value;
                    current.browser_artist = None;
                    current.browser_album = None;
                    current.browser_composer = None;
                    current.browser_grouping = None;
                }
                1 => {
                    current.browser_artist = value;
                    current.browser_album = None;
                    current.browser_composer = None;
                    current.browser_grouping = None;
                }
                2 => {
                    current.browser_album = value;
                    current.browser_composer = None;
                    current.browser_grouping = None;
                }
                3 => {
                    current.browser_composer = value;
                    current.browser_grouping = None;
                }
                4 => {
                    current.browser_grouping = value;
                }
                _ => return,
            }
            current.rebuild();
            w.set_table_scroll(0.0);
            refresh(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_browser_lead_artists_only_changed(move |enabled| {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            current.browser_lead_artists_only = enabled;
            current.browser_artist = None;
            current.rebuild();
            w.set_table_scroll(0.0);
            refresh(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_group_browser_artist_query_changed(move |query| {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            current.artist_query = query.to_string();
            current.artist_group_index = 0;
            refresh(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_artist_all_credits_changed(move |enabled| {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            current.artist_all_credits = enabled;
            current.artist_group_index = 0;
            current.rebuild();
            w.set_artist_all_credits(enabled);
            refresh(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_group_browser_selected(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            let groups = match current.presentation {
                view::LibraryPresentation::Artists => (*artist_groups(&current)).clone(),
                view::LibraryPresentation::Genres => {
                    named_groups(&current, "Unknown Genre", |track| track.genre.as_deref())
                }
                _ => return,
            };
            if groups.is_empty() {
                return;
            }
            let index = index.clamp(0, groups.len().saturating_sub(1) as i32);
            if current.presentation == view::LibraryPresentation::Artists {
                current.artist_group_index = index as usize;
            } else {
                current.genre_group_index = index as usize;
            }
            if let Some(group) = groups.get(index as usize) {
                if let Some(row) = group.rows.first() {
                    w.set_selected_row(*row as i32);
                }
            }
            refresh(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_group_browser_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let groups = match current.presentation {
                view::LibraryPresentation::Artists => (*artist_groups(&current)).clone(),
                view::LibraryPresentation::Genres => {
                    named_groups(&current, "Unknown Genre", |track| track.genre.as_deref())
                }
                _ => return,
            };
            let Some(group) = groups.get(index.max(0) as usize) else {
                return;
            };
            play_named_group(&w, &current, &player, group, 0);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_group_browser_play_artist(move || {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let groups = match current.presentation {
                view::LibraryPresentation::Artists => (*artist_groups(&current)).clone(),
                view::LibraryPresentation::Genres => {
                    named_groups(&current, "Unknown Genre", |track| track.genre.as_deref())
                }
                _ => return,
            };
            let focus = if current.presentation == view::LibraryPresentation::Artists {
                current.artist_group_index
            } else {
                current.genre_group_index
            };
            let Some(group) = groups.get(focus) else {
                return;
            };
            play_named_group(&w, &current, &player, group, 0);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_group_browser_shuffle_artist(move || {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let groups = match current.presentation {
                view::LibraryPresentation::Artists => (*artist_groups(&current)).clone(),
                view::LibraryPresentation::Genres => {
                    named_groups(&current, "Unknown Genre", |track| track.genre.as_deref())
                }
                _ => return,
            };
            let focus = if current.presentation == view::LibraryPresentation::Artists {
                current.artist_group_index
            } else {
                current.genre_group_index
            };
            let Some(group) = groups.get(focus) else {
                return;
            };
            if group.rows.is_empty() {
                return;
            }
            match current.queue_for_rows(&group.rows, 0) {
                Ok((queue, selected)) => match player.set_queue_at(queue, selected) {
                    Ok(()) => {
                        player.set_shuffle(true);
                        player.play();
                        refresh(&w, &current);
                    }
                    Err(error) => w.set_message(error.to_string().into()),
                },
                Err(error) => w.set_message(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_group_browser_track_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let groups = match current.presentation {
                view::LibraryPresentation::Artists => (*artist_groups(&current)).clone(),
                view::LibraryPresentation::Genres => {
                    named_groups(&current, "Unknown Genre", |track| track.genre.as_deref())
                }
                _ => return,
            };
            let focus = if current.presentation == view::LibraryPresentation::Artists {
                current.artist_group_index
            } else {
                current.genre_group_index
            };
            let Some(group) = groups.get(focus) else {
                return;
            };
            play_named_group(&w, &current, &player, group, index.max(0) as usize);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_group_browser_album_opened(move |row| {
            let Some(w) = weak.upgrade() else { return };
            let (title, subtitle, tracks) = {
                let current = view.borrow();
                if current.presentation != view::LibraryPresentation::Artists {
                    return;
                }
                let Some(track) = current.track_at(row) else {
                    return;
                };
                let groups = current.album_groups();
                let Some(album) = groups.iter().find(|album| album.track_ids.contains(&track))
                else {
                    return;
                };
                let count = album.track_ids.len();
                (
                    album.title.clone(),
                    format!(
                        "{} \u{00b7} {count} track{}",
                        album_artist_label(&album.artist, album.year),
                        if count == 1 { "" } else { "s" }
                    ),
                    tracks_for_rows(&current, &album.rows),
                )
            };
            w.set_group_browser_album_title(title.into());
            w.set_group_browser_album_subtitle(subtitle.into());
            w.set_group_browser_album_tracks(Rc::new(VecModel::from(tracks)).into());
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_group_browser_appears_track_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let model = w.get_group_browser_appears_tracks();
            let rows: Vec<usize> = (0..model.row_count())
                .filter_map(|row| model.row_data(row))
                .map(|track| track.library_row.max(0) as usize)
                .collect();
            if rows.is_empty() {
                return;
            }
            let current = view.borrow();
            match current.queue_for_rows(&rows, index.min(rows.len() - 1)) {
                Ok((queue, selected)) => match player.set_queue_at(queue, selected) {
                    Ok(()) => {
                        player.play();
                        refresh(&w, &current);
                    }
                    Err(error) => w.set_message(error.to_string().into()),
                },
                Err(error) => w.set_message(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_group_browser_collaboration_track_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let model = w.get_group_browser_collaboration_tracks();
            let rows: Vec<usize> = (0..model.row_count())
                .filter_map(|row| model.row_data(row))
                .map(|track| track.library_row.max(0) as usize)
                .collect();
            if rows.is_empty() {
                return;
            }
            let current = view.borrow();
            match current.queue_for_rows(&rows, index.min(rows.len() - 1)) {
                Ok((queue, selected)) => match player.set_queue_at(queue, selected) {
                    Ok(()) => {
                        player.play();
                        refresh(&w, &current);
                    }
                    Err(error) => w.set_message(error.to_string().into()),
                },
                Err(error) => w.set_message(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_group_browser_top_track_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let model = w.get_group_browser_top_tracks();
            let rows: Vec<usize> = (0..model.row_count())
                .filter_map(|row| model.row_data(row))
                .map(|track| track.library_row.max(0) as usize)
                .collect();
            if rows.is_empty() {
                return;
            }
            let current = view.borrow();
            match current.queue_for_rows(&rows, index.min(rows.len() - 1)) {
                Ok((queue, selected)) => match player.set_queue_at(queue, selected) {
                    Ok(()) => {
                        player.play();
                        refresh(&w, &current);
                    }
                    Err(error) => w.set_message(error.to_string().into()),
                },
                Err(error) => w.set_message(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_group_browser_album_track_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            let model = w.get_group_browser_album_tracks();
            let rows: Vec<usize> = (0..model.row_count())
                .filter_map(|row| model.row_data(row))
                .map(|track| track.library_row.max(0) as usize)
                .collect();
            if rows.is_empty() {
                return;
            }
            let current = view.borrow();
            match current.queue_for_rows(&rows, index.min(rows.len() - 1)) {
                Ok((queue, selected)) => match player.set_queue_at(queue, selected) {
                    Ok(()) => {
                        player.play();
                        refresh(&w, &current);
                    }
                    Err(error) => w.set_message(error.to_string().into()),
                },
                Err(error) => w.set_message(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_album_grid_selected(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            let groups = current.album_groups();
            if groups.is_empty() {
                return;
            }
            let index = index.clamp(0, groups.len().saturating_sub(1) as i32);
            let changed_selection =
                current.album_grid_index != index as usize && !current.selection.is_empty();
            if current.album_grid_index != index as usize {
                current.selection.clear();
            }
            current.album_grid_index = index as usize;
            if let Some(group) = groups.get(index as usize) {
                if let Some(row) = group.rows.first() {
                    w.set_selected_row(*row as i32);
                }
            }
            // A plain unfold changes only the panel. Rebuilding the grid here
            // recreated every cover model on each click; clearing a multi-
            // album selection is the one case that still needs the full pass.
            if changed_selection {
                refresh(&w, &current);
            } else {
                refresh_album_grid_panel(&w, &current);
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_album_grid_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let Some(group) = current.album_groups().get(index.max(0) as usize).cloned() else {
                return;
            };
            play_album_group(&w, &current, &player, &group, 0, false);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_album_grid_track_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let selected = w.get_album_grid_current().max(0) as usize;
            let Some(group) = current.album_groups().get(selected).cloned() else {
                return;
            };
            play_album_group(&w, &current, &player, &group, index.max(0) as usize, false);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_cover_flow_selected(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            let len = current.album_groups().len();
            if len == 0 {
                return;
            }
            let index = index.clamp(0, len.saturating_sub(1) as i32);
            current.cover_flow_index = index as usize;
            if let Some(group) = current.album_groups().get(index as usize) {
                if let Some(row) = group.rows.first() {
                    w.set_selected_row(*row as i32);
                }
            }
            refresh(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_cover_flow_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let Some(group) = current.album_groups().get(index as usize).cloned() else {
                return;
            };
            play_album_group(&w, &current, &player, &group, 0, false);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_cover_flow_track_activated(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let current = view.borrow();
            let selected = w.get_cover_flow_current().max(0) as usize;
            let Some(group) = current.album_groups().get(selected).cloned() else {
                return;
            };
            play_album_group(&w, &current, &player, &group, index.max(0) as usize, false);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        window.on_cover_flow_exit(move || {
            let Some(w) = weak.upgrade() else { return };
            let mut current = view.borrow_mut();
            current.cover_flow = false;
            refresh(&w, &current);
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let clicks = row_clicks.clone();
        let remembered = remembered.clone();
        window.on_source_changed(move |index| {
            clicks.borrow_mut().reset();
            let Ok(mut view) = view.try_borrow_mut() else {
                return;
            };
            if index == view::MISSING_SOURCE {
                view.missing_only = true;
                view.presentation = view::LibraryPresentation::Songs;
                view.reset_playlist_sort();
                view.rebuild();
                if let Some(w) = weak.upgrade() {
                    close_cd_import_if_open(&w);
                    w.set_disc_open(false);
                    w.set_library_view(view.presentation.tab_index());
                    apply_table_layout(&w, &remembered.borrow(), view.presentation);
                    refresh_sources(&w, &view);
                    refresh(&w, &view);
                }
                return;
            }
            view.missing_only = false;
            if index >= 0 && (index as usize) < view.sources.len() {
                view.selected_source = index as usize;
                view.presentation = if index == 0 {
                    view::LibraryPresentation::Songs
                } else {
                    view::LibraryPresentation::Playlists
                };
                view.reset_playlist_sort();
                view.reveal_selected_playlist_in_sidebar();
                view.rebuild();
                // Remember the source by name, so a later launch can return to it
                // even though playlist IDs change across a re-exported library.
                let name = view
                    .sources
                    .get(index as usize)
                    .copied()
                    .flatten()
                    .and_then(|id| view.library.playlists.get(&id))
                    .map(|p| p.name.clone());
                remembered.borrow_mut().source = name;
                remembered.borrow_mut().library_presentation =
                    Some(view.presentation.saved().into());
                remembered.borrow_mut().playlists_expanded = Some(view.playlists_expanded);
                remembered.borrow().save();
                if let Some(w) = weak.upgrade() {
                    close_cd_import_if_open(&w);
                    w.set_disc_open(false);
                    w.set_library_view(view.presentation.tab_index());
                    apply_table_layout(&w, &remembered.borrow(), view.presentation);
                    refresh(&w, &view);
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let player = player.clone();
        window.on_source_double_clicked(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Ok(index) = usize::try_from(index) else {
                return;
            };
            {
                let current = view.borrow();
                if index == 0 || current.sources.get(index).copied().flatten().is_none() {
                    return;
                }
            }
            w.invoke_source_changed(index as i32);
            let result = {
                let current = view.borrow();
                if current.visible.is_empty() {
                    None
                } else {
                    let rows: Vec<usize> = (0..current.visible.len()).collect();
                    Some(current.queue_for_rows(&rows, 0))
                }
            };
            match result {
                None => w.set_message("That playlist has no playable songs.".into()),
                Some(Ok((queue, selected))) => match player.set_queue_at(queue, selected) {
                    Ok(()) => {
                        player.play();
                        refresh(&w, &view.borrow());
                    }
                    Err(error) => w.set_message(error.to_string().into()),
                },
                Some(Err(error)) => w.set_message(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let view = view.clone();
        let clicks = row_clicks.clone();
        window.on_search(move |query| {
            clicks.borrow_mut().reset();
            let mut view = view.borrow_mut();
            if view.presentation == view::LibraryPresentation::Albums
                && view.query != query.as_str()
            {
                view.selection.clear();
            }
            view.query = query.to_string();
            view.rebuild();
            if let Some(w) = weak.upgrade() {
                refresh(&w, &view);
            }
        });
    }
    {
        let weak = window.as_weak();
        let player = player.clone();
        let view = view.clone();
        let last_action = last_action.clone();
        let play_requested = play_requested.clone();
        window.on_toggle_playback(move |row| {
            if !cfg!(feature = "native-ffmpeg") {
                return;
            }
            let status = player.status();
            if status.state == PlayState::Playing {
                *last_action.borrow_mut() = "pause".into();
                player.pause();
                return;
            }
            if status.state == PlayState::Paused {
                *last_action.borrow_mut() = "resume".into();
                player.resume();
                return;
            }
            *last_action.borrow_mut() = "play selected".into();
            let started = std::time::Instant::now();
            let index = usize::try_from(row).unwrap_or(0);
            match view.borrow().playback_queue(index) {
                Ok((queue, selected)) => {
                    let queue_ms = started.elapsed().as_millis();
                    if queue_ms >= 100 {
                        diagnostics::log(
                            "playback",
                            &format!(
                                "row {row} queue built in {queue_ms} ms ({} item(s), selected {selected})",
                                queue.len()
                            ),
                        );
                    }
                    match player.set_queue_at(queue, selected) {
                        Ok(()) => {
                            // Sound has not started yet: the player has the
                            // queue but has not opened a device or decoded.
                            // Saying so is the whole difference between a slow
                            // start and an apparent hang.
                            if let Some(w) = weak.upgrade() {
                                w.set_loading(true);
                            }
                            *play_requested.borrow_mut() = Some(started);
                            player.play();
                            let dispatch_ms = started.elapsed().as_millis();
                            if dispatch_ms >= 100 {
                                diagnostics::log(
                                    "playback",
                                    &format!("row {row} dispatched after {dispatch_ms} ms"),
                                );
                            }
                        }
                        Err(e) => {
                            *play_requested.borrow_mut() = None;
                            if let Some(w) = weak.upgrade() {
                                w.set_message(e.to_string().into());
                            }
                            diagnostics::log(
                                "playback",
                                &format!("row {row} queue rejected after {queue_ms} ms: {e}"),
                            );
                        }
                    }
                }
                Err(e) => {
                    *play_requested.borrow_mut() = None;
                    let queue_ms = started.elapsed().as_millis();
                    if let Some(w) = weak.upgrade() {
                        w.set_message(e.to_string().into());
                    }
                    diagnostics::log(
                        "playback",
                        &format!("row {row} could not queue after {queue_ms} ms: {e}"),
                    );
                }
            }
        });
    }
    {
        let player = player.clone();
        let last_action = last_action.clone();
        window.on_transport(move |step| {
            if step < 0 {
                // Standard transport behavior: Previous restarts the current
                // song unless it is already near the beginning.
                if player.status().position_seconds > 3.0 {
                    *last_action.borrow_mut() = "restart".into();
                    player.seek(0.0);
                } else {
                    *last_action.borrow_mut() = "previous".into();
                    player.previous();
                }
            } else {
                *last_action.borrow_mut() = "next".into();
                player.next();
            }
        });
    }
    {
        let player = player.clone();
        window.on_volume(move |v| player.set_volume(v));
    }
    {
        let player = player.clone();
        window.on_seek(move |v| player.seek(v as f64));
    }
    // The Settings menu, and the View menu's menu bar entry, change a
    // preference. The choice is applied at once and remembered for the next
    // launch.
    {
        let weak = window.as_weak();
        window.on_theme_index_changed(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Some(theme) = theme::catalog().get(index.max(0) as usize) else {
                return;
            };
            w.invoke_preference_changed(format!("theme-{}", theme.id).into());
        });
    }
    {
        let weak = window.as_weak();
        window.on_font_index_changed(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let Some((id, _)) = FONT_CHOICES.get(index.max(0) as usize) else {
                return;
            };
            w.invoke_preference_changed(format!("font-{id}").into());
        });
    }
    {
        let weak = window.as_weak();
        let remembered = remembered.clone();
        let platform_accent = platform_accent.clone();
        let discord = discord.clone();
        let view = view.clone();
        window.on_preference_changed(move |id| {
            let Some(w) = weak.upgrade() else { return };
            let id = id.to_string();
            let mut refresh_credits = false;
            {
                let mut state = remembered.borrow_mut();
                match id.as_str() {
                    "menu-bar" => {
                        let shown = !w.get_show_menu_bar();
                        w.set_show_menu_bar(shown);
                        state.menu_bar = Some(shown);
                    }
                    "show-column-headers" => {
                        let shown = !w.get_show_column_headers();
                        w.set_show_column_headers(shown);
                        state.show_column_headers = Some(shown);
                    }
                    "album-year" => {
                        let shown = !w.get_show_album_year();
                        w.set_show_album_year(shown);
                        state.show_album_year = Some(shown);
                    }
                    "feature-billing-feat" => {
                        apply_feature_billing_preference("feat.");
                        w.set_feature_billing("feat.".into());
                        state.feature_billing = Some("feat.".into());
                        refresh_credits = true;
                    }
                    "feature-billing-ft" => {
                        apply_feature_billing_preference("ft.");
                        w.set_feature_billing("ft.".into());
                        state.feature_billing = Some("ft.".into());
                        refresh_credits = true;
                    }
                    "discord-presence" => {
                        let shown = !w.get_discord_presence();
                        w.set_discord_presence(shown);
                        state.discord_presence = Some(shown);
                        discord.borrow_mut().set_enabled(shown);
                    }
                    "album-lava-selected" => {
                        w.set_album_lava_choice("selected".into());
                        state.album_lava = Some("selected".into());
                    }
                    "album-lava-theme" => {
                        w.set_album_lava_choice("theme".into());
                        state.album_lava = Some("theme".into());
                    }
                    "accent-itunes" => {
                        set_theme_accent(&w);
                        w.set_accent_choice("itunes".into());
                        state.accent = None;
                    }
                    "accent-system" => {
                        if let Some(rgb) = *platform_accent.borrow() {
                            set_accent_color(rgb);
                        }
                        w.set_accent_choice("system".into());
                        state.accent = Some("system".into());
                    }
                    choice if choice.starts_with("theme-") => {
                        let appearance = choice.trim_start_matches("theme-");
                        apply_theme(&w, appearance);
                        state.theme = Some(theme::normalize(appearance).to_owned());
                        if w.get_accent_choice() != "system" {
                            set_theme_accent(&w);
                        }
                    }
                    choice if choice.starts_with("font-") => {
                        let font = choice.trim_start_matches("font-").to_owned();
                        apply_font(&w, &font);
                        w.set_font_choice(font.clone().into());
                        state.font = if font == DEFAULT_FONT {
                            None
                        } else {
                            Some(font)
                        };
                    }
                    _ => {}
                }
            }
            remembered.borrow().save();
            if refresh_credits {
                refresh(&w, &view.borrow());
            }
        });
    }
    // The menu bar itself: the titles, the entries of the open menu, and the
    // choices it reports.
    {
        let weak = window.as_weak();
        let remembered = remembered.clone();
        let begin_add_files = begin_add_files.clone();
        let view = view.clone();
        let player = player.clone();
        let about_window = RefCell::new(None::<ui::AboutWindow>);
        window.set_menu_titles(Rc::new(VecModel::from(menus::titles())).into());
        let menu_view = view.clone();
        let mix_enabled_menu = mix_enabled.clone();
        window.on_menu_opened({
            let weak = weak.clone();
            let remembered = remembered.clone();
            let view = menu_view.clone();
            let undo = undo.clone();
            let mix_enabled = mix_enabled_menu.clone();
            move |index| {
                let Some(w) = weak.upgrade() else { return };
                let state = remembered.borrow();
                let (cover_flow_available, cover_flow, browser_available, playlist_mode) = {
                    let current = view.borrow();
                    (
                        !matches!(
                            current.presentation,
                            view::LibraryPresentation::Artists | view::LibraryPresentation::Genres
                        ),
                        current.cover_flow,
                        current.presentation == view::LibraryPresentation::Songs,
                        current.presentation == view::LibraryPresentation::Playlists
                            && current.active_playlist_id().is_some(),
                    )
                };
                let mut entries = menus::entries(
                    index as usize,
                    state.menu_bar_shown(),
                    w.get_accent_choice().as_str(),
                    w.get_font_choice().as_str(),
                    w.get_theme_choice().as_str(),
                );
                let library_revision = view.borrow().library.revision;
                for entry in &mut entries {
                    if entry.id == "undo" {
                        entry.enabled = undo
                            .borrow()
                            .as_ref()
                            .is_some_and(|(_, _, revision)| *revision == library_revision);
                    }
                    if entry.id == "get-info" {
                        entry.enabled = w.get_can_get_info();
                    }
                    if entry.id == "remove-from-library" || entry.id == "move-to-recycle-bin" {
                        entry.enabled = w.get_can_delete();
                    }
                    if entry.id == "as-list" {
                        entry.enabled = true;
                        entry.checked = !cover_flow;
                    }
                    if entry.id == "as-cover-flow" {
                        entry.enabled = cover_flow_available;
                        entry.checked = cover_flow_available && cover_flow;
                    }
                    if entry.id == "column-browser" {
                        entry.enabled = browser_available;
                    }
                    if entry.id == "show-column-headers" {
                        entry.checked = w.get_show_column_headers();
                    }
                    if entry.id == "mix-continue" {
                        entry.checked = mix_enabled.get();
                    }
                    if playlist_mode && entry.id == "remove-from-library" {
                        entry.id = "remove-from-playlist".into();
                        entry.title = "Remove from Playlist\u{2026}".into();
                    }
                }
                if playlist_mode {
                    entries.retain(|entry| entry.id != "move-to-recycle-bin");
                }
                w.set_menu_entries(Rc::new(VecModel::from(entries)).into());
                w.set_open_sub(-1);
            }
        });
        let submenu_view = view.clone();
        let submenu_tracks = context_tracks.clone();
        window.on_submenu_opened({
            let weak = weak.clone();
            let remembered = remembered.clone();
            let view = submenu_view.clone();
            let context_tracks = submenu_tracks.clone();
            move |id| {
                let Some(w) = weak.upgrade() else { return };
                let state = remembered.borrow();
                if id.as_str() == "add-to-playlist" {
                    let current = view.borrow();
                    let selected = context_tracks.borrow();
                    let mut entries: Vec<ui::MenuEntry> = current
                        .library
                        .playlists
                        .values()
                        .filter(|playlist| {
                            playlist.visible
                                && playlist.distinguished_kind != Some(4)
                                && matches!(playlist.membership, Membership::Explicit(_))
                        })
                        .map(|playlist| {
                            let contains = match &playlist.membership {
                                Membership::Explicit(items) => {
                                    !selected.is_empty()
                                        && selected.iter().all(|id| items.contains(id))
                                }
                                Membership::Smart { .. } => false,
                            };
                            ui::MenuEntry {
                                title: playlist.name.clone().into(),
                                id: format!("add-to-playlist-{}", playlist.playlist_id.0).into(),
                                enabled: true,
                                checked: contains,
                                separator: false,
                                submenu: false,
                            }
                        })
                        .collect();
                    entries.sort_by(|left, right| left.title.as_str().cmp(right.title.as_str()));
                    if entries.is_empty() {
                        entries.push(ui::MenuEntry {
                            title: "No editable playlists".into(),
                            id: "".into(),
                            enabled: false,
                            checked: false,
                            separator: false,
                            submenu: false,
                        });
                    }
                    w.set_menu_sub_entries(Rc::new(VecModel::from(entries)).into());
                    w.set_open_sub(0);
                    return;
                }
                let mut entries = menus::sub_entries(
                    id.as_str(),
                    state.menu_bar_shown(),
                    w.get_accent_choice().as_str(),
                    w.get_font_choice().as_str(),
                    w.get_theme_choice().as_str(),
                );
                if id.as_str() == "column-browser" {
                    let current = view.borrow();
                    let visible = current.column_browser;
                    for entry in &mut entries {
                        if entry.id == "show-column-browser" {
                            entry.enabled = !visible;
                            entry.checked = visible;
                        }
                        if entry.id == "hide-column-browser" {
                            entry.enabled = visible;
                        }
                        entry.checked = match entry.id.as_str() {
                            "browser-genres" => current.browser_show_genres,
                            "browser-artists" => current.browser_show_artists,
                            "browser-albums" => current.browser_show_albums,
                            "browser-composers" => current.browser_show_composers,
                            "browser-groupings" => current.browser_show_groupings,
                            "browser-group-compilations" => current.browser_group_compilations,
                            "browser-use-album-artists" => current.browser_use_album_artists,
                            _ => entry.checked,
                        };
                    }
                }
                if id.as_str() == "columns" {
                    let columns = visible_columns(&state, view.borrow().presentation);
                    let metadata = columns.iter().filter(|column| **column >= 2).count();
                    let mut column_entries = Vec::new();
                    for column in 0..COLUMN_TITLES.len() as i32 {
                        if column == 1 {
                            continue;
                        }
                        let title = COLUMN_TITLES[column as usize];
                        if title.is_empty() {
                            continue;
                        }
                        let checked = columns.contains(&column);
                        let enabled = !(checked && metadata <= 1 && column >= 2);
                        column_entries.push(ui::MenuEntry {
                            title: title.into(),
                            id: format!("column-{column}").into(),
                            enabled,
                            checked,
                            separator: false,
                            submenu: false,
                        });
                    }
                    column_entries.push(ui::MenuEntry {
                        title: String::new().into(),
                        id: String::new().into(),
                        enabled: false,
                        checked: false,
                        separator: true,
                        submenu: false,
                    });
                    column_entries.push(ui::MenuEntry {
                        title: "Show All Columns".into(),
                        id: "show-all-columns".into(),
                        enabled: columns.len() < state::ALL_VISIBLE_COLUMNS.len(),
                        checked: false,
                        separator: false,
                        submenu: false,
                    });
                    column_entries.push(ui::MenuEntry {
                        title: "Reset Column Layout".into(),
                        id: "reset-column-layout".into(),
                        enabled: true,
                        checked: false,
                        separator: false,
                        submenu: false,
                    });
                    entries = column_entries;
                }
                w.set_menu_sub_entries(Rc::new(VecModel::from(entries)).into());
                w.set_open_sub(0);
            }
        });
        let menu_document = document.clone();
        {
            let weak = window.as_weak();
            let view = view.clone();
            let document = document.clone();
            let sync = sync.clone();
            let remembered = remembered.clone();
            let play_events = play_events.clone();
            let playlist_seed = playlist_seed.clone();
            let playlist_rename_target = playlist_rename_target.clone();
            let playlist_delete_target = playlist_delete_target.clone();
            let playlist_new_smart = playlist_new_smart.clone();
            let delete_weak = weak.clone();
            let delete_view = view.clone();
            let delete_document = document.clone();
            let delete_sync = sync.clone();
            let delete_remembered = remembered.clone();
            let delete_play_events = play_events.clone();
            let preview_view = view.clone();
            window.on_playlist_name_months_changed({
                let weak = weak.clone();
                move |months| {
                    let Some(w) = weak.upgrade() else { return };
                    let months = (months as u32).clamp(1, 60);
                    let preview = fresh_release_preview(&preview_view.borrow().library, months);
                    w.set_playlist_name_months(months as i32);
                    w.set_playlist_name_preview(preview.into());
                }
            });
            let cancel_smart = playlist_new_smart.clone();
            window.on_playlist_name_cancelled({
                let weak = weak.clone();
                move || {
                    cancel_smart.set(false);
                    if let Some(w) = weak.upgrade() {
                        w.set_playlist_name_open(false);
                        w.set_playlist_name_preview("".into());
                        w.set_playlist_name_smart(false);
                    }
                }
            });
            window.on_playlist_name_confirmed(move |name| {
                let Some(w) = weak.upgrade() else { return };
                let name = name.trim().to_string();
                if name.is_empty() {
                    w.set_message("Enter a playlist name.".into());
                    return;
                }
                if let Some(playlist_id) = playlist_rename_target.borrow_mut().take() {
                    let renamed = {
                        let mut current = view.borrow_mut();
                        let Some(playlist) = current.library.playlists.get_mut(&playlist_id) else {
                            return;
                        };
                        playlist.name = name.clone();
                        current.rebuild_sources(Some(playlist_id));
                        current.ensure_playlist_source();
                        current.rebuild();
                        true
                    };
                    if !renamed {
                        return;
                    }
                    w.set_playlist_name_open(false);
                    {
                        let current = view.borrow();
                        refresh_sources(&w, &current);
                        refresh(&w, &current);
                    }
                    if save_library(&w, &view, &document) {
                        w.set_message(
                            format!("Renamed playlist to \u{201c}{name}\u{201d}.").into(),
                        );
                        publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                    }
                    return;
                }
                let tracks = playlist_seed.borrow().clone();
                let smart_template = playlist_new_smart.get();
                let smart_months = (w.get_playlist_name_months() as u32).clamp(1, 60);
                {
                    let mut current = view.borrow_mut();
                    let next_id = current
                        .library
                        .playlists
                        .keys()
                        .map(|id| id.0)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1);
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|elapsed| elapsed.as_nanos() as u64)
                        .unwrap_or(1);
                    let playlist_id = PlaylistId(next_id);
                    let membership = if smart_template {
                        Membership::Smart {
                            criteria: eternal_core::fresh_releases_criteria(smart_months),
                            cached: Vec::new(),
                        }
                    } else {
                        Membership::Explicit(tracks)
                    };
                    current.library.add_playlist(Playlist {
                        playlist_id,
                        persistent_id: Some(stamp ^ next_id),
                        name: name.clone(),
                        visible: true,
                        distinguished_kind: None,
                        pinned: false,
                        membership,
                    });
                    current.rebuild_sources(Some(playlist_id));
                    current.presentation = view::LibraryPresentation::Playlists;
                    refresh_smart_playlists(&mut current.library);
                    current.rebuild();
                }
                playlist_new_smart.set(false);
                w.set_playlist_name_open(false);
                w.set_playlist_name_preview("".into());
                w.set_playlist_name_smart(false);
                {
                    let current = view.borrow();
                    refresh_sources(&w, &current);
                    refresh(&w, &current);
                }
                if save_library(&w, &view, &document) {
                    w.set_message(format!("Created playlist \u{201c}{name}\u{201d}.").into());
                    publish_library_to_sync(&w, &view, &sync, &remembered, &play_events);
                }
            });
            let delete_weak_cancel = delete_weak.clone();
            window.on_playlist_delete_cancelled({
                move || {
                    if let Some(w) = delete_weak_cancel.upgrade() {
                        w.set_playlist_delete_open(false);
                    }
                }
            });
            window.on_playlist_delete_confirmed(move || {
                let Some(w) = delete_weak.upgrade() else { return };
                let Some(playlist_id) = playlist_delete_target.borrow_mut().take() else {
                    w.set_playlist_delete_open(false);
                    return;
                };
                let (name, remaining) = {
                    let mut current = delete_view.borrow_mut();
                    let name = current
                        .library
                        .playlists
                        .get(&playlist_id)
                        .map(|playlist| playlist.name.clone())
                        .unwrap_or_else(|| "playlist".to_owned());
                    current.library.playlists.remove(&playlist_id);
                    current.rebuild_sources(None);
                    current.missing_only = false;
                    current.selected_source = 0;
                    current.presentation = view::LibraryPresentation::Playlists;
                    current.rebuild();
                    (name, current.sources.len().saturating_sub(1))
                };
                w.set_playlist_delete_open(false);
                {
                    let current = delete_view.borrow();
                    refresh_sources(&w, &current);
                    w.set_library_view(current.presentation.tab_index());
                    refresh(&w, &current);
                }
                if save_library(&w, &delete_view, &delete_document) {
                    w.set_message(
                        format!(
                            "Deleted playlist \u{201c}{name}\u{201d}; {remaining} playlist{} remain.",
                            if remaining == 1 { "" } else { "s" }
                        )
                        .into(),
                    );
                    publish_library_to_sync(&w, &delete_view, &delete_sync, &delete_remembered, &delete_play_events);
                }
            });
        }
        let playlist_seed_menu = playlist_seed.clone();
        let playlist_rename_menu = playlist_rename_target.clone();
        let playlist_delete_menu = playlist_delete_target.clone();
        let playlist_new_smart_menu = playlist_new_smart.clone();
        let context_source_menu = context_source.clone();
        let document_menu = document.clone();
        let undo_menu = undo.clone();
        let checker_menu = availability_checker.clone();
        let mix_enabled_activated = mix_enabled.clone();
        let mix_seen_activated = mix_seen.clone();
        window.on_menu_activated(move |id| {
            let Some(w) = weak.upgrade() else { return };
            w.set_open_menu(-1);
            w.set_open_sub(-1);
            if let Some(raw) = id.strip_prefix("column-") {
                if let Ok(column) = raw.parse::<i32>() {
                    toggle_visible_column(&w, &view, &remembered, column);
                }
            }
            if id == "show-all-columns" {
                set_visible_columns(&w, &view, &remembered, state::ALL_VISIBLE_COLUMNS.to_vec());
            }
            if id == "reset-column-layout" {
                reset_column_layout(&w, &view, &remembered);
            }
            // The entries that do something are preferences; the rest are not
            // written yet and are greyed out in the menu.
            if id.starts_with("accent-")
                || id.starts_with("font-")
                || id.starts_with("theme-")
                || id == "menu-bar"
                || id == "show-column-headers"
            {
                w.invoke_preference_changed(id.clone());
            }
            if id == "undo" {
                let current_revision = view.borrow().library.revision;
                let valid = undo_menu
                    .borrow()
                    .as_ref()
                    .is_some_and(|(_, _, revision)| *revision == current_revision);
                if !valid {
                    undo_menu.borrow_mut().take();
                    w.set_message(
                        "There is nothing to undo; the library changed after that action.".into(),
                    );
                    return;
                }
                let Some((label, library, _)) = undo_menu.borrow_mut().take() else {
                    w.set_message("There is nothing to undo.".into());
                    return;
                };
                {
                    let mut current = view.borrow_mut();
                    current.replace(library);
                    current.rebuild();
                }
                refresh_sources(&w, &view.borrow());
                refresh(&w, &view.borrow());
                request_availability(&view.borrow(), &mut checker_menu.borrow_mut());
                if save_library(&w, &view, &document_menu) {
                    w.set_message(format!("Undid: {label}").into());
                }
                return;
            }
            if id == "select-all" {
                w.invoke_selection_requested(-2, false, false, false);
            }
            if id == "copy" {
                copy_song_details(&w, &view.borrow());
            }
            if id == "get-info" {
                w.invoke_open_info();
            }
            if id == "new-playlist" || id == "new-playlist-selection" || id == "new-smart-playlist"
            {
                let smart = id == "new-smart-playlist";
                let tracks = if id == "new-playlist-selection" {
                    action_tracks(&view.borrow(), w.get_selected_row())
                } else {
                    Vec::new()
                };
                *playlist_seed_menu.borrow_mut() = tracks;
                *playlist_rename_menu.borrow_mut() = None;
                playlist_new_smart_menu.set(smart);
                w.set_playlist_name_heading(
                    if smart {
                        "New Smart Playlist"
                    } else if id == "new-playlist-selection" {
                        "New Playlist from Selection"
                    } else {
                        "New Playlist"
                    }
                    .into(),
                );
                w.set_playlist_name_confirm_label("Create".into());
                w.set_playlist_name_value("".into());
                w.set_playlist_name_smart(smart);
                w.set_playlist_name_months(eternal_core::FRESH_RELEASES_MONTHS as i32);
                w.set_playlist_name_preview(if smart {
                    fresh_release_preview(
                        &view.borrow().library,
                        eternal_core::FRESH_RELEASES_MONTHS,
                    )
                    .into()
                } else {
                    "".into()
                });
                w.set_playlist_name_open(true);
            }
            if id == "rename-playlist" || id == "delete-playlist" {
                let source = *context_source_menu.borrow();
                let Some(source) = source else { return };
                let (playlist_id, name) = {
                    let current = view.borrow();
                    let Some(playlist_id) = current.sources.get(source).copied().flatten() else {
                        return;
                    };
                    let name = current
                        .library
                        .playlists
                        .get(&playlist_id)
                        .map(|playlist| playlist.name.clone())
                        .unwrap_or_else(|| "Playlist".to_owned());
                    (playlist_id, name)
                };
                if id == "rename-playlist" {
                    *playlist_rename_menu.borrow_mut() = Some(playlist_id);
                    w.set_playlist_name_heading("Rename Playlist".into());
                    w.set_playlist_name_confirm_label("Rename".into());
                    w.set_playlist_name_value(name.into());
                    w.set_playlist_name_open(true);
                } else {
                    *playlist_delete_menu.borrow_mut() = Some(playlist_id);
                    w.set_playlist_delete_name(name.into());
                    w.set_playlist_delete_open(true);
                }
            }
            if id == "get-artwork" {
                w.invoke_get_missing_metadata();
            }
            if id == "about" {
                if about_window.borrow().is_none() {
                    match ui::AboutWindow::new() {
                        Ok(about) => {
                            about.set_version(env!("CARGO_PKG_VERSION").into());
                            about.set_commit(env!("ETERNAL_GIT_COMMIT").into());
                            about.set_build_date(
                                display_build_date(env!("ETERNAL_GIT_DATE")).into(),
                            );
                            let mut build_label = if env!("ETERNAL_BUILD_PROFILE") == "debug" {
                                "Development Build".to_owned()
                            } else {
                                "Release Build".to_owned()
                            };
                            if env!("ETERNAL_GIT_DIRTY") == "modified" {
                                build_label.push_str(" \u{00b7} modified");
                            }
                            about.set_build_label(build_label.into());
                            about.set_theme_choice(w.get_theme_choice());
                            about.set_theme_colors(w.get_theme_colors());
                            about.set_dark(w.get_theme_dark());
                            let weak = about.as_weak();
                            about.on_closed(move || {
                                if let Some(about) = weak.upgrade() {
                                    let _ = about.hide();
                                }
                            });
                            *about_window.borrow_mut() = Some(about);
                        }
                        Err(_) => w.set_message("Could not open About Eternal.".into()),
                    }
                }
                if let Some(about) = about_window.borrow().as_ref() {
                    about.set_interface_font(w.get_interface_font());
                    about.set_text_scale(w.get_text_scale());
                    about.set_theme_choice(w.get_theme_choice());
                    about.set_theme_colors(w.get_theme_colors());
                    about.set_dark(w.get_theme_dark());
                    about.window().set_minimized(false);
                    if about.show().is_err() {
                        w.set_message("Could not open About Eternal.".into());
                    }
                }
            }
            if id == "remove-from-library" {
                w.invoke_delete_requested("library".into());
            }
            if id == "move-to-recycle-bin" {
                w.invoke_delete_requested("recycle".into());
            }
            if id == "remove-selected-albums" {
                ask_to_delete(&w);
            }
            if id == "remove-from-playlist" {
                remove_from_playlist(&w, &view, &document_menu);
            }
            if id == "move-playlist-up" {
                move_playlist_selection(&w, &view, &document_menu, -1);
            }
            if id == "move-playlist-down" {
                move_playlist_selection(&w, &view, &document_menu, 1);
            }
            if id == "shuffle" {
                w.invoke_toggle_shuffle();
            }
            if id == "repeat" {
                w.invoke_cycle_repeat();
            }
            if id == "mix-continue" {
                let enabled = !mix_enabled_activated.get();
                mix_enabled_activated.set(enabled);
                if enabled {
                    mix_seen_activated.borrow_mut().clear();
                    w.set_message("Mix will continue after this queue.".into());
                } else {
                    w.set_message("Mix continuation off.".into());
                }
            }
            if id == "as-list" || id == "as-cover-flow" {
                let mut current = view.borrow_mut();
                if !matches!(
                    current.presentation,
                    view::LibraryPresentation::Artists | view::LibraryPresentation::Genres
                ) {
                    if id == "as-cover-flow" {
                        if let Some(index) =
                            cover_flow_index_for_row(&current, w.get_selected_row())
                        {
                            current.cover_flow_index = index;
                        }
                        current.cover_flow = true;
                    } else {
                        current.cover_flow = false;
                    }
                    refresh(&w, &current);
                }
            }
            if id == "show-column-browser" || id == "hide-column-browser" {
                let mut current = view.borrow_mut();
                if current.presentation == view::LibraryPresentation::Songs {
                    current.column_browser = id == "show-column-browser";
                    current.rebuild();
                    remembered.borrow_mut().column_browser = Some(current.column_browser);
                    remembered.borrow().save();
                    refresh_preserving_frame(&w, &current);
                }
            }
            if id.starts_with("browser-") {
                let mut current = view.borrow_mut();
                if current.presentation == view::LibraryPresentation::Songs {
                    match id.as_str() {
                        "browser-genres" => {
                            current.browser_show_genres = !current.browser_show_genres
                        }
                        "browser-artists" => {
                            current.browser_show_artists = !current.browser_show_artists
                        }
                        "browser-albums" => {
                            current.browser_show_albums = !current.browser_show_albums
                        }
                        "browser-composers" => {
                            current.browser_show_composers = !current.browser_show_composers
                        }
                        "browser-groupings" => {
                            current.browser_show_groupings = !current.browser_show_groupings
                        }
                        "browser-group-compilations" => {
                            current.browser_group_compilations = !current.browser_group_compilations
                        }
                        "browser-use-album-artists" => {
                            current.browser_use_album_artists = !current.browser_use_album_artists
                        }
                        _ => {}
                    }
                    current.rebuild();
                    refresh(&w, &current);
                }
            }
            // The original separates adding music from opening a library: this
            // entry chooses audio files and probes them, while Import Library
            // opens an existing library XML file.
            if id == "new-library" && !w.get_busy() {
                match picker::choose_new_library() {
                    Ok(Some(path)) => {
                        create_library_at(&w, &view, &menu_document, &remembered, path)
                    }
                    Ok(None) => {}
                    Err(error) => w.set_message(error.to_string().into()),
                }
            }
            if id == "import-library" && !w.get_busy() {
                w.invoke_import_library();
            }
            if id == "export-library" && !w.get_busy() {
                match picker::choose_export_library() {
                    Ok(Some(path)) => export_library_xml(&w, &view, &menu_document, path),
                    Ok(None) => {}
                    Err(error) => w.set_message(error.to_string().into()),
                }
            }
            if id == "add-file" {
                match picker::choose_library_files() {
                    Ok(paths) if !paths.is_empty() => begin_add_files(paths, true),
                    Ok(_) => {}
                    Err(error) => w.set_message(error.to_string().into()),
                }
            }
            if id == "add-folder" {
                match picker::choose_library_folder() {
                    Ok(Some(folder)) => {
                        // A folder is walked for its own music and the archives
                        // inside it; a drop of the same folder does the same.
                        let paths = archive_import::importable(std::iter::once(folder.clone()));
                        if paths.is_empty() {
                            w.set_message(format!("No music found in {}", folder.display()).into());
                        } else {
                            begin_add_files(paths, true);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => w.set_message(error.to_string().into()),
                }
            }
            if id == "import-cd" {
                open_cd_import(&w);
            } else if id == "convert-files" {
                w.set_conversion_source(0);
                w.set_conversion_open(true);
                // Converting something already in the library must not start
                // with a file dialog. The highlighted song is queued, or the
                // one that is playing when nothing is highlighted.
                if let Some(path) = convertible_selection(&w, &view, &player) {
                    w.invoke_conversion_queue_add(path.to_string_lossy().into_owned().into());
                }
            }
            if id == "lastfm-panel" {
                w.set_lastfm_panel_open(true);
            }
            if id == "preferences" {
                diagnostics::log("prefs", "opened from the menu");
                w.set_preferences_open(true);
            }
        });
    }
    let (_file_drop_tx, file_drop_rx) = mpsc::channel::<Vec<PathBuf>>();
    let timer = slint::Timer::default();
    // Kept alive for as long as the window is: a timer that is dropped stops
    // firing.
    let position_timer = slint::Timer::default();
    // Watches the window's place, so a window that moves while it is being used
    // can be reported with the action that preceded it.
    let position_watcher = slint::Timer::default();
    let import_sender = sender.clone();
    {
        let weak = window.as_weak();
        let player = player.clone();
        let view = view.clone();
        let availability_checker = availability_checker.clone();
        let missing_target = missing_target.clone();
        let undo = undo.clone();
        let artwork = artwork.clone();
        let remembered = remembered.clone();
        let platform_accent = platform_accent.clone();
        let begin_add_files = begin_add_files.clone();
        let file_drop_rx = file_drop_rx;
        let document = document.clone();
        let enrich_stop = enrich_stop.clone();
        let credit_stop = credit_stop.clone();
        let credit_sender = credit_sender.clone();
        let release_scan_stop = release_scan_stop.clone();
        let release_scan_sender = release_scan_sender.clone();
        let release_scan_receiver = release_scan_receiver;
        let album_release_stop = album_release_stop.clone();
        let album_release_sender = album_release_sender.clone();
        let album_release_receiver = album_release_receiver;
        let current_cover = current_cover.clone();
        let current_palette = current_palette.clone();
        let play_requested = play_requested.clone();
        let cover_tx = cover_tx.clone();
        let mut last_album_cover_request = None;
        let cover_result_rx = cover_result_rx;
        let palette_tx = palette_tx.clone();
        let palette_result_rx = palette_result_rx;
        let cover_pending = cover_pending.clone();
        let cover_refresh = cover_refresh.clone();
        let portrait_tx = portrait_tx.clone();
        let portrait_result_rx = portrait_result_rx;
        let portrait_pending = portrait_pending.clone();
        let profile_tx = profile_tx.clone();
        let profile_result_rx = profile_result_rx;
        let profile_pending = profile_pending.clone();
        // The cover currently in the display, so extraction runs once per track
        // rather than on every tick.
        let mut shown_artwork: Option<TrackId> = None;
        // Covers and profiles arrive one item at a time from a serial worker.
        // A full model rebuild for each item makes a 64-album page do 64
        // rebuilds; coalesce those updates instead.
        let mut asset_refresh_dirty = false;
        let mut last_asset_refresh = std::time::Instant::now();
        let mut last_local_portrait_revision = artist_portraits::shared_local_portrait_revision();

        // Whether the catalogue changed anything that belongs in the library
        // file, so the save happens once at the end rather than per field.
        let mut enrich_dirty = false;
        #[cfg(debug_assertions)]
        let mut debug_actions_done = false;
        // A start pressed by a startup action has to wait for the CD scan it was
        // queued behind: the scan holds the panel busy, and the panel refuses to
        // start while it is. The wish is remembered and acted on once the scan
        // reports, which is also what a person watching the panel would do.
        #[cfg(debug_assertions)]
        let mut debug_start_pending = false;
        // A startup request to open the CD import page must wait for the disc
        // monitor to publish its first drive.
        #[cfg(debug_assertions)]
        let mut debug_open_cd_pending = false;
        // A disc is read off the UI thread, so a header click asked for at
        // startup has no rows to sort yet. The column is remembered and the
        // sort runs once the page has a table.
        #[cfg(debug_assertions)]
        let mut debug_disc_sort_pending: Option<i32> = None;
        // The enlarged cover can only be opened once something is playing, and
        // playback begins after the actions run.
        #[cfg(debug_assertions)]
        let mut debug_expand_pending = false;
        // A startup action that needs a cover has to wait for one to be loaded.
        #[cfg(debug_assertions)]
        let mut debug_context_action: Option<String> = None;
        // What the player did since the last look, so a play is recorded the
        // way the original records it.
        let watcher = Rc::new(RefCell::new(PlayWatcher::default()));
        let listening = Rc::new(RefCell::new(listening::LocalListeningRecorder::new(
            listening::open_local_stores(),
        )));
        let sync = sync.clone();
        let play_events = play_events.clone();
        let mix_enabled = mix_enabled.clone();
        let mix_seen = mix_seen.clone();
        let mut mix_cooldown_until = Instant::now();
        let mut auto_sync_pending = remembered.borrow().sync_auto_start.unwrap_or(false);
        let mut last_metadata_prefetch: Option<TrackId> = None;
        let mut credit_pending = false;
        let mut release_date_pending = true;
        let mut album_release_pending = false;
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(w) = weak.upgrade() else { return };
                // Availability arrives as one complete answer for one library
                // generation, so a stale check cannot overwrite a fresh relink.
                if let Some(states) = availability_checker.borrow_mut().poll() {
                    let mut current = view.borrow_mut();
                    current.set_availability(states);
                    if current.missing_only {
                        current.rebuild();
                    }
                    drop(current);
                    refresh_sources(&w, &view.borrow());
                    refresh(&w, &view.borrow());
                    // A check asked for from the recovery panel has an
                    // observable result: the file is back, so close the panel
                    // rather than leaving a stale question on screen.
                    let recovered = w.get_missing_open()
                        && !missing_target.borrow().is_empty()
                        && missing_target
                            .borrow()
                            .iter()
                            .all(|id| view.borrow().availability_of(*id) == availability::State::Available);
                    if recovered {
                        let count = missing_target.borrow().len();
                        w.set_missing_open(false);
                        w.set_message(
                            if count == 1 {
                                "The file is back.".to_owned()
                            } else {
                                format!("All {count} files are back.")
                            }
                            .into(),
                        );
                    }
                }
                while let Ok(paths) = file_drop_rx.try_recv() {
                    diagnostics::log(
                        "import",
                        &format!("file drop received {} path(s)", paths.len()),
                    );
                    let paths = archive_import::importable(paths);
                    if !paths.is_empty() {
                        begin_add_files(paths, true);
                    } else {
                        w.set_message("The dropped item is not music or a supported archive.".into());
                    }
                }
                if credit_pending && credit_stop.borrow().is_none() {
                    let tracks = credit_enrich_tracks(&view.borrow());
                    if !tracks.is_empty() {
                        if let Some(path) = artist_credits_path() {
                            credit_pending = false;
                            let stop = Arc::new(AtomicBool::new(false));
                            *credit_stop.borrow_mut() = Some(stop.clone());
                            credit_enrich::spawn(tracks, path, stop, credit_sender.clone());
                        } else {
                            credit_pending = false;
                        }
                    }
                }
                while let Ok(update) = credit_receiver.try_recv() {
                    let credit_enrich::Update::Finished {
                        added,
                        albums_checked,
                        albums_matched,
                        error,
                    } = update;
                    *credit_stop.borrow_mut() = None;
                    diagnostics::log(
                        "metadata",
                        &format!(
                            "performer credit enrichment finished: {added} entries from {albums_matched}/{albums_checked} albums{}",
                            error
                                .as_deref()
                                .map(|reason| format!(" ({reason})"))
                                .unwrap_or_default()
                        ),
                    );
                    if added > 0 {
                        refresh(&w, &view.borrow());
                        if sync.borrow().is_some() {
                            let lan_enabled = sync_lan_enabled(&remembered);
                            let library = view.borrow().library.clone();
                            let name = remembered.borrow().sync_library_name();
                            let sender = import_sender.clone();
                            std::thread::spawn(move || {
                                let catalog = build_sync_catalog_for_library(&library, &name);
                                let _ = sender.send(ImportMessage::SyncCatalog {
                                    catalog,
                                    lan_enabled,
                                });
                            });
                        }
                    }
                }
                if release_date_pending && release_scan_stop.borrow().is_none() {
                    let library = view.borrow().library.clone();
                    if !library.tracks.is_empty() {
                        release_date_pending = false;
                        let candidates = release_date_backfill_candidates(&library);
                        if !candidates.is_empty() {
                            let stop = Arc::new(AtomicBool::new(false));
                            *release_scan_stop.borrow_mut() = Some(stop.clone());
                            spawn_release_date_backfill(
                                candidates,
                                stop,
                                release_scan_sender.clone(),
                            );
                        }
                    }
                }
                while let Ok(updates) = release_scan_receiver.try_recv() {
                    *release_scan_stop.borrow_mut() = None;
                    let changed = {
                        let mut current = view.borrow_mut();
                        let mut changed = 0usize;
                        for (id, date) in updates {
                            if let Some(track) = current.library.tracks.get_mut(&id) {
                                if track
                                    .release_date
                                    .as_deref()
                                    .is_none_or(|existing| existing.len() < date.len())
                                {
                                    track.release_date = Some(date);
                                    changed += 1;
                                }
                            }
                        }
                        if changed > 0 {
                            current.library.revision =
                                current.library.revision.saturating_add(1);
                            refresh_smart_playlists(&mut current.library);
                            current.rebuild();
                        }
                        changed
                    };
                    diagnostics::log(
                        "metadata",
                        &format!("release-date tag backfill improved {changed} track(s)"),
                    );
                    if changed > 0 {
                        refresh(&w, &view.borrow());
                        if save_library(&w, &view, &document) {
                            publish_library_to_sync(
                                &w,
                                &view,
                                &sync,
                                &remembered,
                                &play_events,
                            );
                        }
                    }
                }
                if album_release_pending && album_release_stop.borrow().is_none() {
                    let library = view.borrow().library.clone();
                    if !library.tracks.is_empty() {
                        album_release_pending = false;
                        let cache = load_album_release_date_cache();
                        let groups = pending_album_release_groups(&library, &cache);
                        if !groups.is_empty() {
                            let stop = Arc::new(AtomicBool::new(false));
                            *album_release_stop.borrow_mut() = Some(stop.clone());
                            let cache_path = album_release_date_cache_path();
                            spawn_album_release_date_enrichment(
                                groups,
                                cache,
                                cache_path,
                                stop,
                                album_release_sender.clone(),
                            );
                        }
                    }
                }
                while let Ok(updates) = album_release_receiver.try_recv() {
                    *album_release_stop.borrow_mut() = None;
                    let changed = {
                        let mut current = view.borrow_mut();
                        let mut changed = 0usize;
                        for (ids, date) in updates {
                            for id in ids {
                                if let Some(track) = current.library.tracks.get_mut(&id) {
                                    if track
                                        .release_date
                                        .as_deref()
                                        .is_none_or(|existing| existing.len() < date.len())
                                    {
                                        track.release_date = Some(date.clone());
                                        changed += 1;
                                    }
                                }
                            }
                        }
                        if changed > 0 {
                            current.library.revision =
                                current.library.revision.saturating_add(1);
                            refresh_smart_playlists(&mut current.library);
                            current.rebuild();
                        }
                        changed
                    };
                    diagnostics::log(
                        "metadata",
                        &format!("album release dates filled {changed} track(s)"),
                    );
                    if changed > 0 {
                        refresh(&w, &view.borrow());
                        if save_library(&w, &view, &document) {
                            publish_library_to_sync(
                                &w,
                                &view,
                                &sync,
                                &remembered,
                                &play_events,
                            );
                        }
                    }
                }
                if auto_sync_pending && !w.get_busy() && !view.borrow().library.tracks.is_empty() {
                    auto_sync_pending = false;
                    let lan_enabled = sync_lan_enabled(&remembered);
                    let library = view.borrow().library.clone();
                    let name = remembered.borrow().sync_library_name();
                    let sender = import_sender.clone();
                    w.set_busy(true);
                    w.set_message("Preparing sharing...".into());
                    log_startup(startup_started, "sync catalog worker started");
                    std::thread::spawn(move || {
                        let catalog = build_sync_catalog_for_library(&library, &name);
                        let _ = sender.send(ImportMessage::SyncCatalog {
                            catalog,
                            lan_enabled,
                        });
                    });
                }
                // The windowing backend pushes the platform's accent colour into
                // the context when the window is created and again whenever the
                // system theme changes, so the chosen tone is re-asserted here.
                // The write is a no-op when the colour is unchanged.
                let accent = if w.get_accent_choice() == "system" {
                    platform_accent.borrow().unwrap_or(REFERENCE_ACCENT)
                } else {
                    theme_accent_rgb(&w)
                };
                set_accent_color(accent);
                if let Ok(message) = receiver.try_recv() {
                    match message {
                        ImportMessage::Library(path, result) => {
                            w.set_busy(false);
                            match result {
                                Ok(library) => {
                            player.stop();
                            // A snapshot from another library must never be
                            // offered after this one replaces it.
                            undo.borrow_mut().take();
                            view.borrow_mut().replace(library);
                            credit_pending = false;
                            release_date_pending = true;
                            album_release_pending = false;
                            // Continue where the last launch left off: restore the
                            // remembered source by name, because playlist IDs are
                            // not stable across a re-exported library.
                            {
                                let mut view = view.borrow_mut();
                                if let Some(name) = remembered.borrow().source.clone() {
                                    if let Some(index) = view.sources.iter().position(|id| {
                                        id.and_then(|id| view.library.playlists.get(&id))
                                            .is_some_and(|p| p.name == name)
                                    }) {
                                        view.selected_source = index;
                                        view.reveal_selected_playlist_in_sidebar();
                                        view.rebuild();
                                    }
                                }
                            }
                            refresh_sources(&w, &view.borrow());
                            refresh(&w, &view.borrow());
                            request_availability(
                                &view.borrow(),
                                &mut availability_checker.borrow_mut(),
                            );
                            log_startup(startup_started, "library model ready");
                            if sync.borrow().is_some() {
                                let lan_enabled = sync_lan_enabled(&remembered);
                                let library = view.borrow().library.clone();
                                let name = remembered.borrow().sync_library_name();
                                let sender = import_sender.clone();
                                log_startup(startup_started, "sharing catalog worker started");
                                std::thread::spawn(move || {
                                    let catalog = build_sync_catalog_for_library(&library, &name);
                                    let _ = sender.send(ImportMessage::SyncCatalog {
                                        catalog,
                                        lan_enabled,
                                    });
                                });
                            }
                            {
                                remember_active_library(&path);
                                // The file is opened as a tree, before anything
                                // can change, so an export can preserve fields
                                // the in-memory model does not name.
                                match Document::open(&path) {
                                    Ok(opened) => {
                                        diagnostics::log(
                                            "library",
                                            &format!("opened {} for writing", path.display()),
                                        );
                                        *document.borrow_mut() = Some(opened);
                                    }
                                    Err(error) => {
                                        diagnostics::log(
                                            "library",
                                            &format!(
                                                "{} stays read-only: {error:#}",
                                                path.display()
                                            ),
                                        );
                                        *document.borrow_mut() = None;
                                    }
                                }
                                let shadow_started = std::time::Instant::now();
                                let shadow_path = path.with_extension("db");
                                match eternal_db::library::LibraryStore::open(&shadow_path)
                                    .and_then(|mut store| {
                                        store.import_library(&view.borrow().library).map(|_| ())
                                    })
                                {
                                    Ok(()) => diagnostics::log(
                                        "library",
                                        &format!(
                                            "shadow refreshed in {} ms",
                                            shadow_started.elapsed().as_millis()
                                        ),
                                    ),
                                    Err(error) => diagnostics::log(
                                        "library",
                                        &format!("shadow refresh failed: {error:#}"),
                                    ),
                                }
                                let mut state = remembered.borrow_mut();
                                state.library = Some(path);
                                state.save();
                            }
                            w.set_message(
                                if cfg!(feature = "native-ffmpeg") {
                                    "Library imported"
                                } else {
                                    "Library imported. Playback is unavailable in this build."
                                }
                                .into(),
                            );
                        }
                                Err(e) => w.set_message(e.into()),
                            }
                            // An imported XML already contains the files that
                            // were successfully added to it. Replaying the
                            // session-only add list here re-created tracks the
                            // operator had deliberately removed.
                        }
                        ImportMessage::SyncCatalog {
                            catalog,
                            lan_enabled,
                        } => {
                            w.set_busy(false);
                            let result = match catalog {
                                Ok(catalog) => install_sync_catalog(
                                    &sync,
                                    catalog,
                                    &play_events,
                                    lan_enabled,
                                ),
                                Err(error) => {
                                    diagnostics::log(
                                        "sync",
                                        &format!("sync catalog build failed: {error}"),
                                    );
                                    Err(error)
                                }
                            };
                            if let Err(error) = &result {
                                diagnostics::log(
                                    "sync",
                                    &format!("sync host result failed: {error}"),
                                );
                            }
                            log_startup(startup_started, "sync catalog installed");
                            publish_sync(&w, &sync, result.err(), lan_enabled);
                            // "Preparing sharing..." is a one-shot progress line,
                            // not a persistent status. Clear it once the catalog
                            // has been installed or failed, unless a newer
                            // message has already replaced it.
                            if w.get_message() == "Preparing sharing..." {
                                w.set_message("".into());
                            }
                        }
                        ImportMessage::Files {
                            prepared,
                            remember,
                            covers,
                            skipped,
                        } => {
                            let inserted = {
                                let mut current = view.borrow_mut();
                                let inserted =
                                    media_import::insert(&mut current.library, prepared);
                                if !inserted.added.is_empty() {
                                    refresh_smart_playlists(&mut current.library);
                                    current.rebuild();
                                }
                                inserted
                            };
                            // A picture the archive carried covers the tracks it
                            // arrived with, unless a track carries its own. This
                            // happens after insertion because the cache is keyed
                            // by the track's identity, which insertion assigns.
                            let mut save_failure = None;
                            let mut covers_failed = 0usize;
                            for (index, path) in inserted.added_paths.iter().enumerate() {
                                let Some((_, cover)) =
                                    covers.iter().find(|(track, _)| track == path)
                                else {
                                    continue;
                                };
                                let Some(id) = inserted.added.get(index).copied() else {
                                    continue;
                                };
                                let has_own = view
                                    .borrow()
                                    .library
                                    .track(id)
                                    .is_some_and(|track| track.artwork_count.unwrap_or(0) > 0);
                                if !has_own && artwork::store_cover(id, cover).is_err() {
                                    covers_failed += 1;
                                }
                            }
                            if !inserted.added.is_empty() {
                                credit_pending = false;
                                refresh_sources(&w, &view.borrow());
                                refresh(&w, &view.borrow());
                                request_availability(
                                    &view.borrow(),
                                    &mut availability_checker.borrow_mut(),
                                );
                                // A file added to the library belongs in the
                                // library file, not only in this session.
                                if !save_library(&w, &view, &document) {
                                    save_failure = Some(w.get_message().to_string());
                                }
                                // The phone sees a revisioned snapshot. Refresh
                                // it in place so imported music appears on the
                                // next mobile poll without restarting sharing.
                                if sync.borrow().is_some() {
                                    let lan_enabled = sync_lan_enabled(&remembered);
                                    let result = start_sync_host(
                                        &view,
                                        &sync,
                                        &remembered.borrow().sync_library_name(),
                                        &play_events,
                                        lan_enabled,
                                    );
                                    publish_sync(&w, &sync, result.err(), lan_enabled);
                                }
                            }
                            // Only remember files while there is no XML document
                            // to carry them. Once a library is open, its save is
                            // the durable record; keeping a second replay list
                            // resurrected deleted tracks on the next launch.
                            if remember && document.borrow().is_none() && !inserted.added_paths.is_empty() {
                                let mut state = remembered.borrow_mut();
                                for path in &inserted.added_paths {
                                    if !state.added_files.iter().any(|kept| kept == path) {
                                        state.added_files.push(path.clone());
                                    }
                                }
                                state.save();
                            }
                            let mut message = format!(
                                "Added {} file{}",
                                inserted.added.len(),
                                if inserted.added.len() == 1 { "" } else { "s" }
                            );
                            if !inserted.duplicates.is_empty() {
                                message.push_str(&format!(
                                    "; {} already in the library",
                                    inserted.duplicates.len()
                                ));
                            }
                            if !inserted.failed.is_empty() {
                                message.push_str(&format!(
                                    "; {} could not be read",
                                    inserted.failed.len()
                                ));
                                if let Some((path, error)) = inserted.failed.first() {
                                    eprintln!(
                                        "eternal: could not add {}: {error}",
                                        path.display()
                                    );
                                }
                            }
                            if skipped > 0 {
                                message.push_str(&format!(
                                    "; {skipped} archive entr{} skipped",
                                    if skipped == 1 { "y" } else { "ies" }
                                ));
                            }
                            if covers_failed > 0 {
                                message.push_str(&format!(
                                    "; cover art could not be saved for {covers_failed}"
                                ));
                            }
                            if let Some(reason) = save_failure {
                                message.push_str(&format!("; changes are in memory only. {reason}"));
                            }
                            w.set_busy(false);
                            w.set_message(message.into());
                        }
                    }
                }
                // Catalogue answers arrive as they are found, so a long lookup
                // shows progress and fills the table while it runs.
                let mut filled_now = false;
                while let Ok(update) = enrich_receiver.try_recv() {
                    match update {
                        enrich::Update::Progress { done, total, label } => {
                            w.set_message(
                                format!("Looking up {}/{}: {label}", done + 1, total).into(),
                            );
                        }
                        enrich::Update::Filled {
                            track,
                            album,
                            year,
                            explicit,
                        } => {
                            let mut current = view.borrow_mut();
                            if let Some(entry) = current.library.tracks.get_mut(&track) {
                                // Only what was missing: the operator's own tags
                                // and classification outrank a catalogue entry.
                                let mut changed = false;
                                if entry.album.is_none() && album.is_some() {
                                    entry.album = album;
                                    changed = true;
                                }
                                if entry.year.is_none() && year.is_some() {
                                    entry.year = year;
                                    changed = true;
                                }
                                if entry.explicit.is_none() {
                                    if let Some(explicit) = explicit {
                                        entry.explicit = Some(explicit);
                                        changed = true;
                                    }
                                }
                                if changed {
                                    filled_now = true;
                                    enrich_dirty = true;
                                }
                            }
                        }
                        enrich::Update::Finished {
                            groups,
                            named,
                            filled,
                            covered,
                            skipped,
                            stopped,
                            failures,
                        } => {
                            *enrich_stop.borrow_mut() = None;
                            if enrich_dirty {
                                save_library(&w, &view, &document);
                                enrich_dirty = false;
                            }
                            let summary = format!(
                                "Lookup {}: {named} of {groups} matched, {filled} field(s) filled, {covered} cover(s), {skipped} skipped{}",
                                if stopped { "stopped" } else { "finished" },
                                if failures == 0 {
                                    String::new()
                                } else {
                                    format!(", {failures} failed")
                                }
                            );
                            diagnostics::log("metadata", &summary);
                            w.set_message(summary.into());
                        }
                    }
                }
                if filled_now {
                    {
                        let mut current = view.borrow_mut();
                        current.rebuild();
                    }
                    refresh(&w, &view.borrow());
                }
                let status = player.status();
                if status.state == PlayState::Playing {
                    if let Some(track_id) = status.current_track {
                        if last_metadata_prefetch != Some(track_id) {
                            last_metadata_prefetch = Some(track_id);
                            let catalog_id = {
                                let current = view.borrow();
                                current.library.track(track_id).and_then(|track| {
                                    library_track_catalog_ids(track).into_iter().next()
                                })
                            };
                            if let Some(catalog_id) = catalog_id {
                                if let Some(server) = sync.borrow().as_ref() {
                                    server.prefetch_track_metadata(&catalog_id);
                                }
                            }
                        }
                    }
                }
                let discord_cover = if w.get_discord_presence()
                    && status.state != PlayState::Stopped
                    && status.current_track.is_some()
                {
                    discord_covers.borrow_mut().poll();
                    discord_covers
                        .borrow_mut()
                        .cover_for(&status.artist, &status.album)
                } else {
                    None
                };
                discord
                    .borrow_mut()
                    .update(&status, discord_cover.as_deref());
                if mix_enabled.get() {
                    if let Some(current_track) = status.current_track {
                        mix_seen.borrow_mut().insert(current_track);
                        let remaining = status
                            .queue_len
                            .saturating_sub(status.queue_position.saturating_add(1));
                        if status.state != PlayState::Stopped
                            && status.queue_len > 0
                            && status.repeat == RepeatMode::Off
                            && remaining <= 2
                            && Instant::now() >= mix_cooldown_until
                        {
                            mix_cooldown_until = Instant::now() + Duration::from_secs(10);
                            let current = view.borrow();
                            let mut seen = mix_seen.borrow_mut();
                            let added = extend_queue_with_mix(
                                &current,
                                &player,
                                current_track,
                                &mut seen,
                            );
                            if added > 0 {
                                w.set_message(
                                    format!("Mix added {added} songs to the queue.").into(),
                                );
                            }
                        }
                    }
                }
                if status.state == PlayState::Playing && status.position_seconds > 0.0 {
                    if let Some(started) = play_requested.borrow_mut().take() {
                        let audible_ms = started.elapsed().as_millis();
                        if audible_ms >= 100 {
                            diagnostics::log(
                                "playback",
                                &format!("first audible after {audible_ms} ms"),
                            );
                        }
                    }
                } else if status.last_error.is_some() {
                    *play_requested.borrow_mut() = None;
                }
                // A track that reaches its end is stamped with the play date
                // and counted. The original makes both movements at that
                // moment and its own updater ran in the same instant, and the
                // playlists that select on either - "Recently Played" and
                // "Top 25 Most Played" - moved with it.
                let events = watcher.borrow_mut().observe(&status);
                let current_meta = {
                    let current = view.borrow();
                    let library_id = current
                        .library
                        .library_persistent_id
                        .map(|id| format!("{id:016x}"))
                        .unwrap_or_else(|| "local-library".to_owned());
                    status.current_track.and_then(|id| {
                        current
                            .library
                            .track(id)
                            .map(|track| listening::TrackMeta::from_track(track, &library_id))
                    })
                };
                listening.borrow_mut().observe(
                    &status,
                    current_meta.as_ref(),
                    events.finished,
                    events.skipped,
                );
                if let Some(track) = events.finished {
                    let now = std::time::SystemTime::now();
                    let mut current = view.borrow_mut();
                    let played_at = eternal_core::xml_timestamp(now);
                    let _ = current
                        .library
                        .record_completed_play(track, played_at.clone());
                    refresh_smart_playlists(&mut current.library);
                    let name = current
                        .library
                        .track(track)
                        .map(|t| t.display_name().to_owned())
                        .unwrap_or_default();
                    let count = current
                        .library
                        .track(track)
                        .and_then(|t| t.play_count)
                        .unwrap_or_default();
                    eprintln!("eternal: recorded a completed play for '{name}' at {played_at}; {count} plays");
                    current.rebuild();
                    drop(current);
                    refresh(&w, &view.borrow());
                    // The play is a movement in the file the original makes at
                    // this instant, so it is written at this instant too.
                    save_library(&w, &view, &document);
                }
                // An advance inside the track's first seconds is a skip: the
                // skip date is stamped with that moment and the skip count moves
                // up by one, and neither play field moves.
                //
                // A skip does not refresh the smart memberships. In the observed
                // session a skip that wrote both fields produced no updater call,
                // while a reversible title edit in the same armed session produced
                // two calls for "Top 25 Most Played" - so the updater was live and
                // the skip simply did not reach it. The revision still moves, so a
                // later trigger recomputes from the new skip data.
                if let Some(track) = events.skipped {
                    let now = std::time::SystemTime::now();
                    let mut current = view.borrow_mut();
                    let skipped_at = eternal_core::xml_timestamp(now);
                    let _ = current.library.record_skip(track, skipped_at.clone());
                    let name = current
                        .library
                        .track(track)
                        .map(|t| t.display_name().to_owned())
                        .unwrap_or_default();
                    let count = current
                        .library
                        .track(track)
                        .and_then(|t| t.skip_count)
                        .unwrap_or_default();
                    eprintln!(
                        "eternal: recorded a skip for '{name}' at {skipped_at}; {count} skips"
                    );
                    current.rebuild();
                    drop(current);
                    refresh(&w, &view.borrow());
                    save_library(&w, &view, &document);
                }
                // Pairs stream from this host, so their completed plays arrive
                // on the sync worker. Apply them on the UI thread so the table,
                // smart playlists and the shared catalog all move together.
                let incoming_ratings = rating_events()
                    .lock()
                    .map(|mut queue| std::mem::take(&mut *queue))
                    .unwrap_or_default();
                if !incoming_ratings.is_empty() {
                    let mut changed = false;
                    {
                        let mut current = view.borrow_mut();
                        for event in incoming_ratings {
                            let Some(track) = event.track_id else { continue };
                            crate::diagnostics::log(
                                "rating",
                                &format!(
                                    "applying sync rating track={track} rating={:?} updated_at={}",
                                    event.rating, event.updated_at
                                ),
                            );
                            if current.library.track(track).is_none() {
                                crate::diagnostics::log(
                                    "rating",
                                    &format!("sync rating track {track} is not in the open library"),
                                );
                                continue;
                            }
                            match current.library.set_track_rating_at(
                                track,
                                event.rating,
                                event.updated_at,
                            ) {
                                Ok(true) => changed = true,
                                Ok(false) => crate::diagnostics::log(
                                    "rating",
                                    &format!(
                                        "sync rating for {track} ignored; a newer timestamp is already saved"
                                    ),
                                ),
                                Err(error) => crate::diagnostics::log(
                                    "rating",
                                    &format!("sync rating failed for {track}: {error}"),
                                ),
                            }
                        }
                        if changed {
                            refresh_smart_playlists(&mut current.library);
                            current.rebuild();
                        }
                    }
                    if changed {
                        refresh(&w, &view.borrow());
                        save_library(&w, &view, &document);
                        if sync.borrow().is_some() {
                            let lan_enabled = sync_lan_enabled(&remembered);
                            let result = start_sync_host(
                                &view,
                                &sync,
                                &remembered.borrow().sync_library_name(),
                                &play_events,
                                lan_enabled,
                            );
                            publish_sync(&w, &sync, result.err(), lan_enabled);
                        }
                    }
                }
                let incoming_playlists = playlist_events()
                    .lock()
                    .map(|mut queue| std::mem::take(&mut *queue))
                    .unwrap_or_default();
                if !incoming_playlists.is_empty() {
                    let mut changed = false;
                    {
                        let mut current = view.borrow_mut();
                        for change in incoming_playlists {
                            match change {
                                PlaylistChange::Create { name, tracks } => {
                                    let next_id = current
                                        .library
                                        .playlists
                                        .keys()
                                        .map(|id| id.0)
                                        .max()
                                        .unwrap_or(0)
                                        .saturating_add(1);
                                    let stamp = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|elapsed| elapsed.as_nanos() as u64)
                                        .unwrap_or(1);
                                    current.library.add_playlist(Playlist {
                                        playlist_id: PlaylistId(next_id),
                                        persistent_id: Some(stamp ^ next_id),
                                        name,
                                        visible: true,
                                        distinguished_kind: None,
                                        pinned: false,
                                        membership: Membership::Explicit(tracks),
                                    });
                                    changed = true;
                                }
                                PlaylistChange::AddTracks { playlist, tracks } => {
                                    if let Some(playlist) =
                                        current.library.playlists.get_mut(&playlist)
                                    {
                                        if let Membership::Explicit(items) = &mut playlist.membership {
                                            for track in tracks {
                                                if !items.contains(&track) {
                                                    items.push(track);
                                                    changed = true;
                                                }
                                            }
                                        }
                                    }
                                }
                                PlaylistChange::RemoveTracks { playlist, tracks } => {
                                    if let Some(playlist) =
                                        current.library.playlists.get_mut(&playlist)
                                    {
                                        if let Membership::Explicit(items) = &mut playlist.membership {
                                            let before = items.len();
                                            items.retain(|track| !tracks.contains(track));
                                            changed |= items.len() != before;
                                        }
                                    }
                                }
                            }
                        }
                        if changed {
                            refresh_smart_playlists(&mut current.library);
                            current.rebuild();
                        }
                    }
                    if changed {
                        refresh(&w, &view.borrow());
                        save_library(&w, &view, &document);
                        if sync.borrow().is_some() {
                            let lan_enabled = sync_lan_enabled(&remembered);
                            let result = start_sync_host(
                                &view,
                                &sync,
                                &remembered.borrow().sync_library_name(),
                                &play_events,
                                lan_enabled,
                            );
                            publish_sync(&w, &sync, result.err(), lan_enabled);
                        }
                    }
                }
                let incoming_sessions = playback_session_events()
                    .lock()
                    .map(|mut queue| std::mem::take(&mut *queue))
                    .unwrap_or_default();
                if !incoming_sessions.is_empty() {
                    let current = view.borrow();
                    let library_id = current
                        .library
                        .library_persistent_id
                        .map(|id| format!("{id:016x}"))
                        .unwrap_or_else(|| "local-library".to_owned());
                    for event in incoming_sessions {
                        match event {
                            PlaybackSessionEvent::Started(start) => {
                                let Some(track) = start.track_id else { continue };
                                let Some(meta) = current
                                    .library
                                    .track(track)
                                    .map(|track| listening::TrackMeta::from_track(track, &library_id))
                                else {
                                    continue;
                                };
                                let inserted = listening.borrow_mut().record_paired_session_start(
                                    &meta,
                                    &start.session_id,
                                    start.device_id.as_deref(),
                                    start.started_at_ms,
                                    start.platform.as_deref(),
                                    start.local_offset_minutes,
                                    start.source_detail.as_deref(),
                                    start.app_version.as_deref(),
                                );
                                diagnostics::log(
                                    "listening",
                                    &format!(
                                        "paired playback started session={} track={} platform={} stored={}",
                                        start.session_id,
                                        start.catalog_id,
                                        start.platform.as_deref().unwrap_or("unknown"),
                                        inserted
                                    ),
                                );
                            }
                            PlaybackSessionEvent::Ended(end) => {
                                let closed = listening.borrow_mut().record_paired_session_end(
                                    &end.session_id,
                                    end.ended_at_ms,
                                    end.position_ms,
                                    end.audible_ms,
                                    Some(end.end_reason.as_str()),
                                );
                                diagnostics::log(
                                    "listening",
                                    &format!(
                                        "paired playback ended session={} reason={} stored={}",
                                        end.session_id, end.end_reason, closed
                                    ),
                                );
                            }
                        }
                    }
                }
                let incoming_plays = play_events
                    .lock()
                    .map(|mut queue| std::mem::take(&mut *queue))
                    .unwrap_or_default();
                if !incoming_plays.is_empty() {
                    let mut changed = false;
                    {
                        let mut current = view.borrow_mut();
                        let library_id = current
                            .library
                            .library_persistent_id
                            .map(|id| format!("{id:016x}"))
                            .unwrap_or_else(|| "local-library".to_owned());
                        for event in incoming_plays {
                            let Some(track) = event.track_id else { continue };
                            let Some(meta) = current
                                .library
                                .track(track)
                                .map(|track| listening::TrackMeta::from_track(track, &library_id))
                            else {
                                continue;
                            };
                            let accepted = listening.borrow_mut().record_paired_play(
                                &meta,
                                event.event_id.as_deref(),
                                event.device_id.as_deref(),
                                event.played_at,
                                event.platform.as_deref(),
                                event.local_offset_minutes,
                                event.audible_ms,
                                event.source_detail.as_deref(),
                                event.app_version.as_deref(),
                                event.playback_session_id.as_deref(),
                            );
                            diagnostics::log(
                                "listening",
                                &format!(
                                    "paired play {} event_id={} session_id={} platform={}",
                                    if accepted { "accepted" } else { "duplicate" },
                                    event.event_id.as_deref().unwrap_or("none"),
                                    event.playback_session_id.as_deref().unwrap_or("none"),
                                    event.platform.as_deref().unwrap_or("unknown")
                                ),
                            );
                            if !accepted {
                                continue;
                            }
                            let played_at = match event.played_at {
                                Some(ms) => listening::epoch_ms_to_xml(ms),
                                None => {
                                    eternal_core::xml_timestamp(std::time::SystemTime::now())
                                }
                            };
                            if current
                                .library
                                .record_completed_play(track, played_at)
                                .is_ok()
                            {
                                changed = true;
                            }
                        }
                        if changed {
                            refresh_smart_playlists(&mut current.library);
                            current.rebuild();
                        }
                    }
                    if changed {
                        refresh(&w, &view.borrow());
                        save_library(&w, &view, &document);
                        if sync.borrow().is_some() {
                            let lan_enabled = sync_lan_enabled(&remembered);
                            let result = start_sync_host(
                                &view,
                                &sync,
                                &remembered.borrow().sync_library_name(),
                                &play_events,
                                lan_enabled,
                            );
                            publish_sync(&w, &sync, result.err(), lan_enabled);
                        }
                    }
                }
                w.set_active_playback(status.queue_len > 0 && status.state != PlayState::Stopped);
                // The table marks the row the player is on. It is derived here
                // because playback changes it without the library changing.
                let playing_row = status
                    .current_track
                    .and_then(|id| view.borrow().visible.iter().position(|visible| *visible == id))
                    .map(|index| index as i32)
                    .filter(|_| status.state != PlayState::Stopped)
                    .unwrap_or(-1);
                if w.get_playing_row() != playing_row {
                    w.set_playing_row(playing_row);
                    if w.get_library_view() == 1 {
                        refresh(&w, &view.borrow());
                    }
                }
                // Actions asked for at startup, which is how a chain beginning
                // with a pointer click can be exercised at all: synthetic pointer
                // input does not reach this window's client area here. Debug
                // builds only, and only once the rows exist.
                #[cfg(debug_assertions)]
                if !debug_actions_done {
                    let actions = diagnostics::startup_actions();
                    if !actions.is_empty() && w.get_rows().row_count() > 0 {
                        debug_actions_done = true;
                        for action in actions {
                            match action {
                                diagnostics::Action::OpenPreferences => {
                                    diagnostics::log("prefs", "opened by a startup action");
                                    w.set_preferences_open(true)
                                }
                                diagnostics::Action::ClickHeader(column) => {
                                    w.invoke_header_clicked(column)
                                }
                                diagnostics::Action::HeaderContextPreview(column) => {
                                    w.invoke_header_context_clicked(
                                        column,
                                        slint::LogicalPosition::new(720.0, 240.0),
                                    );
                                }
                                diagnostics::Action::PlayRow(row) => w.invoke_activate_row(row),
                                diagnostics::Action::OpenGetInfo(row) => {
                                    // Select first: the panel opens on the row the
                                    // table has selected, the same way Ctrl+Shift+I does.
                                    w.set_selected_row(row);
                                    diagnostics::log(
                                        "info",
                                        &format!("opened by a startup action: row {row}"),
                                    );
                                    w.invoke_open_info();
                                }
                                diagnostics::Action::OpenDelete(row) => {
                                    w.set_selected_row(row);
                                    diagnostics::log(
                                        "delete",
                                        &format!("dialog opened by a startup action: row {row}"),
                                    );
                                    ask_to_delete(&w);
                                }
                                diagnostics::Action::OpenConversion(cd) => {
                                    diagnostics::log(
                                        "conversion",
                                        &format!(
                                            "panel opened by a startup action: {}",
                                            if cd { "CD page" } else { "file page" }
                                        ),
                                    );
                                    if cd {
                                        debug_open_cd_pending = true;
                                    } else {
                                        w.set_conversion_source(0);
                                        w.set_conversion_open(true);
                                    }
                                }
                                diagnostics::Action::StartConversion => {
                                    debug_start_pending = true;
                                }
                                diagnostics::Action::QueueFile(path) => {
                                    w.invoke_conversion_queue_add(path.into());
                                }
                                diagnostics::Action::ExpandArtwork => {
                                    debug_expand_pending = true;
                                }
                                diagnostics::Action::GetMissingMetadata => {
                                    w.invoke_get_missing_metadata();
                                }
                                diagnostics::Action::InfoTab(tab) => {
                                    w.set_info_tab(tab);
                                }
                                diagnostics::Action::OpenMenu(index) => {
                                    w.set_open_menu(index);
                                    w.set_open_sub(-1);
                                    w.invoke_menu_opened(index);
                                }
                                diagnostics::Action::ContextPreview(row) => {
                                    w.set_selected_row(row);
                                    let entries = {
                                        let current = view.borrow();
                                        current
                                            .track_at(row)
                                            .and_then(|id| current.library.track(id))
                                            .map(|track| {
                                                menus::context_entries(
                                                    track.display_name(),
                                                    track.media.disabled != Some(true),
                                                    track.album.as_deref().unwrap_or(""),
                                                    track.display_artist(),
                                                )
                                            })
                                    };
                                    if let Some(entries) = entries {
                                        w.set_context_row(row);
                                        w.set_context_x(720.0);
                                        w.set_context_y(420.0);
                                        w.set_context_entries(
                                            Rc::new(VecModel::from(entries)).into(),
                                        );
                                        w.set_context_open(true);
                                    }
                                }
                                diagnostics::Action::DiscHeader(column) => {
                                    // Not invoked here: the disc read is still
                                    // in flight and the table has no rows. The
                                    // tick below runs it once they exist.
                                    debug_disc_sort_pending = Some(column);
                                }
                                diagnostics::Action::DiscContext(row) => {
                                    // The source list's disc entry read the disc
                                    // the same way; a pointer cannot reach either
                                    // the entry or the table's right click.
                                    w.invoke_disc_selected(w.get_selected_disc());
                                    diagnostics::log(
                                        "disc",
                                        &format!("CD page and its menu opened by a startup action (row {row})"),
                                    );
                                    w.set_context_row(row);
                                    w.set_context_x(720.0);
                                    w.set_context_y(300.0);
                                    w.set_context_entries(
                                        Rc::new(VecModel::from(menus::disc_context_entries())).into(),
                                    );
                                    w.set_context_open(true);
                                }
                                diagnostics::Action::CoverContextPreview => {
                                    w.invoke_cover_context_clicked(slint::LogicalPosition::new(
                                        40.0, 700.0,
                                    ));
                                }
                                diagnostics::Action::ChooseContextEntry(id) => {
                                    // Copying a cover needs the picture the display
                                    // has not loaded yet on the first tick, so the
                                    // wish waits for it rather than failing.
                                    if id == "copy-cover" && current_cover.borrow().is_none() {
                                        debug_context_action = Some(id);
                                    } else {
                                        w.invoke_context_chosen(id.into());
                                    }
                                }
                                diagnostics::Action::ConvertRow(row) => {
                                    w.set_selected_row(row);
                                    w.set_conversion_source(0);
                                    w.set_conversion_open(true);
                                    if let Some(path) =
                                        convertible_selection(&w, &view, &player)
                                    {
                                        w.invoke_conversion_queue_add(
                                            path.to_string_lossy().into_owned().into(),
                                        );
                                    }
                                }
                                diagnostics::Action::TooltipPreview => {
                                    w.set_tooltip_text(
                                        "REA Album Admission 20261020".into(),
                                    );
                                    w.set_tooltip_y(300.0);
                                }
                                diagnostics::Action::RemoveFromLibrary(row) => {
                                    w.set_selected_row(row);
                                    diagnostics::log(
                                        "delete",
                                        &format!(
                                            "library-only removal by a startup action: row {row}"
                                        ),
                                    );
                                    delete_selection(&w, &view, &player, &document, &remembered, false);
                                }
                                diagnostics::Action::AddPaths(paths) => {
                                    diagnostics::log(
                                        "import",
                                        &format!(
                                            "adding {} path(s) by a startup action",
                                            paths.len()
                                        ),
                                    );
                                    // Not remembered: a path named by a startup
                                    // action is evidence being gathered, not a
                                    // choice the operator made.
                                    begin_add_files(paths, false);
                                }
                                diagnostics::Action::AddPathsFile(file) => {
                                    match std::fs::read_to_string(&file) {
                                        Ok(text) => {
                                            let paths: Vec<PathBuf> = text
                                                .trim_start_matches('\u{feff}')
                                                .lines()
                                                .map(str::trim)
                                                .filter(|path| !path.is_empty())
                                                .map(PathBuf::from)
                                                .collect();
                                            diagnostics::log(
                                                "import",
                                                &format!(
                                                    "adding {} path(s) from {}",
                                                    paths.len(),
                                                    file.display()
                                                ),
                                            );
                                            begin_add_files(paths, false);
                                        }
                                        Err(error) => diagnostics::log(
                                            "import",
                                            &format!(
                                                "could not read {}: {error}",
                                                file.display()
                                            ),
                                        ),
                                    }
                                }
                            }
                        }
                    }
                }
                #[cfg(debug_assertions)]
                if let Some(id) = debug_context_action.clone() {
                    if current_cover.borrow().is_some() {
                        debug_context_action = None;
                        w.invoke_context_chosen(id.into());
                    }
                }
                #[cfg(debug_assertions)]
                if debug_expand_pending && w.get_has_now_playing() {
                    debug_expand_pending = false;
                    w.set_artwork_expanded(true);
                }
                #[cfg(debug_assertions)]
                if debug_open_cd_pending && w.get_selected_disc() >= 0 {
                    debug_open_cd_pending = false;
                    diagnostics::log(
                        "conversion",
                        "CD page opened after disc discovery by a startup action",
                    );
                    open_cd_import(&w);
                }
                #[cfg(debug_assertions)]
                if debug_start_pending && !w.get_conversion_busy() {
                    debug_start_pending = false;
                    diagnostics::log("conversion", "start pressed by a startup action");
                    w.invoke_conversion_start();
                }
                #[cfg(debug_assertions)]
                if let Some(column) = debug_disc_sort_pending {
                    if w.get_disc_rows().row_count() > 0 {
                        debug_disc_sort_pending = None;
                        w.invoke_disc_header_clicked(column);
                        // The order is logged because the sort is the thing
                        // under test and a pointer cannot reach the header here.
                        let rows = w.get_disc_rows();
                        let names: Vec<String> = (0..rows.row_count())
                            .filter_map(|index| rows.row_data(index))
                            .filter_map(|cells| cells.row_data(2))
                            .map(|value| value.to_string())
                            .collect();
                        diagnostics::log(
                            "disc",
                            &format!(
                                "sorted by column {column} ({} rows): {}",
                                names.len(),
                                names.join(", ")
                            ),
                        );
                    }
                }
                // The display shows the playing track's cover. The extraction is
                // per track, not per tick, and a track without artwork clears the
                // picture rather than keeping the previous one.
                let playing_track = status
                    .current_track
                    .filter(|_| status.state != PlayState::Stopped);
                if w.get_cover_flow() {
                    request_cover_flow_covers(
                        &view.borrow(),
                        w.get_cover_flow_current().max(0) as usize,
                        &cover_tx,
                        &cover_pending,
                    );
                }
                if w.get_library_view() == 2 {
                    request_selected_artist_assets(
                        &view.borrow(),
                        &portrait_tx,
                        &portrait_pending,
                        &profile_tx,
                        &profile_pending,
                    );
                    request_artist_album_covers(&view.borrow(), &cover_tx, &cover_pending);
                }
                let mut cover_flow_changed = false;
                while let Ok((track, source, cover, thumbnail, accent)) = cover_result_rx.try_recv() {
                    cover_pending.borrow_mut().remove(&(track, source.clone()));
                    artwork.borrow_mut().remember(track, &source, cover.clone());
                    let mut current_view = view.borrow_mut();
                    let current_source = current_view.library.track(track)
                        .and_then(|entry| entry.path.as_deref())
                        .and_then(media_import::source_path);
                    if current_source.as_deref() != Some(source.as_path()) {
                        continue;
                    }
                    current_view.album_cover_accents.remove(&track);
                    if let Some(accent) = accent {
                        current_view.album_cover_accents.insert(track, accent);
                    }
                    current_view.cover_paths.insert(track, cover.clone());
                    current_view.album_cover_paths.insert(track, thumbnail);
                    drop(current_view);
                    cover_flow_changed = true;
                    if playing_track == Some(track) {
                        *current_cover.borrow_mut() = cover.clone();
                        *current_palette.borrow_mut() = accent;
                        if let Some(accent) = accent {
                            w.set_transport_artwork_color(slint::Color::from_rgb_u8(
                                accent.accent.0,
                                accent.accent.1,
                                accent.accent.2,
                            ));
                            w.set_transport_artwork_ink(slint::Color::from_rgb_u8(
                                accent.ink.0,
                                accent.ink.1,
                                accent.ink.2,
                            ));
                            w.set_transport_artwork_accent(true);
                        } else {
                            w.set_transport_artwork_accent(false);
                        }
                        if let Some(path) = cover.as_ref() {
                            let _ = palette_tx.send((track, path.clone()));
                        }
                        let image = cover
                            .and_then(|cover| slint::Image::load_from_path(&cover).ok())
                            .unwrap_or_default();
                        w.set_has_artwork(image.size().width > 0);
                        w.set_artwork(image);
                    }
                }
                if w.get_library_view() == 1 && !w.get_cover_flow() && !w.get_disc_open() {
                    let start = w.get_album_cover_start().max(0) as usize;
                    let end = w.get_album_cover_end().max(0) as usize;
                    let request = (start, end, w.get_album_grid_items());
                    if start < end && (cover_flow_changed || last_album_cover_request.as_ref() != Some(&request)) {
                        request_album_grid_covers(
                            &view.borrow(), &cover_tx, &cover_pending, start, end,
                        );
                        last_album_cover_request = Some(request);
                    }
                } else {
                    last_album_cover_request = None;
                }
                if cover_flow_changed
                    && (w.get_cover_flow() || w.get_library_view() == 1 || w.get_library_view() == 2)
                {
                    asset_refresh_dirty = true;
                }
                let mut artist_assets_changed = false;
                let local_portrait_revision =
                    artist_portraits::shared_local_portrait_revision();
                if local_portrait_revision != last_local_portrait_revision {
                    last_local_portrait_revision = local_portrait_revision;
                    view.borrow_mut().artist_portraits.clear();
                    portrait_pending.borrow_mut().clear();
                    artist_assets_changed = true;
                }
                while let Ok((artist, portrait)) = portrait_result_rx.try_recv() {
                    portrait_pending.borrow_mut().remove(&artist);
                    view.borrow_mut().artist_portraits.insert(artist, portrait);
                    artist_assets_changed = true;
                }
                while let Ok((artist, reply)) = profile_result_rx.try_recv() {
                    profile_pending.borrow_mut().remove(&artist);
                    let info = reply.profile.map_or_else(
                        || view::ArtistProfileInfo {
                            status: reply.message,
                            ..Default::default()
                        },
                        |profile| view::ArtistProfileInfo {
                            bio: profile.bio,
                            tags: profile.tags,
                            similar: profile.similar,
                            status: String::new(),
                        },
                    );
                    view.borrow_mut().artist_profiles.insert(artist, info);
                    artist_assets_changed = true;
                }
                if artist_assets_changed && w.get_library_view() == 2 {
                    asset_refresh_dirty = true;
                }
                if asset_refresh_dirty
                    && last_asset_refresh.elapsed() >= Duration::from_millis(200)
                {
                    last_asset_refresh = std::time::Instant::now();
                    asset_refresh_dirty = false;
                    refresh(&w, &view.borrow());
                }
                if playing_track != shown_artwork || cover_refresh.replace(false) {
                    shown_artwork = playing_track;
                    let album_cover = playing_track.and_then(|id| {
                        let track = view.borrow().library.track(id).cloned()?;
                        album_artwork::primary(&album_artwork::AlbumRef::from_track(&track))
                    });
                    let cover = album_cover.or_else(|| {
                        playing_track.and_then(|id| {
                            let path = view
                                .borrow()
                                .library
                                .track(id)
                                .and_then(|track| track.path.as_deref())
                                .and_then(media_import::source_path)?;
                            let cached = artwork.borrow().cached(id, &path);
                            if let Some(cached) = cached {
                                cached
                            } else {
                                let key = (id, path.clone());
                                if !cover_pending.borrow().contains(&key) {
                                    cover_pending.borrow_mut().insert(key);
                                    let _ = cover_tx.send((id, path));
                                }
                                None
                            }
                        })
                    });
                    *current_cover.borrow_mut() = cover.clone();
                    w.set_transport_artwork_accent(false);
                    if let (Some(track), Some(path)) = (playing_track, cover.as_ref()) {
                        // Keep the previous resolved palette until this cover's
                        // palette arrives; clearing it here causes a neutral
                        // flash on the player bar at every track change.
                        let _ = palette_tx.send((track, path.clone()));
                    } else {
                        // No artwork to resolve; fall back to the neutral field.
                        *current_palette.borrow_mut() = None;
                    }
                    let image = cover
                        .and_then(|cover| slint::Image::load_from_path(&cover).ok())
                        .unwrap_or_default();
                    // The corner box draws a placeholder when the track has no
                    // cover, so it needs to know the difference.
                    w.set_has_artwork(image.size().width > 0);
                    w.set_artwork(image);
                }
                while let Ok((track, path, accent)) = palette_result_rx.try_recv() {
                    if playing_track == Some(track)
                        && current_cover.borrow().as_deref() == Some(path.as_path())
                    {
                        *current_palette.borrow_mut() = accent;
                        if let Some(accent) = accent {
                            w.set_transport_artwork_color(slint::Color::from_rgb_u8(
                                accent.accent.0,
                                accent.accent.1,
                                accent.accent.2,
                            ));
                            w.set_transport_artwork_ink(slint::Color::from_rgb_u8(
                                accent.ink.0,
                                accent.ink.1,
                                accent.ink.2,
                            ));
                            w.set_transport_artwork_accent(true);
                        } else {
                            w.set_transport_artwork_accent(false);
                        }
                    }
                }
                w.set_has_now_playing(
                    playing_track.is_some()
                        || (status.current_cdda.is_some()
                            && status.state != PlayState::Stopped),
                );
                let failed = status.last_error.is_some();
                w.set_playback_error(status.last_error.unwrap_or_default().into());
                w.set_playing(status.state == PlayState::Playing);
                // The player has produced sound, or has given up on doing so.
                // Either way the wait is over and the display must stop saying
                // it is loading.
                if w.get_loading() && (status.state == PlayState::Playing || failed) {
                    w.set_loading(false);
                }
                // The header's shuffle toggle reflects the player, which owns
                // the setting.
                if w.get_shuffle() != status.shuffle {
                    w.set_shuffle(status.shuffle);
                }
                w.set_repeat_mode(match status.repeat {
                    RepeatMode::Off => 0,
                    RepeatMode::All => 1,
                    RepeatMode::One => 2,
                });
                // A disc is catalogued after its rows are already on screen.
                // Prefer the named row over the queue item's initial "Track
                // 01" fallback, so a disc quick-started during the lookup still
                // gains its names as soon as the lookup answers.
                let cdda_meta = status
                    .current_cdda
                    .as_ref()
                    .filter(|track| track.drive as i32 == w.get_selected_disc())
                    .and_then(|track| {
                        let rows = w.get_disc_rows();
                        (0..rows.row_count()).find_map(|row| {
                            let cells = rows.row_data(row)?;
                            let number = cells.row_data(0)?.as_str().parse::<u8>().ok()?;
                            (number == track.track.number).then(|| {
                                (
                                    cells
                                        .row_data(2)
                                        .map(|value| value.to_string())
                                        .unwrap_or_default(),
                                    cells
                                        .row_data(4)
                                        .map(|value| value.to_string())
                                        .unwrap_or_default(),
                                )
                            })
                        })
                    });
                let now_key = status
                    .current_cdda
                    .as_ref()
                    .map(|track| {
                        format!(
                            "cd:{}:{}:{}",
                            track.drive,
                            track.track.number,
                            cdda_meta.as_ref().map_or("", |(title, _)| title)
                        )
                    })
                    .unwrap_or_else(|| {
                        format!("{:?}:{}", status.current_track, status.queue_position)
                    });
                let now_title = cdda_meta
                    .as_ref()
                    .map(|(title, _)| title.as_str())
                    .filter(|title| !title.is_empty())
                    .unwrap_or(status.title.as_str());
                let now_artist = cdda_meta
                    .as_ref()
                    .map(|(_, artist)| artist.as_str())
                    .filter(|artist| !artist.is_empty())
                    .unwrap_or(status.artist.as_str());
                w.set_now_track_key(now_key.into());
                w.set_now_playing(if now_title.is_empty() {
                    "Eternal".into()
                } else {
                    now_title.into()
                });
                w.set_now_artist(now_artist.into());
                let now_explicit = status
                    .current_track
                    .and_then(|id| {
                        let v = view.borrow();
                        v.library.track(id).map(|track| {
                            track.explicit == Some(true)
                                || (track.explicit.is_none()
                                    && eternal_core::explicit::known_explicit_title_artist(
                                        track.name.as_deref().unwrap_or_default(),
                                        track.artist.as_deref().unwrap_or_default(),
                                    ))
                        })
                    })
                    .unwrap_or(false);
                w.set_now_explicit(now_explicit);
                let now_year = status
                    .current_track
                    .and_then(|id| view.borrow().library.track(id).and_then(|track| track.year));
                let show_album_year = remembered.borrow().show_album_year();
                let now_album = if status.album.trim().is_empty() {
                    String::new()
                } else if show_album_year {
                    if let Some(year) = now_year {
                        format!("{} ({year})", status.album)
                    } else {
                        status.album.clone()
                    }
                } else {
                    status.album.clone()
                };
                w.set_now_album(now_album.into());
                let now_quality = if status.current_cdda.is_some() {
                    "CD audio \u{00b7} 16-bit / 44.1 kHz".to_owned()
                } else {
                    status
                        .current_track
                        .and_then(|id| view.borrow().library.track(id).map(quality_label))
                        .unwrap_or_default()
                };
                w.set_now_quality(now_quality.into());
                let now_festive = {
                    let current = view.borrow();
                    status
                        .current_track
                        .and_then(|id| current.library.track(id))
                        .is_some_and(festive_track)
                };
                w.set_now_festive(now_festive);
                let now_rating = status
                    .current_track
                    .and_then(|id| {
                        view.borrow()
                            .library
                            .track(id)
                            .and_then(|track| track.rating)
                    })
                    .map(|rating| i32::from(rating.min(100) / 20))
                    .unwrap_or(0);
                w.set_now_rating(now_rating);
                w.set_player_rating_visible(status.current_track.is_some() && !w.get_disc_open());
                if let Some(duration) = status.duration_seconds {
                    let elapsed = clock(status.position_seconds);
                    w.set_now_time(format!("{elapsed} | {}", clock(duration)).into());
                    w.set_now_remaining_time(
                        format!("{elapsed} | -{}", clock(duration - status.position_seconds)).into(),
                    );
                } else {
                    w.set_now_time("".into());
                    w.set_now_remaining_time("".into());
                }
                w.set_duration(status.duration_seconds.unwrap_or(0.0) as f32);
                w.set_volume_value(status.volume * 100.0);
            },
        );
    }
    // The scrubber gets its own, faster tick.
    //
    // The position is the one value that has to keep up with the sound, and the
    // rest of the interface changes far less often. A tick of about 60 Hz keeps
    // the playhead moving in small, even steps; the renderer draws it with
    // sub-pixel precision, so the motion reads as continuous rather than as a
    // series of jumps. The position is left alone while the pointer is dragging
    // the scrubber, so the drag is not fought by the update.
    {
        let weak = window.as_weak();
        let player = player.clone();
        // The plan decided the rectangle before the window was shown; this tick
        // only schedules the one thing that has to wait for the window to exist
        // (maximising) and then verifies the result.
        let mut settled = false;
        position_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(16),
            move || {
                let Some(w) = weak.upgrade() else { return };
                if !settled {
                    settled = true;
                    // The size is applied a moment after the window exists: a
                    // size asked for before the window is mapped is dropped,
                    // and the window comes up at the smallest size its
                    // contents allow, which is the half-size window the
                    // original never had.
                    let weak2 = weak.clone();
                    let planned2 = planned.clone();
                    slint::Timer::single_shot(Duration::from_millis(250), move || {
                        let Some(w) = weak2.upgrade() else { return };
                        // Maximising is the one action the plan needs after the
                        // window is shown: it cannot be done earlier, because the
                        // backend's own size pass undoes it, and the plan has
                        // already given the window the display's work area as an
                        // explicit size so the two agree.
                        if let window_plan::Plan::Maximize { .. } = planned2 {
                            w.window().set_maximized(true);
                        }
                        // Everything else is verification: the plan decided the
                        // rectangle, and a difference is a wrong plan to fix, not
                        // a window to move again.
                        let position = w.window().position();
                        let size = w.window().size();
                        window_log(&format!(
                            "window verified at ({}, {}) {}x{} against plan {planned2:?}",
                            position.x, position.y, size.width, size.height
                        ));
                    });
                }
                if w.get_seeking() {
                    return;
                }
                w.set_position(player.position_seconds() as f32);
            },
        );
    }
    // A watcher for the window's place. The application moves the window only
    // when it starts, so a window that jumps while it is being used is being
    // moved by something else; this prints each change with the action that
    // preceded it, which is what makes the next report diagnosable instead of
    // a description of the symptom.
    {
        let weak = window.as_weak();
        let last_action = last_action.clone();
        let mut last: Option<(i32, i32)> = None;
        position_watcher.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(250),
            move || {
                let Some(w) = weak.upgrade() else { return };
                let position = w.window().position();
                let now = (position.x, position.y);
                if let Some(previous) = last {
                    if previous != now {
                        // Say *what kind* of move it was. A move after a user
                        // action and a window manager settling a maximised frame
                        // look identical in the numbers, and only the second is
                        // expected - so the label has to distinguish them rather
                        // than attributing every move to the last thing clicked.
                        let action = last_action.borrow().clone();
                        let kind = if action == "start" {
                            "no action: the window manager moved it"
                        } else {
                            "after the action recorded above"
                        };
                        window_log(&format!(
                            "window moved to ({}, {}) from ({}, {}) ({kind}; last action '{action}')",
                            now.0, now.1, previous.0, previous.1
                        ));
                    }
                }
                last = Some(now);
            },
        );
    }
    // An explicit path always wins; otherwise continue with the library this
    // machine opened last time, if it is still there.
    let mut importing_library = false;
    log_startup(startup_started, "library restore requested");
    if let Some(path) = std::env::args_os().nth(1) {
        begin_import(path.into(), true);
        importing_library = true;
    } else if let Some(previous) = remembered.borrow().library.clone() {
        if previous.is_file() {
            eprintln!("eternal: reopening {}", previous.display());
            begin_import(previous, true);
            importing_library = true;
        } else {
            open_default_library(&window, &view, &document, &remembered);
        }
    } else {
        open_default_library(&window, &view, &document, &remembered);
    }
    // With no XML library to wait for, the files added in earlier sessions are
    // restored now; after an import they are applied when it completes.
    if !importing_library {
        let files = remembered.borrow().added_files.clone();
        if !files.is_empty() {
            begin_add_files(files, false);
        }
    }
    window.set_reduce_motion(prefers_reduced_motion());
    // The raw native handle becomes available only after the window has been
    // created and the event loop has run at least once. Retry briefly after
    // show instead of treating that timing as a permanent feature failure.
    window.show()?;
    log_startup(startup_started, "window shown");
    {
        let weak = window.as_weak();
        slint::Timer::single_shot(Duration::from_millis(50), move || {
            if weak.upgrade().is_some() {
                log_startup(startup_started, "event loop ready");
            }
        });
    }
    // The desktop player display owns the same animated artwork field as the
    // phone and TV. Keep the surface small (220 x 24) and let Slint stretch it;
    // this bounds the CPU work while still producing a smooth field.
    let lava_timer = slint::Timer::default();
    {
        let weak = window.as_weak();
        let palette = current_palette.clone();
        let last = Rc::new(std::cell::Cell::new(std::time::Instant::now()));
        let phase = Rc::new(std::cell::Cell::new(0.0f32));
        let frost_cache: Rc<RefCell<Option<(u64, [[u8; 3]; 8], slint::Image)>>> =
            Rc::new(RefCell::new(None));
        lava_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(33),
            move || {
                let Some(w) = weak.upgrade() else { return };
                let now = std::time::Instant::now();
                let elapsed = now.duration_since(last.get()).as_secs_f32();
                last.set(now);
                let playlist_mode = w.get_library_view() == 4 && w.get_playlist_hero_visible();
                let artist_mode = w.get_library_view() == 2;
                // Reduce Motion stops both systems: the cover queue is already
                // skipped by the rotation timer, and this freezes the lava at a
                // stable palette-derived frame instead of animating behind it.
                if !w.get_reduce_motion()
                    && (w.get_playing()
                        || w.get_library_view() == 1
                        || playlist_mode
                        || artist_mode)
                {
                    phase.set(phase.get() + elapsed * 0.55);
                }
                if !w.get_has_now_playing()
                    && w.get_library_view() != 1
                    && !playlist_mode
                    && !artist_mode
                {
                    return;
                }
                let album_palette = {
                    let model = w.get_album_lava_palette();
                    if model.row_count() >= 8 {
                        let mut colours = [[0u8; 3]; 8];
                        for (index, colour) in colours.iter_mut().enumerate() {
                            let value = model.row_data(index).unwrap_or_default();
                            *colour = [value.red(), value.green(), value.blue()];
                        }
                        Some(colours)
                    } else {
                        None
                    }
                };
                let playing_palette = || {
                    palette
                        .borrow()
                        .map(|accent| accent.palette)
                        .unwrap_or_else(lava::neutral)
                };
                let playlist_palette = {
                    let model = w.get_playlist_lava_palette();
                    if model.row_count() >= 8 {
                        let mut colours = [[0u8; 3]; 8];
                        for (index, colour) in colours.iter_mut().enumerate() {
                            let value = model.row_data(index).unwrap_or_default();
                            *colour = [value.red(), value.green(), value.blue()];
                        }
                        Some(colours)
                    } else {
                        None
                    }
                };
                let artist_palette = {
                    let model = w.get_artist_lava_palette();
                    if model.row_count() >= 8 {
                        let mut colours = [[0u8; 3]; 8];
                        for (index, colour) in colours.iter_mut().enumerate() {
                            let value = model.row_data(index).unwrap_or_default();
                            *colour = [value.red(), value.green(), value.blue()];
                        }
                        Some(colours)
                    } else {
                        None
                    }
                };
                let (red, green, blue) = theme_accent_rgb(&w);
                let palettes = lava_palettes(
                    w.get_library_view(),
                    playlist_mode,
                    w.get_album_lava_choice() == "theme",
                    [red, green, blue],
                    w.get_theme_dark(),
                    w.get_has_now_playing(),
                    palette.borrow().map(|accent| accent.palette),
                    album_palette,
                    artist_palette,
                    playlist_palette,
                );
                let bar_palette = palettes.player_bar;
                let frost_mode = String::from("off");
                let december = current_month() == 12;
                let frost_active = w.get_has_now_playing()
                    && match frost_mode.as_str() {
                        "christmas" => december && w.get_now_festive(),
                        "december" => december,
                        "always" => true,
                        _ => false,
                    };
                if frost_active {
                    use std::hash::{Hash, Hasher};
                    let frost_palette = playing_palette();
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    w.get_now_track_key().hash(&mut hasher);
                    let seed = hasher.finish();
                    let needs_render = frost_cache.borrow().as_ref().is_none_or(
                        |(cached_seed, cached_palette, _)| {
                            *cached_seed != seed || *cached_palette != frost_palette
                        },
                    );
                    if needs_render {
                        let pixels = lava::render_frost(480, 64, frost_palette, seed);
                        let mut buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(480, 64);
                        for (index, chunk) in pixels.chunks_exact(3).enumerate() {
                            buffer.make_mut_slice()[index] =
                                slint::Rgb8Pixel::new(chunk[0], chunk[1], chunk[2]);
                        }
                        let image = slint::Image::from_rgb8(buffer);
                        w.set_player_frost(image.clone());
                        *frost_cache.borrow_mut() = Some((seed, frost_palette, image));
                    }
                    w.set_frost_active(true);
                    w.set_player_lava_scrim(lava::frost_scrim_alpha(&frost_palette));
                } else {
                    w.set_frost_active(false);
                }
                let bar_pixels = lava::render(220, 24, phase.get(), bar_palette);
                if !frost_active {
                    w.set_player_lava_scrim(lava::scrim_alpha_for_rgb(&bar_pixels));
                }
                let mut bar_buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(220, 24);
                for (index, chunk) in bar_pixels.chunks_exact(3).enumerate() {
                    bar_buffer.make_mut_slice()[index] =
                        slint::Rgb8Pixel::new(chunk[0], chunk[1], chunk[2]);
                }
                let bar_image = slint::Image::from_rgb8(bar_buffer);
                w.set_player_lava(bar_image.clone());
                if let Some(library_palette) = palettes.library {
                    if library_palette == bar_palette {
                        w.set_library_lava(bar_image);
                    } else {
                        let library_pixels = lava::render(220, 24, phase.get(), library_palette);
                        let mut buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(220, 24);
                        for (index, chunk) in library_pixels.chunks_exact(3).enumerate() {
                            buffer.make_mut_slice()[index] =
                                slint::Rgb8Pixel::new(chunk[0], chunk[1], chunk[2]);
                        }
                        w.set_library_lava(slint::Image::from_rgb8(buffer));
                    }
                }
            },
        );
    }
    let playlist_rotation = slint::Timer::default();
    {
        let weak = window.as_weak();
        playlist_rotation.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(25),
            move || {
                let Some(w) = weak.upgrade() else { return };
                if !w.get_reduce_motion() {
                    rotate_playlist_hero(&w);
                }
            },
        );
    }
    #[cfg(any(windows, target_os = "linux"))]
    let drop_installer = slint::Timer::default();
    #[cfg(windows)]
    {
        let weak = window.as_weak();
        let sender = _file_drop_tx;
        let attempts = Rc::new(std::cell::Cell::new(0u8));
        let reported = Rc::new(std::cell::Cell::new(false));
        drop_installer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                if reported.get() {
                    return;
                }
                let Some(w) = weak.upgrade() else { return };
                if let Err(error) = install_file_drop(w.window(), sender.clone()) {
                    attempts.set(attempts.get().saturating_add(1));
                    if attempts.get() >= 20 {
                        reported.set(true);
                        diagnostics::log("import", &format!("file drop is unavailable: {error}"));
                        w.set_message(format!("Explorer file drop is unavailable: {error}").into());
                    }
                } else {
                    diagnostics::log("import", "file drop bridge installed");
                    reported.set(true);
                }
            },
        );
    }
    #[cfg(target_os = "linux")]
    {
        let weak = window.as_weak();
        let sender = _file_drop_tx;
        let attempts = Rc::new(std::cell::Cell::new(0u8));
        let reported = Rc::new(std::cell::Cell::new(false));
        let bridge = Rc::new(RefCell::new(None::<linux_file_drop::FileDropBridge>));
        drop_installer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(50),
            move || {
                let Some(w) = weak.upgrade() else { return };
                if bridge.borrow().is_none() {
                    match install_linux_file_drop(w.window(), sender.clone()) {
                        Ok(installed) => {
                            *bridge.borrow_mut() = Some(installed);
                            reported.set(true);
                            diagnostics::log("import", "Wayland file drop bridge installed");
                        }
                        Err(error) => {
                            attempts.set(attempts.get().saturating_add(1));
                            if attempts.get() >= 20 && !reported.get() {
                                reported.set(true);
                                diagnostics::log(
                                    "import",
                                    &format!("file drop is unavailable: {error}"),
                                );
                                w.set_message(format!("File drop is unavailable: {error}").into());
                            }
                        }
                    }
                }
                let dispatch_error = {
                    let mut slot = bridge.borrow_mut();
                    slot.as_mut().and_then(|active| active.dispatch().err())
                };
                if let Some(error) = dispatch_error {
                    *bridge.borrow_mut() = None;
                    reported.set(false);
                    attempts.set(0);
                    diagnostics::log(
                        "import",
                        &format!("Wayland file drop bridge stopped: {error}"),
                    );
                }
            },
        );
    }
    let run_result = window.run();
    // Release the listener before saving window state or tearing down UI callbacks.
    // Those callbacks also hold host references, so shutdown must be explicit.
    sync.borrow_mut().take();
    run_result?;
    player.stop();
    {
        // The frame is stored as the window manager placed it, in physical
        // pixels, together with the display it was on and that display's scale.
        // A maximised or minimised window reports a rectangle that is not the
        // user's normal one, so in those states only the flag is updated and the
        // normal frame is kept for when the window is restored.
        let maximized = window.window().is_maximized();
        let minimized = window.window().is_minimized();
        let position = window.window().position();
        let size = window.window().size();
        let frame = window_plan::Rect {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        };
        let centre = (
            frame.x + frame.width as i32 / 2,
            frame.y + frame.height as i32 / 2,
        );
        let displays = monitors();
        let display = displays
            .iter()
            .find(|monitor| {
                let work = monitor.work;
                centre.0 >= work.x
                    && centre.0 < work.right()
                    && centre.1 >= work.y
                    && centre.1 < work.bottom()
            })
            .or_else(|| displays.first());
        let mut state = remembered.borrow_mut();
        state.maximized = Some(maximized);
        state.minimized = Some(minimized);
        // The display context is recorded whatever the window's state, so a
        // frame captured earlier can still be converted on the next launch. Only
        // the frame itself is withheld while maximised or minimised, because in
        // those states the window reports a rectangle that is not the user's.
        if let Some(monitor) = display {
            state.window_display = Some(monitor.device.clone());
            state.window_dpi = Some(monitor.dpi);
            state.window_work = Some((
                monitor.work.x,
                monitor.work.y,
                monitor.work.width,
                monitor.work.height,
            ));
        }
        if !maximized && !minimized {
            // The frame is what must fit on the display, so the outer rectangle
            // is what gets recorded, together with the thickness the frame adds
            // around the client area.
            match window_outer_rect("Eternal") {
                Some((x, y, outer_width, outer_height)) => {
                    let border_width = outer_width.saturating_sub(size.width);
                    let border_height = outer_height.saturating_sub(size.height);
                    state.window_border = Some((border_width as i32, border_height as i32));
                    state.window_frame = Some((x, y, outer_width, outer_height));
                }
                None => {
                    state.window_frame = Some((frame.x, frame.y, frame.width, frame.height));
                }
            }
        }
        state.save();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_bar_lava_follows_playing_track_not_view_palette() {
        let playing = [[10, 20, 30]; 8];
        let album = [[1, 2, 3]; 8];
        let artist = [[4, 5, 6]; 8];
        let playlist = [[7, 8, 9]; 8];
        let theme = [200, 100, 50];

        let selected = lava_palettes(
            1,
            false,
            false,
            theme,
            false,
            true,
            Some(playing),
            Some(album),
            Some(artist),
            Some(playlist),
        );
        assert_eq!(selected.player_bar, playing);
        assert_eq!(selected.library, Some(playing));

        let themed = lava_palettes(
            1,
            false,
            true,
            theme,
            false,
            true,
            Some(playing),
            Some(album),
            Some(artist),
            Some(playlist),
        );
        assert_eq!(themed.player_bar, playing);
        assert_eq!(themed.library, Some(lava::themed(theme, false)));

        let artists = lava_palettes(
            2,
            false,
            false,
            theme,
            false,
            true,
            Some(playing),
            Some(album),
            Some(artist),
            Some(playlist),
        );
        assert_eq!(artists.player_bar, playing);
        assert_eq!(artists.library, Some(artist));

        let playlist_view = lava_palettes(
            4,
            true,
            false,
            theme,
            false,
            true,
            Some(playing),
            Some(album),
            Some(artist),
            Some(playlist),
        );
        assert_eq!(playlist_view.player_bar, playing);
        assert_eq!(playlist_view.library, Some(playlist));

        let songs = lava_palettes(
            0,
            false,
            false,
            theme,
            false,
            true,
            Some(playing),
            Some(album),
            Some(artist),
            Some(playlist),
        );
        assert_eq!(songs.player_bar, playing);
        assert_eq!(songs.library, None);

        let idle = lava_palettes(
            1,
            false,
            false,
            theme,
            false,
            false,
            None,
            Some(album),
            Some(artist),
            Some(playlist),
        );
        assert_eq!(idle.player_bar, lava::neutral());
        assert_eq!(idle.library, Some(album));
    }

    #[test]
    fn playlist_drag_payload_round_trips_track_ids() {
        let ids = vec![TrackId(7), TrackId(42)];
        let data = playlist_drag_payload(&ids);
        assert_eq!(playlist_drag_ids(&data), ids);
    }

    #[test]
    fn relink_locations_use_the_library_url_form() {
        let path = PathBuf::from(r"C:\Example\Music\A B\song.flac");
        assert_eq!(
            relink_location(&path),
            "file://localhost/C:/Example/Music/A%20B/song.flac"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_moved_album_keeps_its_relative_layout() {
        let old_root = PathBuf::from(r"C:\Example\Music\Artist\Album");
        let old = vec![old_root.join("01.flac"), old_root.join("02.flac")];
        let common = common_parent(&old).unwrap();
        assert_eq!(common, old_root);
        let moved = PathBuf::from(r"D:\Moved\Album");
        let remapped: Vec<PathBuf> = old
            .iter()
            .map(|path| moved.join(path.strip_prefix(&common).unwrap()))
            .collect();
        assert_eq!(remapped, vec![moved.join("01.flac"), moved.join("02.flac")]);
    }

    #[test]
    fn a_folder_search_prefers_the_file_with_the_expected_size() {
        let root =
            std::env::temp_dir().join(format!("eternal-find-in-folder-{}", std::process::id()));
        let nested = root.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        let first = root.join("song.flac");
        let second = nested.join("song.flac");
        std::fs::write(&first, b"one").unwrap();
        std::fs::write(&second, b"two bytes").unwrap();
        assert_eq!(find_in_folder(&root, "song.flac", Some(9)), Some(second));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn songs_and_playlists_keep_separate_table_layouts() {
        let mut state = state::AppState::default();
        state.visible_columns = Some(vec![0, 1, 2, 4, 5]);
        state.column_widths = Some(vec![
            45.0, 28.0, 240.0, 59.0, 150.0, 125.0, 80.0, 79.0, 45.0, 150.0, 150.0, 50.0,
        ]);

        assert_eq!(
            visible_columns(&state, view::LibraryPresentation::Songs),
            vec![0, 1, 2, 4, 5]
        );
        assert_eq!(
            visible_columns(&state, view::LibraryPresentation::Playlists),
            vec![0, 1, 2, 4, 5],
            "playlists inherit the Songs layout until they are changed"
        );

        state.playlist_visible_columns = Some(vec![0, 1, 2, 3, 5, 8]);
        state.playlist_column_widths = Some(vec![
            45.0, 28.0, 300.0, 59.0, 125.0, 170.0, 80.0, 79.0, 45.0, 180.0, 120.0, 50.0,
        ]);

        assert_eq!(
            visible_columns(&state, view::LibraryPresentation::Songs),
            vec![0, 1, 2, 4, 5]
        );
        assert_eq!(
            visible_columns(&state, view::LibraryPresentation::Playlists),
            vec![0, 1, 2, 3, 5, 8]
        );
        assert_eq!(
            column_widths(&state, view::LibraryPresentation::Songs)[2],
            240.0
        );
        assert_eq!(
            column_widths(&state, view::LibraryPresentation::Playlists)[2],
            300.0
        );
        assert_eq!(
            column_widths(&state, view::LibraryPresentation::Playlists)[10],
            120.0
        );
    }

    #[test]
    fn album_panel_inserts_disc_headings_only_for_multiple_discs() {
        let mut library = eternal_core::Library::new();
        for (id, number, disc) in [(1, 1, 1), (2, 2, 1), (3, 3, 2), (4, 4, 2)] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                name: Some(format!("Track {number}")),
                album: Some("Two Discs".into()),
                album_artist: Some("Artist".into()),
                track_number: Some(number),
                disc_number: Some(disc),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        let groups = view.album_groups();
        let (tracks, height) = album_grid_tracks(&groups, 0, &view, -1, -1, 1.0);
        let headings: Vec<_> = tracks
            .iter()
            .filter(|track| track.disc_heading)
            .map(|track| track.title.as_str())
            .collect();
        assert_eq!(headings, ["Disc 1", "Disc 2"]);
        assert_eq!(tracks.iter().filter(|track| !track.disc_heading).count(), 4);
        assert!(height > 4.0 * 28.0);
    }

    #[test]
    fn player_quality_label_uses_codec_and_probed_resolution() {
        let flac = eternal_core::Track {
            path: Some(r"C:\Example\Music\track.flac".into()),
            bit_depth: Some(24),
            sample_rate_hz: Some(96_000),
            ..Default::default()
        };
        assert_eq!(quality_label(&flac), "FLAC \u{00b7} 24-bit / 96 kHz");
        let mp3 = eternal_core::Track {
            path: Some(r"C:\Example\Music\track.mp3".into()),
            bit_rate_kbps: Some(320),
            ..Default::default()
        };
        assert_eq!(quality_label(&mp3), "MP3 \u{00b7} 320 kbps");
        let high_rate = eternal_core::Track {
            path: Some(r"C:\Example\Music\track.flac".into()),
            bit_rate_kbps: Some(1753),
            ..Default::default()
        };
        assert_eq!(quality_label(&high_rate), "FLAC \u{00b7} 1.75 mbps");
        assert!(quality_label(&eternal_core::Track::default()).is_empty());
    }

    #[test]
    fn artist_case_variants_group_together_with_a_stable_display_name() {
        let mut library = eternal_core::Library::new();
        for (id, artist) in [(1, "MEOVV"), (2, "Meovv"), (3, "Other")] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                artist: Some(artist.into()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        let groups = artist_groups(&view);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].title, "MEOVV");
        assert_eq!(groups[0].rows, vec![0, 1]);
    }

    #[test]
    fn artist_search_matches_accented_spellings() {
        let mut library = eternal_core::Library::new();
        library.add_track(eternal_core::Track {
            track_id: TrackId(1),
            name: Some("Track".into()),
            artist: Some("\u{00c2}me".into()),
            album: Some("Album".into()),
            ..Default::default()
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.artist_query = "Ame".into();
        let groups = artist_groups(&view);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].title, "\u{00c2}me");
    }

    #[test]
    fn artist_albums_reuse_library_album_identity_and_omit_unfiled_songs() {
        let mut library = eternal_core::Library::new();
        for (id, artist, album_artist, album) in [
            (1, "Artist A", "Artist A", Some("Same Title")),
            (2, "Artist A", "Artist A", Some("Same Title")),
            (3, "Artist A", "Artist B", Some("Same Title")),
            (4, "Artist B", "Artist B", Some("Different Album")),
            (5, "Artist A", "Artist A", None),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                artist: Some(artist.into()),
                album_artist: Some(album_artist.into()),
                album: album.map(str::to_owned),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = view::LibraryPresentation::Artists;
        view.rebuild();
        let groups = artist_groups(&view);
        let artist = groups
            .iter()
            .find(|group| group.title == "Artist A")
            .unwrap();
        let albums = artist_album_entries(artist, &view);
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].title, "Same Title");
        assert_eq!(albums[0].subtitle, "Artist A \u{00b7} 2 tracks");
        let collaborations = artist_collaboration_rows(artist, &view);
        assert_eq!(collaborations.len(), 1);
        assert!(artist_appears_rows(artist, &view).is_empty());
        let appears_track = view
            .track_at(collaborations[0] as i32)
            .and_then(|id| view.library.track(id))
            .expect("collaboration track");
        assert_eq!(appears_track.album_artist.as_deref(), Some("Artist B"));
    }

    #[test]
    fn artist_co_credit_on_another_owners_album_is_an_appearance_not_an_owned_album() {
        let mut library = eternal_core::Library::new();
        for (id, title, artist, album_artist, album) in [
            (1, "Own Song", "Dua Lipa", "Dua Lipa", "Dua Lipa"),
            (2, "Handlebars", "JENNIE;Dua Lipa", "JENNIE", "Ruby"),
            (3, "Ruby Track", "JENNIE", "JENNIE", "Ruby"),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                name: Some(title.into()),
                artist: Some(artist.into()),
                album_artist: Some(album_artist.into()),
                album: Some(album.into()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = view::LibraryPresentation::Artists;
        view.rebuild();
        let groups = artist_groups(&view);
        let dua = groups
            .iter()
            .find(|group| group.title == "Dua Lipa")
            .expect("Dua Lipa group");
        let albums = artist_album_entries(dua, &view);
        assert_eq!(
            albums
                .iter()
                .map(|album| album.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Dua Lipa"]
        );
        let collaborations = artist_collaboration_rows(dua, &view);
        assert_eq!(collaborations.len(), 1);
        assert!(artist_appears_rows(dua, &view).is_empty());
        let track = view
            .track_at(collaborations[0] as i32)
            .and_then(|id| view.library.track(id))
            .expect("collaboration track");
        assert_eq!(track.name.as_deref(), Some("Handlebars"));
        assert_eq!(track.album.as_deref(), Some("Ruby"));
    }

    #[test]
    fn joint_comma_album_artist_is_owned_by_every_equal_collaborator() {
        let mut library = eternal_core::Library::new();
        library.add_track(eternal_core::Track {
            track_id: TrackId(1),
            name: Some("ICONIC BY MISTAKE".into()),
            artist: Some("LE SSERAFIM;ILLit;KATSEYE".into()),
            album_artist: Some("LE SSERAFIM, ILLit, KATSEYE".into()),
            album: Some("ICONIC BY MISTAKE".into()),
            ..Default::default()
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = view::LibraryPresentation::Artists;
        view.rebuild();
        let groups = artist_groups(&view);
        for name in ["LE SSERAFIM", "ILLit", "KATSEYE"] {
            let group = groups
                .iter()
                .find(|group| group.title == name)
                .unwrap_or_else(|| panic!("missing artist group {name}"));
            assert_eq!(
                artist_album_entries(group, &view)
                    .iter()
                    .map(|album| album.title.as_str())
                    .collect::<Vec<_>>(),
                vec!["ICONIC BY MISTAKE"]
            );
            assert!(artist_collaboration_rows(group, &view).is_empty());
            assert!(artist_appears_rows(group, &view).is_empty());
        }
    }

    #[test]
    fn featured_guest_on_another_owners_album_appears_on_but_is_not_a_collaboration() {
        let mut library = eternal_core::Library::new();
        library.add_track(eternal_core::Track {
            track_id: TrackId(1),
            name: Some("Handlebars".into()),
            artist: Some("JENNIE;feat. Dua Lipa".into()),
            album_artist: Some("JENNIE".into()),
            album: Some("Ruby".into()),
            ..Default::default()
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.artist_all_credits = true;
        view.presentation = view::LibraryPresentation::Artists;
        view.rebuild();
        let groups = artist_groups(&view);
        let dua = groups
            .iter()
            .find(|group| group.title == "Dua Lipa")
            .expect("Dua Lipa featured group");
        assert!(artist_collaboration_rows(dua, &view).is_empty());
        assert_eq!(artist_appears_rows(dua, &view).len(), 1);
    }

    #[test]
    fn artist_albums_are_listed_by_release_year() {
        let mut library = eternal_core::Library::new();
        for (id, album, year) in [
            (1, "Later Title", Some(2024)),
            (2, "Earlier Title", Some(2019)),
            (3, "Unknown Year", None),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                artist: Some("Artist A".into()),
                album_artist: Some("Artist A".into()),
                album: Some(album.into()),
                year,
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = view::LibraryPresentation::Artists;
        view.rebuild();
        let groups = artist_groups(&view);
        let artist = groups
            .iter()
            .find(|group| group.title == "Artist A")
            .unwrap();
        let albums = artist_album_entries(artist, &view);
        assert_eq!(
            albums
                .iter()
                .map(|album| album.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Earlier Title", "Later Title", "Unknown Year"],
        );
        assert_eq!(albums[0].subtitle, "Artist A (2019) \u{00b7} 1 track");
    }

    #[test]
    fn artist_album_cards_use_resolved_embedded_cover_thumbnail() {
        let mut library = eternal_core::Library::new();
        library.add_track(eternal_core::Track {
            track_id: TrackId(1),
            artist: Some("Artist A".into()),
            album_artist: Some("Artist A".into()),
            album: Some("Embedded Cover".into()),
            ..Default::default()
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = view::LibraryPresentation::Artists;
        view.rebuild();
        let cover =
            std::env::temp_dir().join(format!("eternal-artist-cover-{}.png", std::process::id()));
        let image = image::RgbImage::from_fn(64, 64, |x, y| {
            image::Rgb([(x * 4) as u8, (y * 4) as u8, 120])
        });
        image.save(&cover).unwrap();
        view.album_cover_paths
            .insert(TrackId(1), Some(cover.clone()));
        let groups = artist_groups(&view);
        let artist = groups
            .iter()
            .find(|group| group.title == "Artist A")
            .unwrap();
        let albums = artist_album_entries(artist, &view);
        assert_eq!(albums.len(), 1);
        assert!(albums[0].has_cover);
        let _ = std::fs::remove_file(&cover);
    }

    #[test]
    fn artist_lightbox_uses_the_source_portrait_not_the_card_derivative() {
        let portrait = std::env::temp_dir().join(format!(
            "eternal-artist-portrait-full-{}.png",
            std::process::id()
        ));
        let image = image::RgbImage::from_fn(700, 700, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 120])
        });
        image.save(&portrait).unwrap();
        let card = artist_portrait_image(&portrait);
        let lightbox = artist_portrait_full_image(&portrait);
        assert!(card.size().width <= 512);
        assert!(lightbox.size().width >= 700);
        let _ = std::fs::remove_file(&portrait);
    }

    #[test]
    fn artist_index_separates_primary_and_featured_credits() {
        let mut library = eternal_core::Library::default();
        library.add_track(eternal_core::Track {
            track_id: TrackId(1),
            name: Some("Collaboration".into()),
            artist: Some("Artist A feat. Artist B".into()),
            album: Some("Record".into()),
            ..Default::default()
        });
        library.add_track(eternal_core::Track {
            track_id: TrackId(2),
            name: Some("Featured only".into()),
            artist: Some("Artist C feat. Artist B".into()),
            album: Some("Record".into()),
            ..Default::default()
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = view::LibraryPresentation::Artists;
        view.rebuild();
        let groups = artist_groups(&view);
        assert!(groups.iter().any(|group| group.title == "Artist A"));
        assert!(groups.iter().any(|group| group.title == "Artist C"));
        assert!(groups.iter().all(|group| group.title != "Artist B"));
        let primary = groups
            .iter()
            .find(|group| group.title == "Artist A")
            .unwrap();
        assert_eq!(primary.rows.len(), 1);

        view.artist_all_credits = true;
        let all = artist_groups(&view);
        let featured = all
            .iter()
            .find(|group| group.title == "Artist B")
            .expect("featured-only artist is available in All credits");
        assert_eq!(featured.rows.len(), 2);
        assert_eq!(featured.featured_rows.len(), 2);
    }

    #[test]
    fn album_cover_requests_follow_scroll_and_inline_expansion() {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        use slint::platform::{Platform, PlatformError, WindowAdapter};

        struct Offscreen(Rc<MinimalSoftwareWindow>);
        impl Platform for Offscreen {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
                Ok(self.0.clone())
            }
        }

        let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Offscreen(surface.clone()))).unwrap();
        let window = AppWindow::new().unwrap();
        let requested = || (window.get_album_cover_start(), window.get_album_cover_end());
        window
            .window()
            .set_size(slint::PhysicalSize::new(1180, 760));
        window.set_library_view(1);
        let album_titles = [
            "After the Rain",
            "A Very Long Album Title That Wraps onto a Second Line",
            "青い空",
            "Night Drive",
        ];
        let swatches = [(43, 124, 133), (185, 95, 74), (95, 94, 168)];
        let items = (0..120)
            .map(|index| {
                let swatch = swatches[index % swatches.len()];
                let mut pixels = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(4, 4);
                pixels
                    .make_mut_slice()
                    .fill(slint::Rgb8Pixel::new(swatch.0, swatch.1, swatch.2));
                AlbumGridItem {
                    title: album_titles[index % album_titles.len()].into(),
                    artist: "Sample Artist".into(),
                    cover: slint::Image::from_rgb8(pixels),
                    has_cover: index % 4 != 3,
                    has_accent: index % 4 != 3,
                    cover_accent: slint::Color::from_rgb_u8(
                        (swatch.0 as u16 + 255).div_ceil(2) as u8,
                        (swatch.1 as u16 + 255).div_ceil(2) as u8,
                        (swatch.2 as u16 + 255).div_ceil(2) as u8,
                    ),
                    track_count: 100,
                    playing: index == 2,
                    selected: false,
                }
            })
            .collect::<Vec<_>>();
        window.set_album_grid_total_items(120);
        window.set_album_grid_window_start(0);
        window.set_album_grid_selected_has_cover(true);
        window.set_album_grid_selected_cover(items[0].cover.clone());
        window.set_album_grid_selected_has_accent(true);
        window.set_album_grid_selected_cover_accent(items[0].cover_accent);
        window.set_album_grid_selected_track_count(items[0].track_count);
        window.set_album_grid_items(Rc::new(VecModel::from(items)).into());
        window.show().unwrap();
        let output = std::env::var_os("ETERNAL_ALBUM_LAYOUT_EVIDENCE").map(PathBuf::from);
        if output.is_some() {
            apply_theme(&window, "eternal-dark");
            window.set_reduce_motion(true);
            window.set_view_title("Albums".into());
            window.set_summary("120 albums".into());
        }
        let render = |width: u32, height: u32, name: &str| {
            let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
            slint::platform::update_timers_and_animations();
            surface.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width as usize);
            });
            slint::platform::update_timers_and_animations();
            if let Some(directory) = &output {
                let rgb = pixels
                    .iter()
                    .flat_map(|pixel| [pixel.r, pixel.g, pixel.b])
                    .collect::<Vec<_>>();
                image::save_buffer(
                    directory.join(name),
                    &rgb,
                    width,
                    height,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
        };

        render(1180, 760, "albums-standard.png");
        let (start, end) = requested();
        assert_eq!(start, 0);
        assert!(end > 0 && end < 120, "initial request was {start}..{end}");

        window.set_album_grid_scroll_y(-1000.0);
        render(1180, 760, "albums-scrolled.png");
        let (scrolled, end) = requested();
        assert!(
            scrolled > 0 && end > scrolled && end <= 120,
            "scrolled request was {scrolled}..{end}"
        );

        window.set_album_grid_title("After the Rain".into());
        window.set_album_grid_artist("Sample Artist".into());
        let tracks = (1..=100)
            .map(|number| AlbumGridTrack {
                library_row: number - 1,
                number: number.to_string().into(),
                title: format!("Sample track {number}").into(),
                duration: "3:25".into(),
                rating: number % 6,
                selected: number == 2,
                playing: number == 3,
                track_index: number - 1,
                disc_heading: false,
                y: ((number - 1) as f32) * 28.0,
                height: 28.0,
            })
            .collect::<Vec<_>>();
        window.set_album_grid_tracks_height(2800.0);
        window.set_album_grid_tracks(Rc::new(VecModel::from(tracks)).into());
        window.set_album_grid_expanded(true);
        render(1180, 760, "albums-inside-long-tracklist.png");
        let (during_fold, end) = requested();
        assert!(
            during_fold < scrolled && end > during_fold,
            "fold request was {during_fold}..{end}"
        );

        let selected = Rc::new(std::cell::Cell::new(-1));
        let row = selected.clone();
        window.on_selection_requested(move |index, _, _, _| row.set(index));
        let played = Rc::new(std::cell::Cell::new(false));
        let started = played.clone();
        window.on_album_grid_track_activated(move |_| started.set(true));
        let position = slint::LogicalPosition::new(320.0, 216.0);
        use slint::platform::{PointerEventButton, WindowEvent};
        window.window().dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window
            .window()
            .dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
        assert!(selected.get() >= 0, "single click should select a track");
        assert!(!played.get(), "single click started playback");

        if output.is_some() {
            window.set_album_grid_scroll_y(-110.0);
            render(1180, 760, "albums-expanded-dark.png");
            window.set_album_grid_scroll_y(-150.0);
            window.window().set_size(slint::PhysicalSize::new(700, 600));
            render(700, 600, "albums-narrow-dark.png");

            window.set_library_view(2);
            window.set_view_title("Artists".into());
            window.set_summary("4 artists".into());
            window.set_group_browser_title("Sample Artist".into());
            window.set_group_browser_subtitle("25 songs".into());
            window.set_group_browser_profile_visible(true);
            let groups = ["Sample Artist", "Afternoon Club", "North Arcade", "青い空"]
                .into_iter()
                .map(|name| GroupEntry {
                    title: name.into(),
                    subtitle: "25 songs".into(),
                    ..Default::default()
                })
                .collect::<Vec<_>>();
            window.set_group_browser_groups(Rc::new(VecModel::from(groups)).into());
            let albums = album_titles
                .into_iter()
                .map(|title| GroupAlbum {
                    title: title.into(),
                    subtitle: "Sample Artist \u{00b7} 10 tracks".into(),
                    library_row: 0,
                    cover: slint::Image::default(),
                    has_cover: false,
                })
                .collect::<Vec<_>>();
            window.set_group_browser_albums(Rc::new(VecModel::from(albums)).into());
            render(700, 600, "artist-albums-narrow-dark.png");
            window
                .window()
                .set_size(slint::PhysicalSize::new(1180, 760));
            render(1180, 760, "artist-albums-standard-dark.png");
            window.set_has_now_playing(true);
            window.set_can_play(true);
            window.set_now_playing("A long track title for the desktop player audit".into());
            window.set_now_artist("Sample artist and featured guest".into());
            window.set_now_album("Sample album (2026)".into());
            window.set_now_time("12:34 | 48:20".into());
            window.set_now_remaining_time("12:34 | -35:46".into());
            window.set_duration(2900.0);
            window.set_position(754.0);
            let mut cover = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(16, 16);
            cover
                .make_mut_slice()
                .fill(slint::Rgb8Pixel::new(185, 95, 74));
            window.set_artwork(slint::Image::from_rgb8(cover));
            window.set_transport_artwork_accent(true);
            window.set_transport_artwork_color(slint::Color::from_rgb_u8(225, 167, 156));
            window.set_transport_artwork_ink(slint::Color::from_rgb_u8(0, 0, 0));
            window.set_playing(true);
            render(1180, 760, "player-standard-dark.png");
            window.set_playing(false);
            render(1180, 760, "player-paused-dark.png");
            window.set_playing(true);
            window.window().set_size(slint::PhysicalSize::new(700, 600));
            render(700, 600, "player-narrow-dark.png");
        }

        // Switching the expanded album must update the panel's own cover and
        // palette, not only its title and track rows.
        let mut library = eternal_core::Library::default();
        for (id, album) in [(TrackId(1), "Alpha"), (TrackId(2), "Beta")] {
            library.add_track(eternal_core::Track {
                track_id: id,
                name: Some(format!("{album} track")),
                artist: Some("Sample Artist".into()),
                album: Some(album.into()),
                artwork_count: Some(1),
                ..Default::default()
            });
        }
        let covers: Vec<_> = [("eternal-panel-a", 64u32), ("eternal-panel-b", 96u32)]
            .into_iter()
            .map(|(name, edge)| {
                let path = std::env::temp_dir().join(format!("{name}-{}.png", std::process::id()));
                let image =
                    image::RgbImage::from_fn(edge, edge, |x, y| image::Rgb([x as u8, y as u8, 80]));
                image.save(&path).unwrap();
                path
            })
            .collect();
        let accents = [
            artwork_palette::ArtworkAccent {
                accent: (10, 20, 30),
                ink: (255, 255, 255),
                palette: [[10, 20, 30]; 8],
            },
            artwork_palette::ArtworkAccent {
                accent: (200, 100, 50),
                ink: (0, 0, 0),
                palette: [[200, 100, 50]; 8],
            },
        ];
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = view::LibraryPresentation::Albums;
        view.rebuild();
        for ((id, path), accent) in [TrackId(1), TrackId(2)]
            .into_iter()
            .zip(covers.iter())
            .zip(accents)
        {
            view.album_cover_paths.insert(id, Some(path.clone()));
            view.album_cover_accents.insert(id, accent);
        }
        view.album_grid_index = 0;
        refresh_album_grid_panel(&window, &view);
        let first_cover = window.get_album_grid_selected_cover();
        assert_eq!(
            window.get_album_grid_selected_cover_accent(),
            slint::Color::from_rgb_u8(10, 20, 30)
        );
        view.album_grid_index = 1;
        refresh_album_grid_panel(&window, &view);
        assert_eq!(window.get_album_grid_title(), "Beta");
        assert_eq!(
            window.get_album_grid_selected_cover_accent(),
            slint::Color::from_rgb_u8(200, 100, 50)
        );
        assert!(window.get_album_grid_selected_has_cover());
        assert_ne!(window.get_album_grid_selected_cover(), first_cover);
        assert_eq!(window.get_album_grid_selected_track_count(), 1);
        for path in covers {
            let _ = std::fs::remove_file(path);
        }
    }

    fn status(current: Option<TrackId>, completed: u64) -> PlayerStatus {
        PlayerStatus {
            state: PlayState::Playing,
            current_track: current,
            completed_plays: completed,
            ..PlayerStatus::default()
        }
    }

    #[test]
    fn a_track_that_starts_is_not_a_finished_play() {
        // The original writes the play date and the play count when a track
        // reaches its end, so starting one is not a play.
        let mut watcher = PlayWatcher::default();
        let events = watcher.observe(&status(Some(TrackId(7)), 0));
        assert_eq!(events.finished, None);
    }

    #[test]
    fn a_track_that_ends_is_a_finished_play() {
        let mut watcher = PlayWatcher::default();
        watcher.observe(&status(Some(TrackId(7)), 0));
        // The player moved on to the next track in the same breath.
        let events = watcher.observe(&status(Some(TrackId(8)), 1));
        assert_eq!(
            events.finished,
            Some(TrackId(7)),
            "the track that reached its end is the one that was playing"
        );
    }

    #[test]
    fn a_finished_play_is_reported_once() {
        let mut watcher = PlayWatcher::default();
        watcher.observe(&status(Some(TrackId(7)), 0));
        assert_eq!(
            watcher.observe(&status(Some(TrackId(8)), 1)).finished,
            Some(TrackId(7))
        );
        assert_eq!(
            watcher.observe(&status(Some(TrackId(8)), 1)).finished,
            None,
            "the same completed play is not reported again"
        );
    }

    #[test]
    fn a_track_that_ends_while_it_is_the_only_one_is_reported() {
        let mut watcher = PlayWatcher::default();
        watcher.observe(&status(Some(TrackId(7)), 0));
        let events = watcher.observe(&status(None, 1));
        assert_eq!(events.finished, Some(TrackId(7)));
    }

    fn left_early(current: Option<TrackId>, left: u64, track: TrackId, at: f64) -> PlayerStatus {
        PlayerStatus {
            state: PlayState::Playing,
            current_track: current,
            left_early: left,
            last_left_early: Some(eternal_core::playback::LeftEarly {
                track,
                at_seconds: at,
            }),
            ..PlayerStatus::default()
        }
    }

    #[test]
    fn a_track_left_inside_its_first_seconds_is_a_skip() {
        // The original stamps a skip date and moves the skip count when a track
        // is advanced past inside its first seconds.
        let mut watcher = PlayWatcher::default();
        watcher.observe(&status(Some(TrackId(7)), 0));
        let events = watcher.observe(&left_early(Some(TrackId(8)), 1, TrackId(7), 5.0));
        assert_eq!(events.skipped, Some(TrackId(7)));
        assert_eq!(events.finished, None, "a skip is not a completed play");
    }

    #[test]
    fn a_track_left_after_its_first_seconds_writes_nothing() {
        // An advance after the window, but before the track's end, is the third
        // case: the original wrote neither a skip nor a play.
        let mut watcher = PlayWatcher::default();
        watcher.observe(&status(Some(TrackId(7)), 0));
        let events = watcher.observe(&left_early(
            Some(TrackId(8)),
            1,
            TrackId(7),
            eternal_core::playback::SKIP_WINDOW_SECONDS,
        ));
        assert_eq!(
            events.skipped, None,
            "an advance at the boundary is not a skip"
        );
    }

    #[test]
    fn a_skip_is_reported_once() {
        let mut watcher = PlayWatcher::default();
        watcher.observe(&status(Some(TrackId(7)), 0));
        assert_eq!(
            watcher
                .observe(&left_early(Some(TrackId(8)), 1, TrackId(7), 4.0))
                .skipped,
            Some(TrackId(7))
        );
        assert_eq!(
            watcher
                .observe(&left_early(Some(TrackId(8)), 1, TrackId(7), 4.0))
                .skipped,
            None,
            "the same leave is not reported again"
        );
    }

    /// Three tracks whose times sort one way as text and another as durations.
    fn disc_page_rows() -> Vec<Vec<String>> {
        ["10:05", "9:20", "2:00"]
            .iter()
            .enumerate()
            .map(|(index, time)| {
                vec![
                    (index + 1).to_string(),
                    String::new(),
                    format!("Track {:02}", index + 1),
                    (*time).to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]
            })
            .collect()
    }

    #[test]
    fn the_cd_time_column_sorts_as_a_duration_and_not_as_text() {
        let mut cells = disc_page_rows();
        sort_disc_cells(&mut cells, 3, true);
        let order: Vec<&str> = cells.iter().map(|row| row[3].as_str()).collect();
        assert_eq!(order, vec!["2:00", "9:20", "10:05"]);
    }

    #[test]
    fn a_second_click_on_the_same_cd_column_reverses_it() {
        let mut cells = disc_page_rows();
        sort_disc_cells(&mut cells, 3, false);
        let order: Vec<&str> = cells.iter().map(|row| row[3].as_str()).collect();
        assert_eq!(order, vec!["10:05", "9:20", "2:00"]);
    }

    #[test]
    fn the_cd_name_column_ignores_case() {
        let mut cells = vec![
            vec![String::new(), String::new(), "banana".to_owned()],
            vec![String::new(), String::new(), "Apple".to_owned()],
        ];
        sort_disc_cells(&mut cells, 2, true);
        assert_eq!(cells[0][2], "Apple");
        assert_eq!(cells[1][2], "banana");
    }

    #[test]
    fn a_cd_time_that_is_not_one_sorts_without_panicking() {
        let mut cells = vec![
            vec![
                String::new(),
                String::new(),
                String::new(),
                "not a time".to_owned(),
            ],
            vec![
                String::new(),
                String::new(),
                String::new(),
                "1:00".to_owned(),
            ],
        ];
        sort_disc_cells(&mut cells, 3, true);
        assert_eq!(cells.len(), 2);
    }

    #[test]
    fn header_menu_offers_column_visibility_and_reordering() {
        let entries = column_context_entries(4, &[0, 1, 2, 3, 4, 5], 4, true);
        assert!(entries
            .iter()
            .any(|entry| entry.id.as_str() == "columns" && entry.submenu));
        assert!(entries
            .iter()
            .any(|entry| entry.id.as_str() == "header-move-left-4"));
        assert!(entries
            .iter()
            .any(|entry| entry.id.as_str() == "header-move-right-4"));
    }
}
