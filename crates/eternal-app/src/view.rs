use eternal_core::artist_credits::ArtistCredits;
use eternal_core::{Library, Membership, PlaylistId, QueueItem, TrackId};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// A display-preserving sort key for names containing accented Latin letters
/// or stylized Latin symbols. The visible text keeps its original spelling;
/// only comparison folds accents to their base letter, so `Âme` sorts as
/// `ame`, and folds the stylized S in names such as `$ana` to `sana`.
pub(crate) fn search_text(value: &str) -> String {
    sort_text(value)
}

fn sort_text(value: &str) -> String {
    let normalized: String = value.nfkc().collect();
    let lowered = normalized.to_lowercase();
    let mut folded = String::with_capacity(value.len());
    for character in lowered.nfd() {
        if is_combining_mark(character) {
            continue;
        }
        match character {
            '\u{0640}' => {}
            '\u{0622}' | '\u{0623}' | '\u{0625}' | '\u{0671}' => folded.push('\u{0627}'),
            '\u{0649}' => folded.push('\u{064a}'),
            '\u{0629}' => folded.push('\u{0647}'),
            'ß' => folded.push_str("ss"),
            'æ' => folded.push_str("ae"),
            'œ' => folded.push_str("oe"),
            'ø' => folded.push('o'),
            'ł' => folded.push('l'),
            'đ' | 'ð' => folded.push('d'),
            'þ' => folded.push_str("th"),
            '$' => folded.push('s'),
            _ => folded.push(character),
        }
    }
    folded
}

/// A column the table can be sorted by. Index 0 is the play status column, which
/// is not sortable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Time,
    Artist,
    Album,
    Genre,
    Rating,
    Plays,
    AlbumArtist,
    Composer,
    Year,
    Codec,
    Format,
    Bitrate,
    SampleRate,
    BitDepth,
    Channels,
    Size,
    DateAdded,
    DateModified,
    TrackNumber,
    DiscNumber,
    Grouping,
    Comments,
    Compilation,
    SkipCount,
    LastSkipped,
    LastPlayed,
    AlbumRating,
    Location,
}

impl SortColumn {
    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            // Column 0 is the track number and column 1 the checked mark,
            // neither of which is a sort key.
            2 => Some(Self::Name),
            3 => Some(Self::Time),
            4 => Some(Self::Artist),
            5 => Some(Self::Album),
            6 => Some(Self::Genre),
            7 => Some(Self::Rating),
            8 => Some(Self::Plays),
            9 => Some(Self::AlbumArtist),
            10 => Some(Self::Composer),
            11 => Some(Self::Year),
            12 => Some(Self::Codec),
            13 => Some(Self::Format),
            14 => Some(Self::Bitrate),
            15 => Some(Self::SampleRate),
            16 => Some(Self::BitDepth),
            17 => Some(Self::Channels),
            18 => Some(Self::Size),
            19 => Some(Self::DateAdded),
            20 => Some(Self::DateModified),
            21 => Some(Self::TrackNumber),
            22 => Some(Self::DiscNumber),
            23 => Some(Self::Grouping),
            24 => Some(Self::Comments),
            25 => Some(Self::Compilation),
            26 => Some(Self::SkipCount),
            27 => Some(Self::LastSkipped),
            28 => Some(Self::LastPlayed),
            29 => Some(Self::AlbumRating),
            30 => Some(Self::Location),
            _ => None,
        }
    }

    /// Whether the track has a value for this column. A missing value sorts last
    /// in both directions, so an empty genre never leads the list.
    fn present(self, track: &eternal_core::Track) -> bool {
        match self {
            Self::Name => track.sort_name.is_some() || track.name.is_some(),
            Self::Time => track.duration_ms.is_some(),
            Self::Artist => track.sort_artist.is_some() || track.artist.is_some(),
            Self::Album => track.sort_album.is_some() || track.album.is_some(),
            Self::Genre => track.genre.is_some(),
            Self::Rating => track.rating.is_some(),
            Self::Plays => track.play_count.is_some(),
            Self::AlbumArtist => track.sort_album_artist.is_some() || track.album_artist.is_some(),
            Self::Composer => track.sort_composer.is_some() || track.composer.is_some(),
            Self::Year => track.year.is_some() || track.release_date.is_some(),
            Self::Codec => track.kind.is_some(),
            Self::Format => track.path.is_some(),
            Self::Bitrate => track.bit_rate_kbps.is_some(),
            Self::SampleRate => track.sample_rate_hz.is_some(),
            Self::BitDepth => track.bit_depth.is_some(),
            Self::Channels => track.channels.is_some(),
            Self::Size => track.size_bytes.is_some(),
            Self::DateAdded => track.date_added.is_some(),
            Self::DateModified => track.date_modified.is_some(),
            Self::TrackNumber => track.track_number.is_some(),
            Self::DiscNumber => track.disc_number.is_some(),
            Self::Grouping => track.grouping.is_some(),
            Self::Comments => track.comment.is_some(),
            Self::Compilation => track.media.compilation.is_some(),
            Self::SkipCount => track.skip_count.is_some(),
            Self::LastSkipped => track.skip_date_utc.is_some(),
            Self::LastPlayed => track.play_date_utc.is_some(),
            Self::AlbumRating => track.album_rating.is_some(),
            Self::Location => track.path.is_some(),
        }
    }

    /// Compare two tracks that both have a value for this column.
    ///
    /// Text uses the original's own sort fields when the library carries them
    /// (`Sort Name`, `Sort Artist`, `Sort Album`), which the legacy library format sorts by,
    /// and falls back to the displayed value. A missing value sorts after every
    /// present one, ascending or descending, so an empty genre never leads the
    /// list.
    fn compare(self, a: &eternal_core::Track, b: &eternal_core::Track) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let text =
            |primary: Option<&str>, fallback: Option<&str>| primary.or(fallback).map(sort_text);
        let texts = |left: Option<String>, right: Option<String>| match (left, right) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        let numbers = |left: Option<u32>, right: Option<u32>| match (left, right) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        let signed_numbers = |left: Option<i32>, right: Option<i32>| match (left, right) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        let numbers64 = |left: Option<u64>, right: Option<u64>| match (left, right) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        match self {
            Self::Name => texts(
                text(a.sort_name.as_deref(), a.name.as_deref()),
                text(b.sort_name.as_deref(), b.name.as_deref()),
            ),
            Self::Time => numbers(
                a.duration_ms.map(|ms| (ms / 1000) as u32),
                b.duration_ms.map(|ms| (ms / 1000) as u32),
            ),
            Self::Artist => texts(
                text(a.sort_artist.as_deref(), a.artist.as_deref()),
                text(b.sort_artist.as_deref(), b.artist.as_deref()),
            ),
            Self::Album => texts(
                text(a.sort_album.as_deref(), a.album.as_deref()),
                text(b.sort_album.as_deref(), b.album.as_deref()),
            ),
            Self::Genre => texts(
                text(None, a.genre.as_deref()),
                text(None, b.genre.as_deref()),
            ),
            Self::Rating => numbers(a.rating.map(u32::from), b.rating.map(u32::from)),
            Self::Plays => numbers(a.play_count, b.play_count),
            Self::AlbumArtist => texts(
                text(a.sort_album_artist.as_deref(), a.album_artist.as_deref()),
                text(b.sort_album_artist.as_deref(), b.album_artist.as_deref()),
            ),
            Self::Composer => texts(
                text(a.sort_composer.as_deref(), a.composer.as_deref()),
                text(b.sort_composer.as_deref(), b.composer.as_deref()),
            ),
            Self::Year => {
                let release_key = |track: &eternal_core::Track| {
                    let year = track
                        .release_date
                        .as_deref()
                        .and_then(|date| date.get(0..4))
                        .and_then(|value| value.parse::<i32>().ok())
                        .or(track.year);
                    (year, track.release_date.clone().unwrap_or_default())
                };
                let (left_year, left_date) = release_key(a);
                let (right_year, right_date) = release_key(b);
                signed_numbers(left_year, right_year).then_with(|| left_date.cmp(&right_date))
            }
            Self::Codec => texts(text(None, a.kind.as_deref()), text(None, b.kind.as_deref())),
            Self::Format => texts(
                text(None, path_extension(a.path.as_deref())),
                text(None, path_extension(b.path.as_deref())),
            ),
            Self::Bitrate => numbers(a.bit_rate_kbps, b.bit_rate_kbps),
            Self::SampleRate => numbers(a.sample_rate_hz, b.sample_rate_hz),
            Self::BitDepth => numbers(a.bit_depth.map(u32::from), b.bit_depth.map(u32::from)),
            Self::Channels => numbers(a.channels.map(u32::from), b.channels.map(u32::from)),
            Self::Size => numbers64(a.size_bytes, b.size_bytes),
            Self::DateAdded => texts(a.date_added.clone(), b.date_added.clone()),
            Self::DateModified => texts(a.date_modified.clone(), b.date_modified.clone()),
            Self::TrackNumber => numbers(a.track_number, b.track_number),
            Self::DiscNumber => numbers(a.disc_number, b.disc_number),
            Self::Grouping => texts(
                text(None, a.grouping.as_deref()),
                text(None, b.grouping.as_deref()),
            ),
            Self::Comments => texts(
                text(None, a.comment.as_deref()),
                text(None, b.comment.as_deref()),
            ),
            Self::Compilation => numbers(
                a.media.compilation.map(u32::from),
                b.media.compilation.map(u32::from),
            ),
            Self::SkipCount => numbers(a.skip_count, b.skip_count),
            Self::LastSkipped => texts(a.skip_date_utc.clone(), b.skip_date_utc.clone()),
            Self::LastPlayed => texts(a.play_date_utc.clone(), b.play_date_utc.clone()),
            Self::AlbumRating => {
                numbers(a.album_rating.map(u32::from), b.album_rating.map(u32::from))
            }
            Self::Location => texts(a.path.clone(), b.path.clone()),
        }
    }
}

fn path_extension(path: Option<&str>) -> Option<&str> {
    let path = path?;
    let extension = std::path::Path::new(path).extension()?.to_str()?;
    Some(extension)
}

/// The implemented library presentations. Albums is a grouped, playable
/// library view; Artists and Genres remain disabled until their own models and
/// navigation are implemented.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LibraryPresentation {
    Songs,
    Albums,
    Artists,
    Genres,
    #[default]
    Playlists,
}

impl LibraryPresentation {
    pub fn from_saved(value: Option<&str>) -> Self {
        match value {
            Some("songs") => Self::Songs,
            Some("albums") => Self::Albums,
            Some("artists") => Self::Artists,
            Some("genres") => Self::Genres,
            _ => Self::Playlists,
        }
    }

    pub fn saved(self) -> &'static str {
        match self {
            Self::Songs => "songs",
            Self::Albums => "albums",
            Self::Artists => "artists",
            Self::Genres => "genres",
            Self::Playlists => "playlists",
        }
    }

    pub fn tab_index(self) -> i32 {
        match self {
            Self::Songs => 0,
            Self::Albums => 1,
            Self::Artists => 2,
            Self::Genres => 3,
            Self::Playlists => 4,
        }
    }

    pub fn from_tab(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Songs),
            1 => Some(Self::Albums),
            2 => Some(Self::Artists),
            3 => Some(Self::Genres),
            4 => Some(Self::Playlists),
            _ => None,
        }
    }
}

/// Session-only table context. Rows are occurrence indices, not track IDs,
/// so selecting the second copy of a repeated track stays unambiguous.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TablePosition {
    pub row: i32,
    pub scroll: f32,
}

impl Default for TablePosition {
    fn default() -> Self {
        Self {
            row: -1,
            scroll: 0.0,
        }
    }
}

struct SavedTablePosition {
    source: Option<PlaylistId>,
    rows: Vec<TrackId>,
    position: TablePosition,
}

/// One album occurrence in the visible rows.
///
/// The key is metadata identity, not a native album record. Cover Flow and the
/// album queue both use this same grouping so their order and membership cannot
/// drift apart.
/// The Artists column groups flagged compilation tracks under this value when
/// the Group Compilations option is enabled.
const BROWSER_COMPILATIONS: &str = "Compilations";

/// One selectable value in the Songs column browser. `value` is the normalized
/// metadata key; an empty value is the All row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserChoice {
    pub value: String,
    pub label: String,
    pub count: usize,
}

/// Cached artist information for the desktop grouped browser. The host owns
/// provider limits and credentials; this is only the last answer already
/// obtained for display.
#[derive(Debug, Clone, Default)]
pub struct ArtistProfileInfo {
    pub bio: String,
    pub tags: Vec<String>,
    pub similar: Vec<String>,
    pub status: String,
}

/// Album-level rating profile shared by desktop and paired clients. An explicit
/// album rating wins; otherwise the ratings assigned to songs are summarized
/// and unrated/zero ratings are ignored.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AlbumRatingSummary {
    pub explicit: Option<u8>,
    pub rated_count: usize,
    pub average: Option<f64>,
    pub high4_count: usize,
    pub high5_count: usize,
}

impl AlbumRatingSummary {
    pub fn meets_stars(&self, min_stars: u8) -> bool {
        if min_stars == 0 {
            return true;
        }
        let threshold = f64::from(min_stars) * 20.0;
        match self.explicit {
            Some(rating) => f64::from(rating) >= threshold,
            None => self
                .average
                .is_some_and(|average| average >= threshold - 0.000_001),
        }
    }
}

pub fn album_rating_summary<'a>(
    tracks: impl Iterator<Item = &'a eternal_core::Track>,
) -> AlbumRatingSummary {
    let mut explicit = None;
    let mut rated_count = 0usize;
    let mut rating_sum = 0u32;
    let mut high4_count = 0usize;
    let mut high5_count = 0usize;
    for track in tracks {
        if explicit.is_none() {
            if let Some(rating) = track.album_rating.filter(|rating| *rating > 0) {
                explicit = Some(rating);
            }
        }
        if let Some(rating) = track.rating.filter(|rating| *rating > 0) {
            rated_count += 1;
            rating_sum = rating_sum.saturating_add(u32::from(rating));
            if rating >= 80 {
                high4_count += 1;
            }
            if rating >= 100 {
                high5_count += 1;
            }
        }
    }
    let average = (rated_count > 0).then(|| f64::from(rating_sum) / rated_count as f64);
    AlbumRatingSummary {
        explicit,
        rated_count,
        average,
        high4_count,
        high5_count,
    }
}

fn rating_tier(summary: &AlbumRatingSummary) -> u8 {
    if summary.explicit.is_some() {
        0
    } else if summary.average.is_some() {
        1
    } else {
        2
    }
}

fn compare_rating_ascending(
    left: &AlbumRatingSummary,
    right: &AlbumRatingSummary,
) -> std::cmp::Ordering {
    rating_tier(left)
        .cmp(&rating_tier(right))
        .then_with(|| match (left.explicit, right.explicit) {
            (Some(left), Some(right)) => left.cmp(&right),
            _ => std::cmp::Ordering::Equal,
        })
        .then_with(|| match (left.average, right.average) {
            (Some(left), Some(right)) => left.total_cmp(&right),
            _ => std::cmp::Ordering::Equal,
        })
        .then_with(|| left.high4_count.cmp(&right.high4_count))
        .then_with(|| left.high5_count.cmp(&right.high5_count))
        .then_with(|| left.rated_count.cmp(&right.rated_count))
}

fn compare_rating_descending(
    left: &AlbumRatingSummary,
    right: &AlbumRatingSummary,
) -> std::cmp::Ordering {
    rating_tier(left)
        .cmp(&rating_tier(right))
        .then_with(|| match (left.explicit, right.explicit) {
            (Some(left), Some(right)) => right.cmp(&left),
            _ => std::cmp::Ordering::Equal,
        })
        .then_with(|| match (left.average, right.average) {
            (Some(left), Some(right)) => right.total_cmp(&left),
            _ => std::cmp::Ordering::Equal,
        })
        .then_with(|| right.high4_count.cmp(&left.high4_count))
        .then_with(|| right.high5_count.cmp(&left.high5_count))
        .then_with(|| right.rated_count.cmp(&left.rated_count))
}

/// Album order options inside an artist profile. Default keeps the established
/// release-year order until the operator chooses another.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ArtistAlbumSort {
    #[default]
    Year,
    Album,
    RecentlyAdded,
    Rating,
    Plays,
}

impl ArtistAlbumSort {
    pub fn saved(self) -> &'static str {
        match self {
            Self::Year => "year",
            Self::Album => "album",
            Self::RecentlyAdded => "added",
            Self::Rating => "rating",
            Self::Plays => "plays",
        }
    }

    pub fn from_saved(value: &str) -> Self {
        match value {
            "album" => Self::Album,
            "added" => Self::RecentlyAdded,
            "rating" => Self::Rating,
            "plays" => Self::Plays,
            _ => Self::Year,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlbumFilter {
    pub genres: BTreeSet<String>,
    pub decades: BTreeSet<i32>,
    /// Minimum star rating, using the library's 0..100 scale.
    pub rating_min: Option<u8>,
}

impl AlbumFilter {
    pub fn is_active(&self) -> bool {
        !self.genres.is_empty() || !self.decades.is_empty() || self.rating_min.is_some()
    }

    pub fn active_count(&self) -> usize {
        self.genres.len() + self.decades.len() + usize::from(self.rating_min.is_some())
    }

    pub fn clear(&mut self) {
        self.genres.clear();
        self.decades.clear();
        self.rating_min = None;
    }

    pub fn matches_genre_decade(&self, track: &eternal_core::Track) -> bool {
        let genre_matches = self.genres.is_empty()
            || track.genre.as_deref().is_some_and(|value| {
                value.split(';').map(str::trim).any(|token| {
                    self.genres
                        .iter()
                        .any(|genre| genre.eq_ignore_ascii_case(token))
                })
            });
        let decade_matches = self.decades.is_empty()
            || track
                .year
                .filter(|year| *year > 0)
                .is_some_and(|year| self.decades.contains(&(year / 10 * 10)));
        genre_matches && decade_matches
    }

    pub fn matches_rating(&self, rating: &AlbumRatingSummary) -> bool {
        self.rating_min
            .is_none_or(|minimum| rating.meets_stars(minimum))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AlbumSort {
    #[default]
    LibraryOrder,
    Album,
    Artist,
    Year,
    RecentlyAdded,
    Rating,
    Plays,
}

impl AlbumSort {
    pub fn saved(self) -> &'static str {
        match self {
            Self::LibraryOrder => "library",
            Self::Album => "album",
            Self::Artist => "artist",
            Self::Year => "year",
            Self::RecentlyAdded => "added",
            Self::Rating => "rating",
            Self::Plays => "plays",
        }
    }

    pub fn from_saved(value: &str) -> Self {
        match value {
            "album" => Self::Album,
            "artist" => Self::Artist,
            "year" => Self::Year,
            "added" => Self::RecentlyAdded,
            "rating" => Self::Rating,
            "plays" => Self::Plays,
            _ => Self::LibraryOrder,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AlbumGroup {
    pub title: String,
    pub artist: String,
    /// Release year shared by the album, when the source provides one.
    pub year: Option<i32>,
    /// Newest full release date in the group, used for release-year ordering.
    pub release_date: Option<String>,
    pub key: (String, String),
    /// Rows in `LibraryView::visible`, in album order.
    pub rows: Vec<usize>,
    /// The distinct track IDs represented by `rows`.
    pub track_ids: Vec<TrackId>,
    /// Newest known add date in the group, for Recently Added order.
    pub date_added: Option<String>,
    /// Lifetime plays across the group, for Plays order.
    pub plays: u64,
    /// Explicit album rating or summary of the album's track ratings.
    pub rating: AlbumRatingSummary,
}

/// The inputs that change an album grouping. Keeping the built groups alive
/// makes album count, selection and the grid stop redoing an O(tracks ?
/// albums) scan on every repaint or click.
#[derive(Clone, PartialEq, Eq)]
struct AlbumCacheKey {
    library_revision: u64,
    presentation: LibraryPresentation,
    filter: AlbumFilter,
    sort: AlbumSort,
    descending: bool,
    visible_epoch: u64,
}

#[derive(Default)]
pub struct LibraryView {
    pub selection: crate::selection::Selection<(TrackId, usize)>,
    selection_context: Option<(LibraryPresentation, Option<PlaylistId>)>,
    // One snapshot for each presentation; the playlist snapshot is scoped to
    // its active source. They never enter the library or persisted state.
    positions: [Option<SavedTablePosition>; 5],
    pub presentation: LibraryPresentation,
    pub library: Library,
    pub sources: Vec<Option<PlaylistId>>,
    pub visible: Vec<TrackId>,
    pub selected_source: usize,
    /// Whether the Playlists sidebar section shows unpinned playlists. Pinned
    /// playlists remain visible above the collapsed expander.
    pub playlists_expanded: bool,
    pub query: String,
    /// The column the table is sorted by, in table order: 1 is Name and 7 is
    /// Plays. 0 means the library's own order, which is what the original shows
    /// until a header is clicked.
    pub sort_column: i32,
    pub sort_ascending: bool,
    /// Include featured-only performers in the artist collection. Session-only.
    pub artist_all_credits: bool,
    /// Artist collection search, independent from the track search.
    pub artist_query: String,
    /// Playlists keep a separate, non-persisted sort. Zero is the curated
    /// membership order; a header sort is a temporary view only.
    pub playlist_sort_column: i32,
    pub playlist_sort_ascending: bool,
    pub artist_album_filter: AlbumFilter,
    pub artist_album_sort: ArtistAlbumSort,
    pub artist_album_sort_descending: bool,
    /// Album-grid filtering and ordering. The track table's sort is separate.
    album_cache: RefCell<Option<(AlbumCacheKey, Rc<Vec<AlbumGroup>>)>>,
    visible_epoch: u64,
    pub album_filter: AlbumFilter,
    pub album_sort: AlbumSort,
    /// Default false keeps the chosen album order ascending.
    pub album_sort_descending: bool,
    /// Cover Flow is an optional presentation of the album-bearing library
    /// views, chosen from View rather than as a separate library tab.
    pub cover_flow: bool,
    pub cover_flow_index: usize,
    /// Selected album in the Albums grid, when the grid is the visible page.
    pub album_grid_index: usize,
    /// Selected group in the Artists or Genres browser.
    pub artist_group_index: usize,
    pub genre_group_index: usize,
    /// Covers resolved off the UI thread, keyed by the track they came from.
    /// `Some(None)` is a remembered "this track has no cover".
    pub cover_paths: HashMap<TrackId, Option<PathBuf>>,
    /// Small cover copies used by the dense album grid. `Some(None)` is a
    /// remembered missing cover, not an unrequested one.
    pub album_cover_accents: HashMap<TrackId, crate::artwork_palette::ArtworkAccent>,
    pub album_cover_paths: HashMap<TrackId, Option<PathBuf>>,
    /// The last observed file state for each entry, filled by the background
    /// checker. Missing is never inferred from a single failed stat on the UI
    /// thread: an offline volume must not look like a deleted file.
    pub availability: HashMap<TrackId, crate::availability::State>,
    /// The Missing Files source is a session view over the whole library, not
    /// a stored playlist.
    pub missing_only: bool,
    /// Artist-portrait files and profiles already obtained from the host's
    /// providers. `Some(None)` is a remembered missing portrait.
    pub artist_portraits: HashMap<String, Option<PathBuf>>,
    pub artist_profiles: HashMap<String, ArtistProfileInfo>,
    /// The Songs column browser. Its filters apply only to the Songs view and
    /// are combined with, not substituted for, the text search.
    pub column_browser: bool,
    pub browser_genre: Option<String>,
    pub browser_artist: Option<String>,
    pub browser_album: Option<String>,
    pub browser_composer: Option<String>,
    pub browser_grouping: Option<String>,
    pub browser_genres: Vec<BrowserChoice>,
    pub browser_artists: Vec<BrowserChoice>,
    pub browser_albums: Vec<BrowserChoice>,
    pub browser_composers: Vec<BrowserChoice>,
    pub browser_groupings: Vec<BrowserChoice>,
    pub browser_show_genres: bool,
    pub browser_show_artists: bool,
    pub browser_show_albums: bool,
    pub browser_show_composers: bool,
    pub browser_show_groupings: bool,
    pub browser_use_album_artists: bool,
    pub browser_group_compilations: bool,
    /// Show only the first billed primary credit in the Artists column. This is
    /// a display filter; it does not rewrite the raw artist or create an identity.
    pub browser_lead_artists_only: bool,
}

/// The sidebar source index for the session-only Missing Files view. Real
/// sources are indices into `LibraryView::sources`; this value cannot collide
/// with one because it is negative.
pub const MISSING_SOURCE: i32 = -2;

impl LibraryView {
    pub fn availability_of(&self, id: TrackId) -> crate::availability::State {
        self.availability.get(&id).copied().unwrap_or_default()
    }

    /// Replace the checked state of every entry at once. Entries the check did
    /// not name (streams, CD tracks) return to Unknown.
    pub fn set_availability(&mut self, states: Vec<(TrackId, crate::availability::State)>) {
        self.availability.clear();
        self.availability.extend(states);
    }

    pub fn set_track_availability(&mut self, id: TrackId, state: crate::availability::State) {
        self.availability.insert(id, state);
    }

    /// How many library entries cannot currently be played from disk.
    pub fn missing_count(&self) -> usize {
        self.library
            .tracks
            .values()
            .filter(|track| self.availability_of(track.track_id).is_unavailable())
            .count()
    }

    pub fn replace(&mut self, library: Library) {
        self.positions = [None, None, None, None, None];
        *self.album_cache.borrow_mut() = None;
        self.visible_epoch = 0;
        self.selection.clear();
        self.selection_context = None;
        self.cover_flow = false;
        self.cover_flow_index = 0;
        self.album_grid_index = 0;
        self.artist_group_index = 0;
        self.artist_all_credits = false;
        self.artist_query.clear();
        self.genre_group_index = 0;
        self.cover_paths.clear();
        self.album_cover_paths.clear();
        self.album_cover_accents.clear();
        self.availability.clear();
        self.missing_only = false;
        self.artist_portraits.clear();
        self.artist_profiles.clear();
        self.browser_genre = None;
        self.browser_artist = None;
        self.browser_album = None;
        self.browser_composer = None;
        self.browser_grouping = None;
        self.browser_genres.clear();
        self.browser_artists.clear();
        self.browser_albums.clear();
        self.browser_composers.clear();
        self.browser_groupings.clear();
        self.browser_show_genres = true;
        self.browser_show_artists = true;
        self.browser_show_albums = true;
        self.browser_show_composers = false;
        self.browser_show_groupings = false;
        self.browser_use_album_artists = false;
        self.browser_group_compilations = false;
        self.browser_lead_artists_only = false;
        self.library = library;
        self.sources = vec![None];
        self.sources.extend(
            self.library
                .playlists
                .values()
                .filter(|p| p.visible)
                .map(|p| Some(p.playlist_id)),
        );
        self.selected_source = 0;
        self.rebuild();
    }

    fn position_slot(&self) -> usize {
        match self.presentation {
            LibraryPresentation::Songs => 0,
            LibraryPresentation::Albums => 1,
            LibraryPresentation::Artists => 2,
            LibraryPresentation::Genres => 3,
            LibraryPresentation::Playlists => 4,
        }
    }

    fn position_source(&self) -> Option<PlaylistId> {
        if self.presentation != LibraryPresentation::Playlists {
            None
        } else {
            self.sources.get(self.selected_source).copied().flatten()
        }
    }

    pub fn remember_position(&mut self, row: i32, scroll: f32) {
        let row = if self.track_at(row).is_some() {
            row
        } else {
            -1
        };
        let scroll = if scroll.is_finite() {
            scroll.max(0.0)
        } else {
            0.0
        };
        let slot = self.position_slot();
        let saved = SavedTablePosition {
            source: self.position_source(),
            rows: self.visible.clone(),
            position: TablePosition { row, scroll },
        };
        self.positions[slot] = Some(saved);
    }

    pub fn recalled_position(&self) -> TablePosition {
        self.positions[self.position_slot()]
            .as_ref()
            .filter(|saved| saved.source == self.position_source() && saved.rows == self.visible)
            .map(|saved| saved.position)
            .unwrap_or_default()
    }

    pub fn row_keys(&self) -> Vec<(TrackId, usize)> {
        let mut counts = std::collections::HashMap::<TrackId, usize>::new();
        self.visible
            .iter()
            .map(|id| {
                let occurrence = counts.entry(*id).or_default();
                let key = (*id, *occurrence);
                *occurrence += 1;
                key
            })
            .collect()
    }

    pub fn selected_tracks(&self) -> Vec<TrackId> {
        let mut seen = std::collections::HashSet::new();
        self.row_keys()
            .into_iter()
            .filter(|key| self.selection.contains(*key))
            .map(|key| key.0)
            .filter(|id| seen.insert(*id))
            .collect()
    }

    fn base_ids(&self) -> Vec<TrackId> {
        if self.presentation == LibraryPresentation::Playlists {
            if let Some(p) = self.active_playlist() {
                return match &p.membership {
                    Membership::Explicit(ids) => ids.clone(),
                    Membership::Smart { cached, .. } => cached.clone(),
                };
            }
            // With playlists present, a missing selection must not reveal the
            // library rows under the Playlists tab. A library that has no
            // playlists at all keeps the historical library fallback.
            if self.sources.iter().skip(1).any(|source| source.is_some()) {
                return Vec::new();
            }
        }
        self.library.tracks.keys().copied().collect()
    }

    /// A Playlists tab must resolve to a real playlist, never the library
    /// source. Called after a tab or sidebar switch so the table cannot show
    /// songs while the Playlists tab is selected.
    pub fn ensure_playlist_source(&mut self) -> bool {
        if self.presentation != LibraryPresentation::Playlists {
            return false;
        }
        if self
            .sources
            .get(self.selected_source)
            .copied()
            .flatten()
            .is_some()
        {
            return false;
        }
        if let Some((index, _)) = self
            .sources
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, source)| source.is_some())
        {
            self.selected_source = index;
            return true;
        }
        false
    }

    /// Rebuild the sidebar source list after playlist create/rename/delete,
    /// keeping the requested playlist selected when it still exists.
    pub fn rebuild_sources(&mut self, keep: Option<PlaylistId>) {
        let selected = keep.or_else(|| self.sources.get(self.selected_source).copied().flatten());
        self.sources = vec![None];
        self.sources.extend(
            self.library
                .playlists
                .values()
                .filter(|playlist| playlist.visible)
                .map(|playlist| Some(playlist.playlist_id)),
        );
        self.selected_source = selected
            .and_then(|id| self.sources.iter().position(|source| *source == Some(id)))
            .unwrap_or(0);
    }

    pub fn active_playlist_id(&self) -> Option<PlaylistId> {
        if self.presentation != LibraryPresentation::Playlists {
            return None;
        }
        self.sources.get(self.selected_source).copied().flatten()
    }

    /// Visible playlists in sidebar order: pinned first, then by name. The
    /// built-in Music/Library source is omitted because the Library row names it.
    pub fn ordered_visible_playlists(&self) -> Vec<&eternal_core::Playlist> {
        let mut playlists: Vec<&eternal_core::Playlist> = self
            .library
            .playlists
            .values()
            .filter(|playlist| playlist.visible)
            .collect();
        playlists.sort_by(|left, right| {
            right
                .pinned
                .cmp(&left.pinned)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.playlist_id.0.cmp(&right.playlist_id.0))
        });
        playlists
    }

    /// Number of unpinned user playlists that the disclosure controls.
    pub fn sidebar_unpinned_playlist_count(&self) -> usize {
        self.library
            .playlists
            .values()
            .filter(|playlist| {
                playlist.visible && playlist.distinguished_kind != Some(4) && !playlist.pinned
            })
            .count()
    }

    /// Playlists shown in the sidebar for the current disclosure state. Pinned
    /// playlists always stay visible, and the open playlist stays visible even
    /// when the rest of the unpinned list is collapsed so the active selection
    /// never vanishes.
    pub fn sidebar_playlists(&self) -> Vec<&eternal_core::Playlist> {
        let active = self.active_playlist_id();
        self.ordered_visible_playlists()
            .into_iter()
            .filter(|playlist| playlist.distinguished_kind != Some(4))
            .filter(|playlist| {
                playlist.pinned || self.playlists_expanded || Some(playlist.playlist_id) == active
            })
            .collect()
    }

    /// Open the Playlists section when the active source is an unpinned
    /// playlist, so selecting one from the Playlists collection shows its row.
    /// Returns whether the disclosure state changed.
    pub fn reveal_selected_playlist_in_sidebar(&mut self) -> bool {
        if self.playlists_expanded || self.presentation != LibraryPresentation::Playlists {
            return false;
        }
        let Some(playlist_id) = self.active_playlist_id() else {
            return false;
        };
        let unpinned = self
            .library
            .playlists
            .get(&playlist_id)
            .is_some_and(|playlist| {
                playlist.visible && playlist.distinguished_kind != Some(4) && !playlist.pinned
            });
        if !unpinned {
            return false;
        }
        self.playlists_expanded = true;
        true
    }

    /// Move one selected song one slot within the open explicit playlist.
    /// Search is not reordered because the visible rows no longer map directly
    /// to membership positions. Returns whether the membership changed.
    pub fn move_selected_in_playlist(&mut self, direction: i32) -> bool {
        if direction == 0 || !self.query.trim().is_empty() {
            return false;
        }
        let Some(playlist_id) = self.active_playlist_id() else {
            return false;
        };
        let keys = self.row_keys();
        let selected: Vec<usize> = keys
            .iter()
            .enumerate()
            .filter(|(_, key)| self.selection.contains(**key))
            .map(|(row, _)| row)
            .collect();
        if selected.len() != 1 {
            return false;
        }
        let row = selected[0];
        let target = if direction < 0 {
            row.checked_sub(1)
        } else {
            (row + 1 < keys.len()).then_some(row + 1)
        };
        let Some(target) = target else {
            return false;
        };
        let Some(playlist) = self.library.playlists.get_mut(&playlist_id) else {
            return false;
        };
        let Membership::Explicit(items) = &mut playlist.membership else {
            return false;
        };
        if row >= items.len() || target >= items.len() {
            return false;
        }
        items.swap(row, target);
        self.rebuild();
        true
    }

    /// Remove the selected rows from the open explicit playlist. Playlist
    /// membership is presentation data: no library track or media file is
    /// removed. Returns the number of membership entries removed.
    pub fn remove_selected_from_playlist(&mut self) -> usize {
        let Some(playlist_id) = self.active_playlist_id() else {
            return 0;
        };
        let selected: std::collections::HashSet<_> = self
            .row_keys()
            .into_iter()
            .filter(|key| self.selection.contains(*key))
            .map(|key| key.0)
            .collect();
        let Some(playlist) = self.library.playlists.get_mut(&playlist_id) else {
            return 0;
        };
        let Membership::Explicit(items) = &mut playlist.membership else {
            return 0;
        };
        let before = items.len();
        items.retain(|id| !selected.contains(id));
        let removed = before - items.len();
        if removed > 0 {
            self.rebuild();
        }
        removed
    }

    fn browser_choices(
        &self,
        ids: &[TrackId],
        selector: impl Fn(&eternal_core::Track) -> Option<String>,
    ) -> Vec<BrowserChoice> {
        let mut values = HashMap::<String, (String, usize)>::new();
        for id in ids {
            let Some(track) = self.library.track(*id) else {
                continue;
            };
            let Some(value) = selector(track)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            let key = value.to_lowercase();
            values
                .entry(key)
                .and_modify(|(_, count)| *count += 1)
                .or_insert_with(|| (value.to_owned(), 1));
        }
        let mut choices: Vec<BrowserChoice> = values
            .into_iter()
            .map(|(value, (label, count))| BrowserChoice {
                value,
                label,
                count,
            })
            .collect();
        choices.sort_by(|left, right| {
            sort_text(&left.label)
                .cmp(&sort_text(&right.label))
                .then_with(|| left.label.cmp(&right.label))
        });
        choices.insert(
            0,
            BrowserChoice {
                value: String::new(),
                label: "All".to_owned(),
                count: ids.len(),
            },
        );
        choices
    }

    fn browser_filter(
        ids: Vec<TrackId>,
        library: &Library,
        selected: &Option<String>,
        selector: impl Fn(&eternal_core::Track) -> Option<String>,
    ) -> Vec<TrackId> {
        let Some(selected) = selected.as_deref() else {
            return ids;
        };
        ids.into_iter()
            .filter(|id| {
                library.track(*id).is_some_and(|track| {
                    selector(track)
                        .map(|value| value.trim().to_lowercase())
                        .is_some_and(|value| value == selected)
                })
            })
            .collect()
    }

    fn valid_browser_selection(
        choices: &[BrowserChoice],
        selected: &Option<String>,
    ) -> Option<String> {
        selected
            .as_ref()
            .filter(|selected| {
                choices
                    .iter()
                    .any(|choice| !choice.value.is_empty() && &choice.value == *selected)
            })
            .cloned()
    }

    fn browser_artist_value(&self, track: &eternal_core::Track) -> Option<String> {
        if self.browser_group_compilations && matches!(track.media.is_compilation(), Ok(Some(true)))
        {
            return Some(BROWSER_COMPILATIONS.to_owned());
        }
        if self.browser_use_album_artists {
            track.album_artist.clone().or_else(|| track.artist.clone())
        } else if self.browser_lead_artists_only {
            Self::lead_artist_value(&self.library, track)
        } else {
            track.artist.clone()
        }
    }

    /// First billed primary credit for lead-artist presentation and sorting.
    /// An `and` collaboration is reduced only when the leading name already
    /// exists as an artist in the library; this keeps names such as Florence
    /// and the Machine intact. The raw tag and identities are not changed.
    fn lead_artist_value(library: &Library, track: &eternal_core::Track) -> Option<String> {
        let raw = track.artist.as_deref().unwrap_or_default();
        if let Some((lead, _)) = raw.split_once(" and ") {
            let lead = lead.trim();
            if !lead.is_empty()
                && library.tracks.values().any(|candidate| {
                    candidate
                        .artist
                        .as_deref()
                        .is_some_and(|artist| artist.trim().to_lowercase() == lead.to_lowercase())
                })
            {
                return Some(lead.to_owned());
            }
        }
        ArtistCredits::from_local(raw)
            .credits
            .iter()
            .find(|credit| credit.role.owns_release())
            .map(|credit| credit.name.trim().to_owned())
            .filter(|name| !name.is_empty())
    }

    pub fn rebuild(&mut self) {
        let context = (self.presentation, self.position_source());
        if self.selection_context != Some(context) {
            self.selection.clear();
        }
        self.selection_context = Some(context);
        let query = search_text(&self.query);
        // Missing Files looks across the whole library, not just the source it
        // was opened from, so it must not inherit that source's membership.
        let base = if self.missing_only {
            self.library.tracks.keys().copied().collect::<Vec<_>>()
        } else {
            self.base_ids()
        };
        let mut visible: Vec<TrackId> = base
            .into_iter()
            .filter(|id| {
                if self.missing_only && !self.availability_of(*id).is_unavailable() {
                    return false;
                }
                self.library.track(*id).is_some_and(|t| {
                    query.is_empty()
                        || [t.name.as_deref(), t.artist.as_deref(), t.album.as_deref()]
                            .into_iter()
                            .flatten()
                            .chain(t.alternate_titles.iter().map(|alias| alias.title.as_str()))
                            .any(|v| search_text(v).contains(&query))
                })
            })
            .collect();

        if self.column_browser
            && self.presentation == LibraryPresentation::Songs
            && !self.missing_only
        {
            self.browser_genres = self.browser_choices(&visible, |track| track.genre.clone());
            self.browser_genre =
                Self::valid_browser_selection(&self.browser_genres, &self.browser_genre);
            let by_genre = if self.browser_show_genres {
                Self::browser_filter(visible, &self.library, &self.browser_genre, |track| {
                    track.genre.clone()
                })
            } else {
                visible
            };
            self.browser_artists =
                self.browser_choices(&by_genre, |track| self.browser_artist_value(track));
            if self.browser_group_compilations {
                if let Some(index) = self
                    .browser_artists
                    .iter()
                    .position(|choice| choice.value == BROWSER_COMPILATIONS.to_lowercase())
                {
                    let compilations = self.browser_artists.remove(index);
                    self.browser_artists.insert(1, compilations);
                }
            }
            self.browser_artist =
                Self::valid_browser_selection(&self.browser_artists, &self.browser_artist);
            let by_artist = if self.browser_show_artists {
                Self::browser_filter(by_genre, &self.library, &self.browser_artist, |track| {
                    self.browser_artist_value(track)
                })
            } else {
                by_genre
            };
            self.browser_albums = self.browser_choices(&by_artist, |track| track.album.clone());
            self.browser_album =
                Self::valid_browser_selection(&self.browser_albums, &self.browser_album);
            let by_album = if self.browser_show_albums {
                Self::browser_filter(by_artist, &self.library, &self.browser_album, |track| {
                    track.album.clone()
                })
            } else {
                by_artist
            };
            self.browser_composers =
                self.browser_choices(&by_album, |track| track.composer.clone());
            self.browser_composer =
                Self::valid_browser_selection(&self.browser_composers, &self.browser_composer);
            let by_composer = if self.browser_show_composers {
                Self::browser_filter(by_album, &self.library, &self.browser_composer, |track| {
                    track.composer.clone()
                })
            } else {
                by_album
            };
            self.browser_groupings =
                self.browser_choices(&by_composer, |track| track.grouping.clone());
            self.browser_grouping =
                Self::valid_browser_selection(&self.browser_groupings, &self.browser_grouping);
            visible = if self.browser_show_groupings {
                Self::browser_filter(
                    by_composer,
                    &self.library,
                    &self.browser_grouping,
                    |track| track.grouping.clone(),
                )
            } else {
                by_composer
            };
        } else {
            self.browser_genres.clear();
            self.browser_artists.clear();
            self.browser_albums.clear();
            self.browser_composers.clear();
            self.browser_groupings.clear();
        }
        self.visible = visible;
        if self.presentation == LibraryPresentation::Albums {
            self.visible.sort_by(|left, right| {
                let left = self.library.track(*left);
                let right = self.library.track(*right);
                match (left, right) {
                    (Some(left), Some(right)) => {
                        sort_text(left.album_artist.as_deref().unwrap_or_default())
                            .cmp(&sort_text(
                                right.album_artist.as_deref().unwrap_or_default(),
                            ))
                            .then_with(|| match (left.year, right.year) {
                                (Some(left), Some(right)) => left.cmp(&right),
                                (Some(_), None) => std::cmp::Ordering::Less,
                                (None, Some(_)) => std::cmp::Ordering::Greater,
                                (None, None) => std::cmp::Ordering::Equal,
                            })
                            .then_with(|| {
                                sort_text(left.album.as_deref().unwrap_or_default())
                                    .cmp(&sort_text(right.album.as_deref().unwrap_or_default()))
                            })
                            .then_with(|| left.disc_number.cmp(&right.disc_number))
                            .then_with(|| left.track_number.cmp(&right.track_number))
                            .then_with(|| {
                                sort_text(left.name.as_deref().unwrap_or_default())
                                    .cmp(&sort_text(right.name.as_deref().unwrap_or_default()))
                            })
                    }
                    _ => std::cmp::Ordering::Equal,
                }
            });
        } else {
            self.apply_sort();
        }
        if self.presentation == LibraryPresentation::Artists {
            self.visible.sort_by(|left, right| {
                let left = self.library.track(*left);
                let right = self.library.track(*right);
                match (left, right) {
                    (Some(left), Some(right)) => sort_text(
                        left.sort_artist
                            .as_deref()
                            .or(left.artist.as_deref())
                            .unwrap_or_default(),
                    )
                    .cmp(&sort_text(
                        right
                            .sort_artist
                            .as_deref()
                            .or(right.artist.as_deref())
                            .unwrap_or_default(),
                    ))
                    .then_with(|| {
                        sort_text(left.album.as_deref().unwrap_or_default())
                            .cmp(&sort_text(right.album.as_deref().unwrap_or_default()))
                    })
                    .then_with(|| left.disc_number.cmp(&right.disc_number))
                    .then_with(|| left.track_number.cmp(&right.track_number))
                    .then_with(|| {
                        sort_text(left.name.as_deref().unwrap_or_default())
                            .cmp(&sort_text(right.name.as_deref().unwrap_or_default()))
                    }),
                    _ => std::cmp::Ordering::Equal,
                }
            });
        }
        if self.presentation == LibraryPresentation::Genres {
            self.visible.sort_by(|left, right| {
                let left = self.library.track(*left);
                let right = self.library.track(*right);
                match (left, right) {
                    (Some(left), Some(right)) => {
                        sort_text(left.genre.as_deref().unwrap_or_default())
                            .cmp(&sort_text(right.genre.as_deref().unwrap_or_default()))
                            .then_with(|| {
                                sort_text(
                                    left.sort_album_artist
                                        .as_deref()
                                        .or(left.album_artist.as_deref())
                                        .or(left.sort_artist.as_deref())
                                        .or(left.artist.as_deref())
                                        .unwrap_or_default(),
                                )
                                .cmp(&sort_text(
                                    right
                                        .sort_album_artist
                                        .as_deref()
                                        .or(right.album_artist.as_deref())
                                        .or(right.sort_artist.as_deref())
                                        .or(right.artist.as_deref())
                                        .unwrap_or_default(),
                                ))
                            })
                            .then_with(|| {
                                sort_text(
                                    left.sort_album
                                        .as_deref()
                                        .or(left.album.as_deref())
                                        .unwrap_or_default(),
                                )
                                .cmp(&sort_text(
                                    right
                                        .sort_album
                                        .as_deref()
                                        .or(right.album.as_deref())
                                        .unwrap_or_default(),
                                ))
                            })
                            .then_with(|| left.disc_number.cmp(&right.disc_number))
                            .then_with(|| left.track_number.cmp(&right.track_number))
                            .then_with(|| {
                                sort_text(left.name.as_deref().unwrap_or_default())
                                    .cmp(&sort_text(right.name.as_deref().unwrap_or_default()))
                            })
                    }
                    _ => std::cmp::Ordering::Equal,
                }
            });
        }
        if self.presentation == LibraryPresentation::Albums
            || self.presentation == LibraryPresentation::Artists
            || self.presentation == LibraryPresentation::Genres
        {
            if self.sort_column != 0 {
                self.apply_sort();
            }
        }
        self.visible_epoch = self.visible_epoch.wrapping_add(1);
        self.selection.reconcile(&self.row_keys());
    }

    /// Number of distinct albums represented by the current visible rows.
    pub fn album_count(&self) -> usize {
        let mut albums = std::collections::HashSet::new();
        for id in &self.visible {
            if let Some(track) = self.library.track(*id) {
                albums.insert((
                    track.album.as_deref().unwrap_or_default().to_lowercase(),
                    track
                        .album_artist
                        .as_deref()
                        .unwrap_or_default()
                        .to_lowercase(),
                ));
            }
        }
        albums.len()
    }

    /// Group the visible rows into album occurrences in their current order.
    pub fn select_album_tracks(&mut self, album_index: usize) -> Option<i32> {
        let groups = self.album_groups();
        let album = groups.get(album_index)?;
        let keys = self.row_keys();
        let selected: Vec<_> = album
            .rows
            .iter()
            .filter_map(|row| keys.get(*row).copied())
            .collect();
        let first = *album.rows.first()? as i32;
        self.selection.select_all(&selected);
        Some(first)
    }

    /// Select an album as a unit for Ctrl/Shift/right-click multiselection.
    /// The row selection remains canonical, so existing delete, drag and
    /// playlist actions continue to operate without a second selection model.
    pub fn select_album(
        &mut self,
        album_index: usize,
        control: bool,
        shift: bool,
        context: bool,
    ) -> Option<i32> {
        if !control && !shift && !context {
            return self.select_album_tracks(album_index);
        }
        let groups = self.album_groups();
        let album = groups.get(album_index)?;
        let keys = self.row_keys();
        let selected: Vec<_> = album
            .rows
            .iter()
            .filter_map(|row| keys.get(*row).copied())
            .collect();
        let first_row = *album.rows.first()?;
        let first = first_row as i32;

        if context {
            if !self.selection.any_contained(&selected) {
                self.selection.select_all(&selected);
            }
            return Some(first);
        }

        if shift {
            let anchor_row = self.selection.anchor_row(&keys).unwrap_or(first_row);
            let anchor_album = groups
                .iter()
                .find(|group| group.rows.contains(&anchor_row))
                .or_else(|| groups.get(album_index));
            let anchor_start = anchor_album
                .and_then(|group| group.rows.first().copied())
                .unwrap_or(anchor_row);
            let anchor_end = anchor_album
                .and_then(|group| group.rows.last().copied())
                .unwrap_or(anchor_row);
            let (start, end) = if anchor_start <= first_row {
                (anchor_start, *album.rows.last().unwrap_or(&first_row))
            } else {
                (first_row, anchor_end)
            };
            if !control {
                self.selection.clear();
            }
            self.selection.add_keys(&keys[start..=end]);
            self.selection.set_anchor(keys.get(anchor_start).copied());
            return Some(first);
        }

        if control {
            if self.selection.all_contained(&selected) {
                self.selection.remove_keys(&selected);
            } else {
                self.selection.add_keys(&selected);
            }
            self.selection.set_anchor(keys.get(first_row).copied());
        } else {
            self.selection.select_all(&selected);
        }
        Some(first)
    }

    pub fn album_selected(&self, album: &AlbumGroup) -> bool {
        let keys = self.row_keys();
        let selected: Vec<_> = album
            .rows
            .iter()
            .filter_map(|row| keys.get(*row).copied())
            .collect();
        self.selection.all_contained(&selected)
    }

    pub fn selected_album_count(&self) -> usize {
        self.album_groups()
            .iter()
            .filter(|album| self.album_selected(album))
            .count()
    }

    pub fn album_groups(&self) -> Rc<Vec<AlbumGroup>> {
        let key = AlbumCacheKey {
            library_revision: self.library.revision,
            presentation: self.presentation,
            filter: self.album_filter.clone(),
            sort: self.album_sort,
            descending: self.album_sort_descending,
            visible_epoch: self.visible_epoch,
        };
        if let Some((cached_key, groups)) = self.album_cache.borrow().as_ref() {
            if cached_key == &key {
                return groups.clone();
            }
        }
        let mut groups: Vec<AlbumGroup> = Vec::new();
        let mut group_index: HashMap<(String, String), usize> = HashMap::new();
        let filter_active =
            self.presentation == LibraryPresentation::Albums && self.album_filter.is_active();
        for (row, id) in self.visible.iter().enumerate() {
            let Some(track) = self.library.track(*id) else {
                continue;
            };
            let key = (
                track.album.as_deref().unwrap_or_default().to_lowercase(),
                track
                    .album_artist
                    .as_deref()
                    .unwrap_or_default()
                    .to_lowercase(),
            );
            let performers = ArtistCredits::from_local(track.artist.as_deref().unwrap_or_default());
            let raw_album_artist = track
                .album_artist
                .as_deref()
                .map(str::trim)
                .unwrap_or_default();
            let artist = if raw_album_artist.is_empty() {
                crate::credit_display(&performers)
            } else {
                crate::credit_display(&ArtistCredits::from_album_artist(
                    raw_album_artist,
                    &performers,
                ))
            };
            let title = track
                .album
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "Unknown Album".to_owned());
            if let Some(index) = group_index.get(&key).copied() {
                let group = &mut groups[index];
                group.rows.push(row);
                if group.year.is_none() {
                    group.year = track.year.filter(|year| *year > 0);
                }
                if let Some(date) = track.release_date.as_deref() {
                    if group
                        .release_date
                        .as_deref()
                        .is_none_or(|current| date > current)
                    {
                        group.release_date = Some(date.to_owned());
                    }
                }
                if !group.track_ids.contains(id) {
                    group.track_ids.push(*id);
                }
                group.plays = group
                    .plays
                    .saturating_add(u64::from(track.play_count.unwrap_or(0)));
                if let Some(added) = track.date_added.as_deref() {
                    if group
                        .date_added
                        .as_deref()
                        .is_none_or(|current| added > current)
                    {
                        group.date_added = Some(added.to_owned());
                    }
                }
            } else {
                group_index.insert(key.clone(), groups.len());
                groups.push(AlbumGroup {
                    title,
                    artist,
                    year: track.year.filter(|year| *year > 0),
                    release_date: track.release_date.clone(),
                    key,
                    rows: vec![row],
                    track_ids: vec![*id],
                    date_added: track.date_added.clone(),
                    plays: u64::from(track.play_count.unwrap_or(0)),
                    rating: AlbumRatingSummary::default(),
                });
            }
        }
        // The visible vector can arrive in a sort other than album order
        // (for example after a table sort or an imported-library order). The
        // album group is the play/view boundary, so normalise its members to
        // disc and track order here rather than letting a featured credit or
        // an arbitrary source order put track 1 at the end.
        for group in &mut groups {
            group.rows.sort_by(|left, right| {
                let left = self
                    .library
                    .track(self.visible.get(*left).copied().unwrap_or_default());
                let right = self
                    .library
                    .track(self.visible.get(*right).copied().unwrap_or_default());
                match (left, right) {
                    (Some(left), Some(right)) => left
                        .disc_number
                        .unwrap_or(1)
                        .cmp(&right.disc_number.unwrap_or(1))
                        .then_with(|| {
                            left.track_number
                                .unwrap_or(u32::MAX)
                                .cmp(&right.track_number.unwrap_or(u32::MAX))
                        })
                        .then_with(|| {
                            sort_text(left.display_name()).cmp(&sort_text(right.display_name()))
                        }),
                    _ => std::cmp::Ordering::Equal,
                }
            });
            group.track_ids = group
                .rows
                .iter()
                .filter_map(|row| self.visible.get(*row).copied())
                .collect();
            group.rating = album_rating_summary(
                group
                    .rows
                    .iter()
                    .filter_map(|row| self.visible.get(*row))
                    .filter_map(|id| self.library.track(*id)),
            );
        }
        if filter_active {
            let filter = &self.album_filter;
            groups.retain(|group| {
                let tracks_match = (filter.genres.is_empty() && filter.decades.is_empty())
                    || group
                        .rows
                        .iter()
                        .filter_map(|row| self.visible.get(*row))
                        .filter_map(|id| self.library.track(*id))
                        .any(|track| filter.matches_genre_decade(track));
                tracks_match && filter.matches_rating(&group.rating)
            });
        }
        if self.presentation == LibraryPresentation::Albums
            && self.album_sort != AlbumSort::LibraryOrder
        {
            groups.sort_by(|left, right| {
                let ordering = match self.album_sort {
                    AlbumSort::Album => sort_text(&left.title)
                        .cmp(&sort_text(&right.title))
                        .then_with(|| sort_text(&left.artist).cmp(&sort_text(&right.artist))),
                    AlbumSort::Artist => sort_text(&left.artist)
                        .cmp(&sort_text(&right.artist))
                        .then_with(|| left.year.unwrap_or(0).cmp(&right.year.unwrap_or(0)))
                        .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title))),
                    AlbumSort::Year => left
                        .year
                        .unwrap_or(i32::MAX)
                        .cmp(&right.year.unwrap_or(i32::MAX))
                        .then_with(|| {
                            left.release_date
                                .as_deref()
                                .unwrap_or("")
                                .cmp(right.release_date.as_deref().unwrap_or(""))
                        })
                        .then_with(|| sort_text(&left.artist).cmp(&sort_text(&right.artist)))
                        .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title))),
                    AlbumSort::RecentlyAdded => left
                        .date_added
                        .as_deref()
                        .unwrap_or("")
                        .cmp(right.date_added.as_deref().unwrap_or(""))
                        .then_with(|| sort_text(&left.artist).cmp(&sort_text(&right.artist)))
                        .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title))),
                    AlbumSort::Rating => {
                        let rating_order = if self.album_sort_descending {
                            compare_rating_descending(&left.rating, &right.rating)
                        } else {
                            compare_rating_ascending(&left.rating, &right.rating)
                        };
                        return rating_order
                            .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title)))
                            .then_with(|| sort_text(&left.artist).cmp(&sort_text(&right.artist)));
                    }
                    AlbumSort::Plays => left
                        .plays
                        .cmp(&right.plays)
                        .then_with(|| sort_text(&left.artist).cmp(&sort_text(&right.artist)))
                        .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title))),
                    AlbumSort::LibraryOrder => std::cmp::Ordering::Equal,
                };
                if self.album_sort_descending {
                    ordering.reverse()
                } else {
                    ordering
                }
            });
        }
        let groups = Rc::new(groups);
        *self.album_cache.borrow_mut() = Some((key, groups.clone()));
        groups
    }

    /// Album-level filter for the artist profile's album grid. Genre/decade
    /// match if any album track matches; the rating threshold uses the same
    /// explicit/implied summary as the main Albums page.
    pub fn artist_album_matches(&self, album: &AlbumGroup) -> bool {
        let filter = &self.artist_album_filter;
        if !filter.is_active() {
            return true;
        }
        let tracks_match = (filter.genres.is_empty() && filter.decades.is_empty())
            || album
                .rows
                .iter()
                .filter_map(|row| self.visible.get(*row))
                .filter_map(|id| self.library.track(*id))
                .any(|track| filter.matches_genre_decade(track));
        tracks_match && filter.matches_rating(&album.rating)
    }

    /// Artist-profile album order. Confirmed user ratings stay a leading tier
    /// and unrated albums stay last in both directions.
    pub fn compare_artist_albums(
        &self,
        left: &AlbumGroup,
        right: &AlbumGroup,
    ) -> std::cmp::Ordering {
        let ordering = match self.artist_album_sort {
            ArtistAlbumSort::Year => left
                .year
                .unwrap_or(i32::MAX)
                .cmp(&right.year.unwrap_or(i32::MAX))
                .then_with(|| {
                    left.release_date
                        .as_deref()
                        .unwrap_or("")
                        .cmp(right.release_date.as_deref().unwrap_or(""))
                })
                .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title))),
            ArtistAlbumSort::Album => sort_text(&left.title)
                .cmp(&sort_text(&right.title))
                .then_with(|| sort_text(&left.artist).cmp(&sort_text(&right.artist))),
            ArtistAlbumSort::RecentlyAdded => left
                .date_added
                .as_deref()
                .unwrap_or("")
                .cmp(right.date_added.as_deref().unwrap_or(""))
                .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title))),
            ArtistAlbumSort::Rating => {
                let rating_order = if self.artist_album_sort_descending {
                    compare_rating_descending(&left.rating, &right.rating)
                } else {
                    compare_rating_ascending(&left.rating, &right.rating)
                };
                return rating_order
                    .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title)))
                    .then_with(|| sort_text(&left.artist).cmp(&sort_text(&right.artist)));
            }
            ArtistAlbumSort::Plays => left
                .plays
                .cmp(&right.plays)
                .then_with(|| sort_text(&left.title).cmp(&sort_text(&right.title))),
        };
        if self.artist_album_sort_descending {
            ordering.reverse()
        } else {
            ordering
        }
    }

    /// Choices available to the Albums filter, derived from the whole library
    /// rather than the currently filtered rows so a filter can be changed
    /// without losing the other choices.
    pub fn album_filter_options(&self) -> (Vec<String>, Vec<i32>) {
        let mut genres = std::collections::BTreeMap::<String, String>::new();
        let mut decades = BTreeSet::new();
        for track in self.library.tracks.values() {
            if let Some(genre) = track.genre.as_deref() {
                for token in genre
                    .split(';')
                    .map(str::trim)
                    .filter(|token| !token.is_empty())
                {
                    genres
                        .entry(token.to_lowercase())
                        .or_insert_with(|| token.to_owned());
                }
            }
            if let Some(year) = track.year.filter(|year| *year > 0) {
                decades.insert(year / 10 * 10);
            }
        }
        let mut genres: Vec<String> = genres.into_values().collect();
        genres.sort_by(|left, right| sort_text(left).cmp(&sort_text(right)));
        let decades: Vec<i32> = decades.into_iter().rev().collect();
        (genres, decades)
    }

    /// Number of distinct performing artists represented by visible rows.
    pub fn artist_count(&self) -> usize {
        let mut artists = std::collections::HashSet::new();
        for id in &self.visible {
            if let Some(track) = self.library.track(*id) {
                artists.insert(track.artist.as_deref().unwrap_or_default().to_lowercase());
            }
        }
        artists.len()
    }

    /// Number of distinct genres represented by visible rows.
    pub fn genre_count(&self) -> usize {
        let mut genres = std::collections::HashSet::new();
        for id in &self.visible {
            if let Some(track) = self.library.track(*id) {
                genres.insert(track.genre.as_deref().unwrap_or_default().to_lowercase());
            }
        }
        genres.len()
    }

    /// The sort that applies to the current presentation. Playlists own a
    /// temporary sort so the library's chosen sort never reorders a curated
    /// playlist when the playlist is opened.
    pub fn effective_sort_column(&self) -> i32 {
        if self.presentation == LibraryPresentation::Playlists {
            self.playlist_sort_column
        } else {
            self.sort_column
        }
    }

    pub fn effective_sort_ascending(&self) -> bool {
        if self.presentation == LibraryPresentation::Playlists {
            self.playlist_sort_ascending
        } else {
            self.sort_ascending
        }
    }

    /// Clear a temporary playlist sort and return to membership order.
    pub fn reset_playlist_sort(&mut self) {
        self.playlist_sort_column = 0;
        self.playlist_sort_ascending = true;
    }

    /// Sort the visible rows by the current column, if one is set.
    ///
    /// The sort is applied to the *visible* rows only, so the playlist's own
    /// order is what a cleared sort returns to.
    pub fn apply_sort(&mut self) {
        let Some(column) = SortColumn::from_index(self.effective_sort_column()) else {
            return;
        };
        let ascending = self.effective_sort_ascending();
        if column == SortColumn::Artist {
            let library = &self.library;
            self.visible.sort_by(|left, right| {
                let left_track = library.track(*left);
                let right_track = library.track(*right);
                match (left_track, right_track) {
                    (Some(left_track), Some(right_track)) => {
                        let lead_left = Self::lead_artist_value(library, left_track)
                            .map(|value| sort_text(&value));
                        let lead_right = Self::lead_artist_value(library, right_track)
                            .map(|value| sort_text(&value));
                        let order = match (lead_left.as_ref(), lead_right.as_ref()) {
                            (Some(left), Some(right)) => left
                                .cmp(right)
                                .then_with(|| {
                                    sort_text(left_track.album.as_deref().unwrap_or_default()).cmp(
                                        &sort_text(
                                            right_track.album.as_deref().unwrap_or_default(),
                                        ),
                                    )
                                })
                                .then_with(|| left_track.disc_number.cmp(&right_track.disc_number))
                                .then_with(|| {
                                    left_track.track_number.cmp(&right_track.track_number)
                                })
                                .then_with(|| {
                                    sort_text(left_track.name.as_deref().unwrap_or_default()).cmp(
                                        &sort_text(right_track.name.as_deref().unwrap_or_default()),
                                    )
                                }),
                            (Some(_), None) => std::cmp::Ordering::Less,
                            (None, Some(_)) => std::cmp::Ordering::Greater,
                            (None, None) => std::cmp::Ordering::Equal,
                        };
                        if ascending {
                            order
                        } else {
                            order.reverse()
                        }
                    }
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                }
            });
            return;
        }
        self.visible.sort_by(|left, right| {
            let left_track = self.library.track(*left);
            let right_track = self.library.track(*right);
            match (left_track, right_track) {
                (Some(left_track), Some(right_track)) => {
                    match (column.present(left_track), column.present(right_track)) {
                        // Presence is decided before direction, so a missing
                        // value stays last whichever way the column is sorted.
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        (false, false) => std::cmp::Ordering::Equal,
                        (true, true) => {
                            let order = column.compare(left_track, right_track);
                            if ascending {
                                order
                            } else {
                                order.reverse()
                            }
                        }
                    }
                }
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
        });
    }

    /// The track at a row, if the row exists.
    pub fn track_at(&self, index: i32) -> Option<TrackId> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.visible.get(index))
            .copied()
    }

    /// Songs always uses the library; it does not overwrite the playlist to
    /// return to when the operator switches back to Playlists.
    fn active_playlist(&self) -> Option<&eternal_core::Playlist> {
        if self.presentation != LibraryPresentation::Playlists {
            return None;
        }
        self.sources
            .get(self.selected_source)
            .copied()
            .flatten()
            .and_then(|id| self.library.playlists.get(&id))
    }

    pub fn title(&self) -> &str {
        if self.presentation == LibraryPresentation::Albums {
            return "Albums";
        }
        if self.presentation == LibraryPresentation::Artists {
            return "Artists";
        }
        if self.presentation == LibraryPresentation::Genres {
            return "Genres";
        }
        if self.presentation == LibraryPresentation::Playlists {
            return self
                .active_playlist()
                .map(|p| p.name.as_str())
                .unwrap_or("Playlists");
        }
        self.active_playlist()
            .map(|p| p.name.as_str())
            .unwrap_or("Music")
    }

    /// Build one queue entry. `require_file` is false for every row except the
    /// selected one: an unavailable neighbour must not make the app stat the
    /// whole library, wake a sleeping drive, or delay the selected song.
    fn queue_item(&self, index: usize, require_file: bool) -> anyhow::Result<QueueItem> {
        let id = *self
            .visible
            .get(index)
            .ok_or_else(|| anyhow::anyhow!("Select a song to play"))?;
        self.queue_item_for_id(id, require_file)
    }

    fn queue_item_for_id(&self, id: TrackId, require_file: bool) -> anyhow::Result<QueueItem> {
        let track = self
            .library
            .track(id)
            .ok_or_else(|| anyhow::anyhow!("Track is missing"))?;
        let path = track
            .path
            .as_deref()
            .and_then(crate::media_import::source_path)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "No local file for {}. Locate the file or remove its library entry.",
                    track.display_name()
                )
            })?;
        if require_file {
            anyhow::ensure!(
                path.is_file(),
                "File not found for {}: {}. Locate the file or remove its library entry.",
                track.display_name(),
                path.display()
            );
        }
        Ok(QueueItem {
            track_id: Some(id),
            title: track.display_name().into(),
            artist: crate::credit_display(&ArtistCredits::from_local(
                track.artist.as_deref().unwrap_or_default(),
            )),
            album: track.album.clone().unwrap_or_default(),
            path,
            duration_seconds: track.duration_ms.map(|ms| ms as f64 / 1000.0),
            cdda: None,
        })
    }

    /// Build queue entries for explicit track identities, preserving the
    /// caller's order. Used by Play Next and Add to Queue.
    pub fn queue_items_for(&self, ids: &[TrackId]) -> anyhow::Result<Vec<QueueItem>> {
        let mut items = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(row) = self.visible.iter().position(|candidate| candidate == id) else {
                continue;
            };
            items.push(self.queue_item(row, true)?);
        }
        Ok(items)
    }

    /// Build queue entries for mix picks from the full library rather than the
    /// current filtered table view. Missing files remain queue entries so the
    /// player can skip an unavailable pick without dropping the batch.
    pub fn queue_items_for_library(&self, ids: &[TrackId]) -> Vec<QueueItem> {
        ids.iter()
            .filter_map(|id| self.queue_item_for_id(*id, false).ok())
            .collect()
    }

    #[cfg(test)]
    pub fn queue_for(&self, index: usize) -> anyhow::Result<Vec<QueueItem>> {
        anyhow::ensure!(index < self.visible.len(), "Select a song to play");
        (0..self.visible.len())
            .map(|row| self.queue_item(row, true))
            .collect()
    }

    /// Build a queue from an explicit set of visible row indices. This is used
    /// by album and artist actions, where the queue must stop at the group
    /// boundary rather than continue into the next album in the table.
    pub fn queue_for_rows(
        &self,
        rows: &[usize],
        index: usize,
    ) -> anyhow::Result<(Vec<QueueItem>, usize)> {
        let selected_row = *rows
            .get(index)
            .ok_or_else(|| anyhow::anyhow!("Select a song to play"))?;
        self.queue_item(selected_row, true)?;
        let mut queue = Vec::with_capacity(rows.len());
        let mut selected = 0;
        for (position, row) in rows.iter().enumerate() {
            let is_selected = position == index;
            if let Ok(item) = self.queue_item(*row, is_selected) {
                if is_selected {
                    selected = queue.len();
                }
                queue.push(item);
            }
        }
        Ok((queue, selected))
    }

    /// Missing unrelated entries must not block a selected local song. Preserve
    /// visible occurrence order and let the player skip an unavailable neighbour
    /// when it reaches it. Only the selected row is checked for a live file, so
    /// building the queue does not stat the whole library or wake every drive.
    /// Rows with no usable local path are filtered and the selected position is
    /// remapped; rows that merely point at a missing file stay in the queue.
    /// Owner-requested recovery behavior; not a claim of legacy-format parity.
    pub fn playback_queue(&self, index: usize) -> anyhow::Result<(Vec<QueueItem>, usize)> {
        self.queue_item(index, true)?;
        let mut queue = Vec::with_capacity(self.visible.len());
        let mut selected = 0;
        for row in 0..self.visible.len() {
            let is_selected = row == index;
            if let Ok(item) = self.queue_item(row, is_selected) {
                if is_selected {
                    selected = queue.len();
                }
                queue.push(item);
            }
        }
        Ok((queue, selected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eternal_core::{Playlist, Track};
    fn position_fixture() -> LibraryView {
        let mut library = Library::new();
        for (id, name) in [(1, "Alpha"), (2, "Beta"), (3, "Gamma")] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                ..Default::default()
            });
        }
        for id in [7, 8] {
            library.add_playlist(Playlist {
                playlist_id: PlaylistId(id),
                persistent_id: None,
                name: format!("Source {id}"),
                visible: true,
                distinguished_kind: None,
                pinned: false,
                membership: Membership::Explicit(vec![TrackId(2), TrackId(1), TrackId(2)]),
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.selected_source = 1;
        view.rebuild();
        view
    }

    #[test]
    fn sidebar_playlists_keep_pinned_and_active_rows_visible() {
        let mut library = Library::new();
        library.add_playlist(Playlist {
            playlist_id: PlaylistId(1),
            persistent_id: None,
            name: "Music".into(),
            visible: true,
            distinguished_kind: Some(4),
            pinned: false,
            membership: Membership::Explicit(Vec::new()),
        });
        for (id, name, pinned) in [
            (2, "Zeta Pinned", true),
            (3, "Alpha", false),
            (4, "Middle", false),
        ] {
            library.add_playlist(Playlist {
                playlist_id: PlaylistId(id),
                persistent_id: None,
                name: name.into(),
                visible: true,
                distinguished_kind: None,
                pinned,
                membership: Membership::Explicit(Vec::new()),
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Playlists;

        // Collapsed: only the pinned playlist is shown.
        assert_eq!(
            view.sidebar_playlists()
                .iter()
                .map(|playlist| playlist.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Zeta Pinned"]
        );
        assert_eq!(view.sidebar_unpinned_playlist_count(), 2);

        // Collapsed with an unpinned playlist open: that row stays visible too.
        view.playlists_expanded = false;
        view.selected_source = view
            .sources
            .iter()
            .position(|source| *source == Some(PlaylistId(4)))
            .unwrap();
        assert_eq!(
            view.sidebar_playlists()
                .iter()
                .map(|playlist| playlist.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Zeta Pinned", "Middle"]
        );

        // Selecting an unpinned playlist expands the section.
        assert!(view.reveal_selected_playlist_in_sidebar());
        assert!(view.playlists_expanded);
        assert_eq!(
            view.sidebar_playlists()
                .iter()
                .map(|playlist| playlist.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Zeta Pinned", "Alpha", "Middle"]
        );
        // Re-revealing an already expanded section is a no-op.
        assert!(!view.reveal_selected_playlist_in_sidebar());
    }

    #[test]
    fn large_album_index_is_built_once_and_reused() {
        use std::time::Instant;
        let albums: usize = std::env::var("ETERNAL_BENCH_ALBUMS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(1_000);
        const TRACKS_PER_ALBUM: usize = 8;
        let mut library = Library::new();
        let mut id = 1u64;
        for album in 0..albums {
            for track in 0..TRACKS_PER_ALBUM {
                library.add_track(Track {
                    track_id: TrackId(id),
                    name: Some(format!("Track {track}")),
                    artist: Some(format!("Artist {}", album % 73)),
                    album: Some(format!("Album {album}")),
                    album_artist: Some(format!("Artist {}", album % 73)),
                    track_number: Some((track + 1) as u32),
                    disc_number: Some(1),
                    year: Some(2020),
                    ..Default::default()
                });
                id += 1;
            }
        }
        let mut view = LibraryView::default();
        view.presentation = LibraryPresentation::Albums;
        view.replace(library);

        let legacy_started = Instant::now();
        let mut legacy: Vec<((String, String), usize)> = Vec::new();
        for track_id in &view.visible {
            let track = view.library.track(*track_id).unwrap();
            let key = (
                track.album.clone().unwrap_or_default().to_lowercase(),
                track
                    .album_artist
                    .clone()
                    .unwrap_or_default()
                    .to_lowercase(),
            );
            if let Some(index) = legacy.iter().position(|(existing, _)| existing == &key) {
                legacy[index].1 += 1;
            } else {
                legacy.push((key, 1));
            }
        }
        let legacy_elapsed = legacy_started.elapsed();

        let build_started = Instant::now();
        let first = view.album_groups();
        let build_elapsed = build_started.elapsed();
        let hit_started = Instant::now();
        let second = view.album_groups();
        let hit_elapsed = hit_started.elapsed();

        assert_eq!(legacy.len(), albums);
        assert_eq!(first.len(), albums);
        assert!(Rc::ptr_eq(&first, &second));
        println!(
            "album-index metrics: tracks={} albums={} legacy={legacy_elapsed:?} cached_build={build_elapsed:?} cached_hit={hit_elapsed:?}",
            albums * TRACKS_PER_ALBUM,
            albums
        );
    }

    #[test]
    fn selection_follows_identity_through_sort_and_filter() {
        let mut view = position_fixture();
        view.presentation = LibraryPresentation::Songs;
        view.rebuild();
        let keys = view.row_keys();
        view.selection.select(&keys, 0, false, false, false);
        view.selection.select(&keys, 2, true, false, false);
        view.sort_column = 2;
        view.sort_ascending = false;
        view.rebuild();
        assert_eq!(view.selected_tracks(), vec![TrackId(3), TrackId(1)]);
        view.query = "Alpha".into();
        view.rebuild();
        assert_eq!(view.selected_tracks(), vec![TrackId(1)]);
        view.query.clear();
        view.rebuild();
        assert_eq!(view.selected_tracks(), vec![TrackId(1)]);
    }

    #[test]
    fn playlist_selection_counts_occurrences_but_actions_deduplicate_tracks() {
        let mut view = position_fixture();
        view.presentation = LibraryPresentation::Playlists;
        view.rebuild();
        let keys = view.row_keys();
        view.selection.select_all(&keys);
        assert_eq!(keys.len(), 3);
        assert_eq!(view.selected_tracks().len(), 2);
        view.selected_source = 2;
        view.rebuild();
        assert!(view.selected_tracks().is_empty());
    }

    #[test]
    fn mixed_xml_urls_and_native_import_paths_build_one_playback_queue() {
        let directory =
            std::env::temp_dir().join(format!("eternal-queue-paths-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let native = directory.join("100% native.flac");
        let url_file = directory.join("xml track.mp3");
        std::fs::write(&native, b"native fixture").unwrap();
        std::fs::write(&url_file, b"url fixture").unwrap();
        let normalized = url_file
            .to_string_lossy()
            .replace('\\', "/")
            .replace(' ', "%20");
        let url = if cfg!(windows) {
            format!("file://localhost/{normalized}")
        } else {
            format!("file://localhost{normalized}")
        };
        let mut library = Library::new();
        for (id, path) in [(1, url), (2, native.to_string_lossy().into_owned())] {
            library.add_track(Track {
                track_id: TrackId(id),
                path: Some(path),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        let queue = view.queue_for(0).unwrap();
        assert_eq!(queue.len(), 2);
        assert_eq!(queue[0].path, url_file);
        assert_eq!(queue[1].path, native);
        view.library.add_track(Track {
            track_id: TrackId(3),
            name: Some("Missing fixture".into()),
            path: Some(
                directory
                    .join("missing.flac")
                    .to_string_lossy()
                    .into_owned(),
            ),
            ..Default::default()
        });
        view.visible = vec![TrackId(3), TrackId(1), TrackId(2), TrackId(2)];
        let (playable, selected) = view.playback_queue(2).unwrap();
        assert_eq!(selected, 2);
        assert_eq!(playable.len(), 4);
        assert_eq!(playable[2].path, native);
        assert_eq!(playable[3].path, native);
        // The missing neighbour stays in the queue; the selected row is the
        // one that must be checked before dispatch.
        assert!(playable[0].path.ends_with("missing.flac"));
        assert!(view
            .playback_queue(0)
            .unwrap_err()
            .to_string()
            .contains("Missing fixture"));
        assert!(view.playback_queue(4).is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn returning_to_a_presentation_restores_its_occurrence_and_scroll() {
        let mut view = position_fixture();
        view.remember_position(2, 220.0);
        view.presentation = LibraryPresentation::Songs;
        view.rebuild();
        assert_eq!(view.recalled_position(), TablePosition::default());
        view.remember_position(1, 110.0);
        view.presentation = LibraryPresentation::Playlists;
        view.rebuild();
        assert_eq!(
            view.recalled_position(),
            TablePosition {
                row: 2,
                scroll: 220.0
            }
        );
        view.presentation = LibraryPresentation::Songs;
        view.rebuild();
        assert_eq!(
            view.recalled_position(),
            TablePosition {
                row: 1,
                scroll: 110.0
            }
        );
    }

    #[test]
    fn a_changed_source_filter_order_or_library_does_not_reuse_a_row_index() {
        let mut view = position_fixture();
        view.remember_position(2, 220.0);
        view.selected_source = 2;
        view.rebuild();
        assert_eq!(
            view.recalled_position(),
            TablePosition::default(),
            "same tracks in a different source"
        );
        view.selected_source = 1;
        view.query = "Beta".into();
        view.rebuild();
        assert_eq!(
            view.recalled_position(),
            TablePosition::default(),
            "a shorter occurrence list"
        );
        view.query.clear();
        view.playlist_sort_column = 2;
        view.playlist_sort_ascending = true;
        view.rebuild();
        assert_eq!(
            view.recalled_position(),
            TablePosition::default(),
            "the same tracks reordered"
        );
        view.presentation = LibraryPresentation::Songs;
        view.rebuild();
        view.remember_position(1, 22.0);
        let library = std::mem::take(&mut view.library);
        view.replace(library);
        assert_eq!(
            view.recalled_position(),
            TablePosition::default(),
            "even a replacement with identical IDs invalidates old context"
        );
    }

    #[test]
    fn invalid_table_positions_are_normalized() {
        let mut view = position_fixture();
        for scroll in [f32::NAN, f32::INFINITY, -5.0] {
            view.remember_position(99, scroll);
            assert_eq!(view.recalled_position(), TablePosition::default());
        }
    }

    #[test]
    fn playlists_never_fall_back_to_the_library_rows() {
        let mut library = eternal_core::Library::new();
        for (id, name) in [(1, "One"), (2, "Two"), (3, "Three")] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                album: Some("Album".into()),
                artist: Some("Artist".into()),
                ..Default::default()
            });
        }
        library.add_playlist(eternal_core::Playlist {
            playlist_id: PlaylistId(7),
            persistent_id: None,
            name: "Selected".into(),
            visible: true,
            distinguished_kind: None,
            pinned: false,
            membership: Membership::Explicit(vec![TrackId(2)]),
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Playlists;
        view.selected_source = 0;
        view.rebuild();
        assert_eq!(view.selected_source, 0);
        assert!(view.visible.is_empty());
        view.selected_source = 1;
        view.rebuild();
        assert_eq!(view.visible, vec![TrackId(2)]);

        view.selected_source = 1;
        view.selection.select_all(&view.row_keys());
        assert_eq!(view.remove_selected_from_playlist(), 1);
        assert!(view.library.tracks.contains_key(&TrackId(2)));
        assert!(view.visible.is_empty());
    }

    #[test]
    fn playlist_reorder_moves_one_selected_membership_slot() {
        let mut library = eternal_core::Library::new();
        for id in 1..=3 {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                album: Some("Album".into()),
                artist: Some("Artist".into()),
                ..Default::default()
            });
        }
        library.add_playlist(eternal_core::Playlist {
            playlist_id: PlaylistId(7),
            persistent_id: None,
            name: "Ordered".into(),
            visible: true,
            distinguished_kind: None,
            pinned: false,
            membership: Membership::Explicit(vec![TrackId(1), TrackId(2), TrackId(3)]),
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Playlists;
        view.selected_source = 1;
        view.rebuild();
        let key = view.row_keys()[1];
        view.selection.select_all(&[key]);
        assert!(view.move_selected_in_playlist(-1));
        assert_eq!(view.visible, vec![TrackId(2), TrackId(1), TrackId(3)]);
        assert!(!view.move_selected_in_playlist(-1));
    }

    #[test]
    fn album_groups_filter_and_order_independently_of_track_table_sort() {
        let mut library = eternal_core::Library::new();
        for (id, album, year, genre) in [
            (1, "Older", 2019, "Motown"),
            (2, "Newer", 2024, "Pop"),
            (3, "Newer", 2024, "Motown"),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                artist: Some("Artist".into()),
                album: Some(album.into()),
                album_artist: Some("Artist".into()),
                year: Some(year),
                genre: Some(genre.into()),
                date_added: Some(format!("{year}-01-01T00:00:00Z")),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.presentation = LibraryPresentation::Albums;
        view.replace(library);
        view.album_filter.genres.insert("Motown".into());
        let groups = view.album_groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].track_ids, vec![TrackId(1)]);
        assert_eq!(groups[1].track_ids, vec![TrackId(2), TrackId(3)]);
        view.album_filter.clear();
        view.album_sort = AlbumSort::Year;
        view.album_sort_descending = true;
        let groups = view.album_groups();
        assert_eq!(groups[0].title, "Newer");
        assert_eq!(groups[1].title, "Older");
    }

    #[test]
    fn album_rating_summary_filter_and_sort_use_song_ratings() {
        let mut library = eternal_core::Library::new();
        for (id, album, rating, album_rating) in [
            (1, "One High", Some(100), None),
            (2, "One High", Some(20), None),
            (3, "One High", Some(60), None),
            (4, "Consistent", Some(80), None),
            (5, "Consistent", Some(80), None),
            (6, "Explicit", None, Some(100)),
            (7, "Unrated", None, None),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                artist: Some("Artist".into()),
                album: Some(album.into()),
                album_artist: Some("Artist".into()),
                rating,
                album_rating,
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.presentation = LibraryPresentation::Albums;
        view.replace(library);

        let groups = view.album_groups();
        let one_high = groups
            .iter()
            .find(|group| group.title == "One High")
            .unwrap();
        assert_eq!(one_high.rating.rated_count, 3);
        assert_eq!(one_high.rating.high4_count, 1);
        assert_eq!(one_high.rating.high5_count, 1);
        let explicit = groups
            .iter()
            .find(|group| group.title == "Explicit")
            .unwrap();
        assert_eq!(explicit.rating.explicit, Some(100));

        view.album_filter.rating_min = Some(4);
        let filtered = view.album_groups();
        assert_eq!(
            filtered
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Consistent", "Explicit"]
        );
        view.album_filter.clear();

        view.album_sort = AlbumSort::Rating;
        view.album_sort_descending = true;
        assert_eq!(
            view.album_groups()
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Explicit", "Consistent", "One High", "Unrated"]
        );
        view.album_sort_descending = false;
        assert_eq!(
            view.album_groups()
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Explicit", "One High", "Consistent", "Unrated"]
        );
        assert_eq!(
            AlbumSort::from_saved(AlbumSort::Rating.saved()),
            AlbumSort::Rating
        );
    }

    #[test]
    fn confirmed_user_rating_outranks_implied_song_average() {
        let mut library = eternal_core::Library::new();
        for (id, album, rating, album_rating) in [
            (1, "Lower User Rating", Some(100), Some(60)),
            (2, "High Average", Some(100), None),
            (3, "High Average", Some(100), None),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                album: Some(album.into()),
                album_artist: Some("Artist".into()),
                rating,
                album_rating,
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.presentation = LibraryPresentation::Albums;
        view.replace(library);
        view.album_filter.rating_min = Some(4);
        assert_eq!(
            view.album_groups()
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["High Average"]
        );
        view.album_filter.clear();
        view.album_sort = AlbumSort::Rating;
        view.album_sort_descending = true;
        assert_eq!(
            view.album_groups()
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Lower User Rating", "High Average"]
        );
    }

    #[test]
    fn artist_album_filter_and_sort_use_album_rating_summary() {
        let mut library = eternal_core::Library::new();
        for (id, album, rating, album_rating) in [
            (1, "A Low", Some(40), None),
            (2, "B High", Some(80), None),
            (3, "B High", Some(80), None),
            (4, "C User", Some(20), Some(100)),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                artist: Some("Artist".into()),
                album: Some(album.into()),
                album_artist: Some("Artist".into()),
                rating,
                album_rating,
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.presentation = LibraryPresentation::Artists;
        view.replace(library);
        let groups = view.album_groups();
        let by_title = |title: &str| {
            groups
                .iter()
                .find(|group| group.title == title)
                .expect("album group")
        };
        view.artist_album_filter.rating_min = Some(4);
        assert!(view.artist_album_matches(by_title("B High")));
        assert!(view.artist_album_matches(by_title("C User")));
        assert!(!view.artist_album_matches(by_title("A Low")));
        view.artist_album_filter.clear();

        view.artist_album_sort = ArtistAlbumSort::Rating;
        view.artist_album_sort_descending = true;
        let mut sorted = groups.to_vec();
        sorted.sort_by(|left, right| view.compare_artist_albums(left, right));
        assert_eq!(
            sorted
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["C User", "B High", "A Low"]
        );
        view.artist_album_sort_descending = false;
        sorted.sort_by(|left, right| view.compare_artist_albums(left, right));
        assert_eq!(
            sorted
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["C User", "A Low", "B High"]
        );
        view.artist_album_sort = ArtistAlbumSort::Album;
        assert_eq!(
            ArtistAlbumSort::from_saved(ArtistAlbumSort::Rating.saved()),
            ArtistAlbumSort::Rating
        );
    }

    #[test]
    fn album_groups_treat_missing_disc_as_disc_one() {
        let mut library = eternal_core::Library::new();
        for (id, number, disc) in [(1, 1, None), (2, 2, Some(1)), (3, 3, None)] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                album: Some("Mixed Disc Metadata".into()),
                album_artist: Some("Artist".into()),
                track_number: Some(number),
                disc_number: disc,
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        let group = &view.album_groups()[0];
        assert_eq!(group.track_ids, vec![TrackId(1), TrackId(2), TrackId(3)]);
    }

    #[test]
    fn album_selection_uses_the_same_row_selection_as_songs() {
        let mut library = eternal_core::Library::new();
        for (id, album, number) in [
            (1, "First", 1),
            (2, "First", 2),
            (3, "Second", 1),
            (4, "Second", 2),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                album: Some(album.into()),
                album_artist: Some("Artist".into()),
                track_number: Some(number),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Albums;
        view.rebuild();

        view.select_album(0, true, false, false);
        view.select_album(1, true, false, false);
        assert_eq!(view.selected_album_count(), 2);
        assert_eq!(
            view.selected_tracks(),
            vec![TrackId(1), TrackId(2), TrackId(3), TrackId(4)]
        );

        view.select_album(1, false, false, true);
        assert_eq!(
            view.selected_album_count(),
            2,
            "right-click keeps a selected group"
        );

        view.selection.clear();
        view.select_album(0, false, false, false);
        view.select_album(1, false, false, true);
        assert_eq!(view.selected_album_count(), 1);
        assert_eq!(view.selected_tracks(), vec![TrackId(3), TrackId(4)]);

        view.selection.clear();
        view.select_album(0, false, false, false);
        assert_eq!(view.selected_tracks(), vec![TrackId(1), TrackId(2)]);
        view.select_album(1, false, true, false);
        assert_eq!(
            view.selected_album_count(),
            2,
            "shift extends by whole albums"
        );
    }

    #[test]
    fn albums_within_an_artist_follow_release_year() {
        let mut library = eternal_core::Library::new();
        for (id, album, year) in [
            (1, "Later Alphabetically", Some(2024)),
            (2, "Earlier Alphabetically", Some(2019)),
            (3, "No Year", None),
        ] {
            library.add_track(eternal_core::Track {
                track_id: TrackId(id),
                album: Some(album.into()),
                album_artist: Some("Artist".into()),
                year,
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Albums;
        view.rebuild();
        let groups = view.album_groups();
        assert_eq!(
            groups
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Earlier Alphabetically", "Later Alphabetically", "No Year"],
        );
        assert_eq!(groups[0].year, Some(2019));
        assert_eq!(groups[2].year, None);
    }

    #[test]
    fn album_groups_and_album_queues_stop_at_the_album_boundary() {
        let mut library = Library::new();
        let path =
            format!("file:{}", std::env::current_exe().unwrap().display()).replace('%', "%25");
        for (id, name, album, track_number) in [
            (1, "One", "First Album", 1),
            (2, "Two", "First Album", 2),
            (3, "Three", "Second Album", 1),
        ] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                album: Some(album.into()),
                album_artist: Some("Artist".into()),
                disc_number: Some(1),
                track_number: Some(track_number),
                path: Some(path.clone()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Albums;
        view.rebuild();
        let groups = view.album_groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].title, "First Album");
        assert_eq!(groups[0].rows, [0, 1]);
        assert_eq!(groups[1].title, "Second Album");
        assert_eq!(view.select_album_tracks(0), Some(0));
        assert_eq!(view.selected_tracks(), [TrackId(1), TrackId(2)]);
        assert_eq!(view.select_album_tracks(1), Some(2));
        assert_eq!(view.selected_tracks(), [TrackId(3)]);
        let (queue, selected) = view.queue_for_rows(&groups[0].rows, 1).unwrap();
        assert_eq!(selected, 1);
        assert_eq!(
            queue
                .iter()
                .map(|item| item.track_id.unwrap())
                .collect::<Vec<_>>(),
            [TrackId(1), TrackId(2)]
        );
    }

    #[test]
    fn album_groups_order_all_credits_by_disc_and_track() {
        let mut library = Library::new();
        for (id, name, artist, disc_number, track_number) in [
            (1, "First", "Artist feat. Guest", 1, 1),
            (2, "Second", "Artist", 1, 2),
            (3, "Third", "Artist;Co-artist", 2, 1),
        ] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                artist: Some(artist.into()),
                album: Some("Same Album".into()),
                album_artist: Some("Artist".into()),
                disc_number: Some(disc_number),
                track_number: Some(track_number),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.library = library;
        // Simulate an imported/source order with track 1 at the end.
        view.visible = vec![TrackId(2), TrackId(3), TrackId(1)];
        let groups = view.album_groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].rows, [2, 0, 1]);
        assert_eq!(groups[0].track_ids, [TrackId(1), TrackId(2), TrackId(3)]);
    }

    #[test]
    fn genres_view_groups_tracks_in_genre_album_order() {
        let mut library = Library::new();
        for (id, name, genre, album) in [
            (1, "Pop B", "Pop", "Second"),
            (2, "Rock", "Rock", "First"),
            (3, "Pop A", "Pop", "First"),
        ] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                genre: Some(genre.into()),
                album: Some(album.into()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Genres;
        view.rebuild();
        assert_eq!(view.genre_count(), 2);
        assert_eq!(view.visible, [TrackId(3), TrackId(1), TrackId(2)]);
    }

    #[test]
    fn column_browser_narrows_downstream_columns_and_preserves_order() {
        let mut library = Library::new();
        for (id, name, genre, artist, album) in [
            (1, "One", Some("Rock"), "Alpha", "First"),
            (2, "Two", Some("Rock"), "Alpha", "Second"),
            (3, "Three", Some("Pop"), "Beta", "Third"),
            (4, "Four", None, "Gamma", "Fourth"),
        ] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                genre: genre.map(str::to_owned),
                artist: Some(artist.into()),
                album: Some(album.into()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Songs;
        view.column_browser = true;
        view.rebuild();
        assert_eq!(
            view.browser_genres
                .iter()
                .map(|choice| (choice.label.as_str(), choice.count))
                .collect::<Vec<_>>(),
            [("All", 4), ("Pop", 1), ("Rock", 2)]
        );
        assert_eq!(
            view.browser_artists
                .iter()
                .map(|choice| (choice.label.as_str(), choice.count))
                .collect::<Vec<_>>(),
            [("All", 4), ("Alpha", 2), ("Beta", 1), ("Gamma", 1)]
        );

        view.browser_genre = Some("rock".into());
        view.browser_artist = None;
        view.browser_album = None;
        view.rebuild();
        assert_eq!(view.visible, [TrackId(1), TrackId(2)]);
        assert_eq!(
            view.browser_albums
                .iter()
                .map(|choice| (choice.label.as_str(), choice.count))
                .collect::<Vec<_>>(),
            [("All", 2), ("First", 1), ("Second", 1)]
        );

        view.browser_artist = Some("alpha".into());
        view.browser_album = Some("second".into());
        view.rebuild();
        assert_eq!(view.visible, [TrackId(2)]);
    }

    #[test]
    fn lead_artists_only_uses_the_first_primary_credit() {
        let mut library = Library::new();
        for (id, artist, album) in [
            (1, "Alpha feat. Beta", "First"),
            (2, "Alpha;Beta", "Second"),
            (3, "Beta", "Third"),
        ] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                artist: Some(artist.into()),
                album: Some(album.into()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Songs;
        view.column_browser = true;
        view.rebuild();
        assert_eq!(
            view.browser_artists
                .iter()
                .map(|choice| (choice.label.as_str(), choice.count))
                .collect::<Vec<_>>(),
            [
                ("All", 3),
                ("Alpha feat. Beta", 1),
                ("Alpha;Beta", 1),
                ("Beta", 1),
            ]
        );

        view.browser_lead_artists_only = true;
        view.rebuild();
        assert_eq!(
            view.browser_artists
                .iter()
                .map(|choice| (choice.label.as_str(), choice.count))
                .collect::<Vec<_>>(),
            [("All", 3), ("Alpha", 2), ("Beta", 1)]
        );
        view.browser_artist = Some("alpha".into());
        view.rebuild();
        assert_eq!(view.visible, [TrackId(1), TrackId(2)]);
    }

    #[test]
    fn lead_artists_only_collapses_and_collaborations_with_a_known_lead() {
        let mut library = Library::new();
        for (id, artist) in [
            (1, "Âme"),
            (2, "Âme and Matthew Herbert"),
            (3, "Âme and Gudrun Gut"),
            (4, "Florence and the Machine"),
        ] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                artist: Some(artist.into()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Songs;
        view.column_browser = true;
        view.browser_lead_artists_only = true;
        view.rebuild();
        assert_eq!(
            view.browser_artists
                .iter()
                .map(|choice| (choice.label.as_str(), choice.count))
                .collect::<Vec<_>>(),
            [("All", 4), ("Âme", 3), ("Florence and the Machine", 1),]
        );
        view.browser_artist = Some("âme".into());
        view.rebuild();
        assert_eq!(view.visible, [TrackId(1), TrackId(2), TrackId(3)]);
    }

    #[test]
    fn artist_sort_keeps_collaborations_with_the_lead_artist_and_album_order() {
        let mut library = Library::new();
        for (id, artist, album, track_number) in [
            (1, "Demi Lovato", "Confident", 1),
            (2, "Demi Lovato feat. Iggy Azalea", "Confident", 2),
            (3, "Demi Lovato", "Tell Me You Love Me", 1),
            (4, "Demi Lovato feat. Lil Wayne", "Tell Me You Love Me", 2),
        ] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                artist: Some(artist.into()),
                album: Some(album.into()),
                track_number: Some(track_number),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Songs;
        view.sort_column = 4;
        view.sort_ascending = true;
        view.rebuild();
        assert_eq!(
            view.visible,
            [TrackId(1), TrackId(2), TrackId(3), TrackId(4)]
        );
    }

    #[test]
    fn optional_browser_columns_and_album_artists_narrow_the_rows() {
        let mut library = Library::new();
        for (id, genre, artist, album_artist, composer, grouping) in [
            (
                1,
                "Rock",
                "Performer A",
                "Album Artist A",
                "Composer X",
                "Group One",
            ),
            (
                2,
                "Rock",
                "Performer B",
                "Album Artist A",
                "Composer X",
                "Group Two",
            ),
            (
                3,
                "Pop",
                "Performer C",
                "Album Artist C",
                "Composer Y",
                "Group One",
            ),
        ] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(format!("Track {id}")),
                genre: Some(genre.into()),
                artist: Some(artist.into()),
                album_artist: Some(album_artist.into()),
                composer: Some(composer.into()),
                grouping: Some(grouping.into()),
                album: Some("Album".into()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Songs;
        view.column_browser = true;
        view.browser_show_composers = true;
        view.browser_show_groupings = true;
        view.rebuild();
        assert_eq!(
            view.browser_composers
                .iter()
                .map(|choice| (choice.label.as_str(), choice.count))
                .collect::<Vec<_>>(),
            [("All", 3), ("Composer X", 2), ("Composer Y", 1)]
        );
        assert_eq!(
            view.browser_groupings
                .iter()
                .map(|choice| (choice.label.as_str(), choice.count))
                .collect::<Vec<_>>(),
            [("All", 3), ("Group One", 2), ("Group Two", 1)]
        );

        view.browser_composer = Some("composer x".into());
        view.rebuild();
        assert_eq!(view.visible, [TrackId(1), TrackId(2)]);
        view.browser_show_composers = false;
        view.rebuild();
        assert_eq!(view.visible.len(), 3, "hidden columns do not filter");

        view.browser_use_album_artists = true;
        view.rebuild();
        assert_eq!(
            view.browser_artists
                .iter()
                .map(|choice| choice.label.as_str())
                .collect::<Vec<_>>(),
            ["All", "Album Artist A", "Album Artist C"]
        );
    }

    #[test]
    fn group_compilations_puts_the_compilations_entry_first_in_artists() {
        let mut library = Library::new();
        library.add_track(Track {
            track_id: TrackId(1),
            name: Some("Ordinary".into()),
            artist: Some("Artist A".into()),
            album: Some("Album".into()),
            ..Default::default()
        });
        let mut compilation = Track {
            track_id: TrackId(2),
            name: Some("Compilation".into()),
            artist: Some("Artist B".into()),
            album: Some("Mixed Album".into()),
            ..Default::default()
        };
        compilation.media.compilation = Some(true);
        library.add_track(compilation);
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Songs;
        view.column_browser = true;
        view.browser_group_compilations = true;
        view.rebuild();
        assert_eq!(
            view.browser_artists
                .iter()
                .map(|choice| choice.label.as_str())
                .collect::<Vec<_>>(),
            ["All", "Compilations", "Artist A"]
        );
        view.browser_artist = Some("compilations".into());
        view.rebuild();
        assert_eq!(view.visible, [TrackId(2)]);
    }

    #[test]
    fn presentation_switch_keeps_playlist_occurrences_and_queue_scope() {
        let mut library = Library::new();
        let path =
            format!("file:{}", std::env::current_exe().unwrap().display()).replace('%', "%25");
        for (id, name) in [(1, "Alpha"), (2, "Beta"), (3, "Gamma")] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                path: Some(path.clone()),
                ..Default::default()
            });
        }
        let occurrences = vec![TrackId(2), TrackId(1), TrackId(2)];
        library.add_playlist(Playlist {
            playlist_id: PlaylistId(7),
            persistent_id: None,
            name: "Repeated".into(),
            visible: true,
            distinguished_kind: None,
            pinned: false,
            membership: Membership::Explicit(occurrences.clone()),
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.selected_source = 1;
        view.rebuild();
        assert_eq!(view.visible, occurrences);
        view.presentation = LibraryPresentation::Songs;
        view.rebuild();
        assert_eq!(view.title(), "Music");
        assert_eq!(view.visible, [TrackId(1), TrackId(2), TrackId(3)]);
        assert_eq!(view.queue_for(0).unwrap().len(), 3);
        assert_eq!(
            view.selected_source, 1,
            "the playlist to return to is retained"
        );
        view.presentation = LibraryPresentation::Playlists;
        view.rebuild();
        assert_eq!(view.title(), "Repeated");
        assert_eq!(view.visible, occurrences);
        assert_eq!(
            view.queue_for(2)
                .unwrap()
                .iter()
                .map(|q| q.track_id.unwrap())
                .collect::<Vec<_>>(),
            occurrences
        );
        view.query = "Beta".into();
        view.rebuild();
        assert_eq!(view.visible, [TrackId(2), TrackId(2)]);
        view.presentation = LibraryPresentation::Songs;
        view.rebuild();
        assert_eq!(view.visible, [TrackId(2)]);
    }

    #[test]
    fn only_implemented_presentations_can_be_selected() {
        assert_eq!(
            LibraryPresentation::from_tab(0),
            Some(LibraryPresentation::Songs)
        );
        assert_eq!(
            LibraryPresentation::from_tab(1),
            Some(LibraryPresentation::Albums)
        );
        assert_eq!(
            LibraryPresentation::from_tab(2),
            Some(LibraryPresentation::Artists)
        );
        assert_eq!(
            LibraryPresentation::from_tab(3),
            Some(LibraryPresentation::Genres)
        );
        assert_eq!(
            LibraryPresentation::from_tab(4),
            Some(LibraryPresentation::Playlists)
        );
        for index in [-1, 5] {
            assert_eq!(LibraryPresentation::from_tab(index), None);
        }
        for saved in [None, Some("unknown")] {
            assert_eq!(
                LibraryPresentation::from_saved(saved),
                LibraryPresentation::Playlists
            );
        }
        assert_eq!(
            LibraryPresentation::from_saved(Some("albums")),
            LibraryPresentation::Albums
        );
        assert_eq!(
            LibraryPresentation::from_saved(Some("artists")),
            LibraryPresentation::Artists
        );
        assert_eq!(
            LibraryPresentation::from_saved(Some("genres")),
            LibraryPresentation::Genres
        );
        for presentation in [
            LibraryPresentation::Songs,
            LibraryPresentation::Albums,
            LibraryPresentation::Artists,
            LibraryPresentation::Genres,
            LibraryPresentation::Playlists,
        ] {
            assert_eq!(
                LibraryPresentation::from_saved(Some(presentation.saved())),
                presentation
            );
        }
    }

    #[test]
    fn starting_mid_playlist_keeps_all_visible_rows_in_order() {
        let mut library = Library::new();
        // Queue construction only requires an existing local file; no decoding.
        let path =
            format!("file:{}", std::env::current_exe().unwrap().display()).replace('%', "%25");
        for (id, name) in [(100, "Alpha"), (900, "Beta")] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                path: Some(path.clone()),
                ..Default::default()
            });
        }
        let mut view = LibraryView::default();
        view.replace(library);
        view.visible = vec![TrackId(900), TrackId(100), TrackId(900)];
        let queue = view.queue_for(1).unwrap();
        assert_eq!(
            queue
                .iter()
                .map(|item| item.track_id.unwrap())
                .collect::<Vec<_>>(),
            view.visible
        );
        view.query = "Beta".into();
        view.rebuild();
        assert_eq!(view.queue_for(0).unwrap().len(), 1);
        assert!(view.queue_for(1).is_err());
    }

    #[test]
    fn sorting_orders_the_visible_rows_and_missing_values_lag() {
        let mut library = Library::new();
        let make = |id: u64, name: &str, artist: Option<&str>, plays: Option<u32>| Track {
            track_id: TrackId(id),
            name: Some(name.into()),
            artist: artist.map(str::to_owned),
            play_count: plays,
            ..Default::default()
        };
        library.add_track(make(1, "Bravo", Some("Zed"), Some(2)));
        library.add_track(make(2, "alpha", None, None));
        library.add_track(make(3, "Charlie", Some("Abel"), Some(9)));
        let mut view = LibraryView::default();
        view.replace(library);
        view.presentation = LibraryPresentation::Songs;
        assert_eq!(
            view.visible,
            vec![TrackId(1), TrackId(2), TrackId(3)],
            "library order"
        );

        view.sort_column = 2; // Name
        view.sort_ascending = true;
        view.apply_sort();
        assert_eq!(
            view.visible,
            vec![TrackId(2), TrackId(1), TrackId(3)],
            "names compare case-insensitively: alpha, Bravo, Charlie"
        );

        view.sort_ascending = false;
        view.apply_sort();
        assert_eq!(view.visible, vec![TrackId(3), TrackId(1), TrackId(2)]);

        view.sort_column = 4; // Artist
        view.sort_ascending = true;
        view.apply_sort();
        assert_eq!(
            view.visible,
            vec![TrackId(3), TrackId(1), TrackId(2)],
            "Abel, Zed, then the track with no artist"
        );

        view.sort_column = 8; // Plays
        view.sort_ascending = false;
        view.apply_sort();
        assert_eq!(
            view.visible,
            vec![TrackId(3), TrackId(1), TrackId(2)],
            "descending plays: 9, 2, then the track with no count"
        );

        view.sort_column = 0;
        view.rebuild();
        assert_eq!(
            view.visible,
            vec![TrackId(1), TrackId(2), TrackId(3)],
            "clearing the sort returns to the library's own order"
        );
    }

    #[test]
    fn album_artist_composer_and_year_are_sortable_table_columns() {
        assert_eq!(SortColumn::from_index(9), Some(SortColumn::AlbumArtist));
        assert_eq!(SortColumn::from_index(10), Some(SortColumn::Composer));
        assert_eq!(SortColumn::from_index(11), Some(SortColumn::Year));

        let earlier = Track {
            album_artist: Some("Album Artist".into()),
            composer: Some("Composer".into()),
            year: Some(1999),
            ..Default::default()
        };
        let later = Track {
            album_artist: Some("Album Artist".into()),
            composer: Some("Composer".into()),
            year: Some(2024),
            ..Default::default()
        };
        assert_eq!(
            SortColumn::Year.compare(&earlier, &later),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            SortColumn::AlbumArtist.compare(&earlier, &later),
            std::cmp::Ordering::Equal
        );
        assert_eq!(
            SortColumn::Composer.compare(&earlier, &later),
            std::cmp::Ordering::Equal
        );
    }

    #[test]
    fn search_folds_accented_latin_names() {
        assert_eq!(search_text("\u{00c2}me"), "ame");
        assert_eq!(search_text("Bj\u{00f6}rk"), "bjork");
        assert_eq!(search_text("Ame"), "ame");
        assert_eq!(search_text("$ana"), "sana");
        assert_eq!(search_text("أَحْمَد"), "احمد");
        assert_eq!(search_text("شُـلْحَة"), "شلحه");
        assert_eq!(search_text("ＡＢＣ"), "abc");
    }

    #[test]
    fn stylized_s_artist_sorts_after_aespa_not_before_it() {
        let track = |artist: &str| Track {
            artist: Some(artist.into()),
            ..Default::default()
        };
        let stylized = track("$ana");
        let aespa = track("aespa");
        let zed = track("Zed");
        assert_eq!(sort_text("$ana"), "sana");
        assert_eq!(
            SortColumn::Artist.compare(&aespa, &stylized),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            SortColumn::Artist.compare(&stylized, &zed),
            std::cmp::Ordering::Less
        );
    }

    #[test]
    fn accented_latin_names_sort_with_their_base_letter() {
        let track = |artist: &str| Track {
            artist: Some(artist.into()),
            ..Default::default()
        };
        let ame = track("Âme");
        let aardvark = track("Aardvark");
        let bicep = track("Bicep");
        assert_eq!(sort_text("Âme"), "ame");
        assert_eq!(sort_text("Björk"), "bjork");
        assert_eq!(
            SortColumn::Artist.compare(&ame, &bicep),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            SortColumn::Artist.compare(&ame, &aardvark),
            std::cmp::Ordering::Greater
        );
    }

    #[test]
    fn smart_views_use_the_imported_cache_without_recomputing_rules() {
        let mut library = Library::new();
        library.add_track(Track {
            track_id: TrackId(42),
            name: Some("Cached".into()),
            ..Default::default()
        });
        library.add_playlist(Playlist {
            playlist_id: PlaylistId(7),
            persistent_id: None,
            name: "Smart".into(),
            visible: true,
            distinguished_kind: None,
            pinned: false,
            membership: Membership::Smart {
                criteria: eternal_core::SmartCriteria {
                    root: eternal_core::Rule::Unsupported("unverified rule".into()),
                    limit: None,
                    imported: None,
                },
                cached: vec![TrackId(42), TrackId(42)],
            },
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.selected_source = 1;
        view.rebuild();
        assert_eq!(view.visible, [TrackId(42), TrackId(42)]);
    }
    #[test]
    fn imported_order_duplicates_and_sparse_ids_survive_filtering() {
        let mut library = Library::new();
        for (id, name) in [(100, "Alpha"), (900, "Beta")] {
            library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                ..Default::default()
            });
        }
        library.add_playlist(Playlist {
            playlist_id: PlaylistId(88),
            persistent_id: None,
            name: "Ordered".into(),
            visible: true,
            distinguished_kind: None,
            pinned: false,
            membership: Membership::Explicit(vec![
                TrackId(900),
                TrackId(100),
                TrackId(900),
                TrackId(999),
            ]),
        });
        let mut view = LibraryView::default();
        view.replace(library);
        view.selected_source = 1;
        view.rebuild();
        assert_eq!(view.visible, [TrackId(900), TrackId(100), TrackId(900)]);
        view.query = "BETA".into();
        view.rebuild();
        assert_eq!(view.visible, [TrackId(900), TrackId(900)]);
        assert!(view
            .queue_for(0)
            .unwrap_err()
            .to_string()
            .contains("No local file"));
        assert!(view.queue_for(4).is_err());
    }

    #[test]
    fn playlist_sort_is_separate_from_the_library_sort() {
        let mut view = LibraryView::default();
        view.presentation = LibraryPresentation::Playlists;
        for (id, name) in [(1, "C"), (2, "A"), (3, "B")] {
            view.library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                ..Default::default()
            });
        }
        view.visible = vec![TrackId(1), TrackId(2), TrackId(3)];
        view.sort_column = 2;
        view.sort_ascending = true;
        view.apply_sort();
        assert_eq!(view.visible, vec![TrackId(1), TrackId(2), TrackId(3)]);
        view.playlist_sort_column = 2;
        view.playlist_sort_ascending = true;
        view.apply_sort();
        assert_eq!(view.visible, vec![TrackId(2), TrackId(3), TrackId(1)]);
        view.reset_playlist_sort();
        assert_eq!(view.effective_sort_column(), 0);
    }

    #[test]
    fn the_missing_view_lists_only_unavailable_entries_from_every_source() {
        let mut view = LibraryView::default();
        for (id, name) in [(1, "Gone"), (2, "Here"), (3, "Offline")] {
            view.library.add_track(Track {
                track_id: TrackId(id),
                name: Some(name.into()),
                ..Default::default()
            });
        }
        view.set_track_availability(TrackId(1), crate::availability::State::Gone);
        view.set_track_availability(TrackId(2), crate::availability::State::Available);
        view.set_track_availability(TrackId(3), crate::availability::State::Offline);
        view.missing_only = true;
        view.rebuild();
        assert_eq!(view.visible, vec![TrackId(1), TrackId(3)]);
        assert_eq!(view.missing_count(), 2);
    }
}
