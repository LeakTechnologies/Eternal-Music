//! Eternal library domain model.
//!
//! Mirrors iTunes 11 semantics. Optional fields are preserved as absence rather than
//! coerced to defaults, because the iTunes XML is sparse and an import must not
//! invent data.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Rating scale used by iTunes: 0..=100.
pub type Rating = u8;

/// Milliseconds since the Unix epoch.
///
/// Rating writes carry this timestamp so offline edits from several devices can
/// be merged without letting an older event overwrite a newer one.
pub fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

/// Sparse, non-contiguous identifier. iTunes allocates these from a rolling counter
/// and never reuses them, so a `Vec` indexed by `TrackId` would be wrong.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct TrackId(pub u64);

impl std::fmt::Display for TrackId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Stable 64-bit identity that survives re-import, library moves and renames.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct PersistentId(pub u64);

/// An alternate presentation title for a track. The canonical title stays
/// untouched; aliases carry their own language tag and kind so a translation,
/// romanization or alternate-script title can be displayed optionally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleAlias {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub language: String,
    #[serde(default = "default_title_alias_kind")]
    pub kind: String,
    #[serde(default = "default_title_alias_source")]
    pub source: String,
}

fn default_title_alias_kind() -> String {
    "translation".to_owned()
}

fn default_title_alias_source() -> String {
    "manual".to_owned()
}

impl Default for TitleAlias {
    fn default() -> Self {
        Self {
            title: String::new(),
            language: "und".to_owned(),
            kind: default_title_alias_kind(),
            source: default_title_alias_source(),
        }
    }
}

/// Validate, trim and deduplicate alternate titles before they reach storage.
pub fn normalize_title_aliases(aliases: &[TitleAlias]) -> Result<Vec<TitleAlias>, String> {
    if aliases.len() > 16 {
        return Err("At most 16 alternate titles can be stored for one track.".into());
    }
    let mut normalized = Vec::new();
    for alias in aliases {
        let title = alias.title.trim();
        if title.is_empty() {
            continue;
        }
        if title.chars().count() > 500 {
            return Err("Alternate title is too long.".into());
        }
        let language = {
            let value = alias.language.trim();
            if value.is_empty() {
                "und"
            } else {
                value
            }
        };
        if language.len() > 32
            || !language
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err(
                "Language must be a BCP 47 tag such as en, ar, ar-Latn, ja or zh-Hant.".into(),
            );
        }
        let kind = match alias.kind.trim().to_ascii_lowercase().as_str() {
            "" | "translation" | "translate" => "translation",
            "romanization" | "transliteration" => "romanization",
            "alias" | "alternate" | "alternate_script" | "alternate-script" => "alias",
            _ => {
                return Err(
                    "Alternate title kind must be translation, romanization or alias.".into(),
                )
            }
        };
        let source = {
            let value = alias.source.trim();
            if value.is_empty() {
                "manual"
            } else {
                value
            }
        };
        if source.chars().count() > 64 {
            return Err("Alternate title source is too long.".into());
        }
        let duplicate = normalized.iter().any(|existing: &TitleAlias| {
            existing.title.eq_ignore_ascii_case(title)
                && existing.language.eq_ignore_ascii_case(language)
                && existing.kind.eq_ignore_ascii_case(kind)
        });
        if duplicate {
            continue;
        }
        normalized.push(TitleAlias {
            title: title.to_owned(),
            language: language.to_owned(),
            kind: kind.to_owned(),
            source: source.to_owned(),
        });
    }
    Ok(normalized)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Track {
    pub track_id: TrackId,
    pub persistent_id: Option<PersistentId>,

    // Naming / metadata
    pub name: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    /// Optional display aliases (translation, romanization, alternate script).
    #[serde(default)]
    pub alternate_titles: Vec<TitleAlias>,
    // Explicit XML sort overrides; absence differs from an empty override.
    // Selection fallback and collation still require the REA ordering audit.
    pub sort_name: Option<String>,
    pub sort_artist: Option<String>,
    pub sort_album: Option<String>,
    pub sort_album_artist: Option<String>,
    pub sort_composer: Option<String>,
    pub genre: Option<String>,
    pub composer: Option<String>,
    pub comment: Option<String>,
    pub grouping: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<i32>,
    /// Release date in ISO form (`YYYY`, `YYYY-MM` or `YYYY-MM-DD`). Kept
    /// separate from the year-only XML field so precision is never invented;
    /// rolling freshness rules require full-day precision.
    #[serde(default)]
    pub release_date: Option<String>,
    /// Explicit-lyrics classification. `None` means unknown and must never be
    /// presented as clean; `Some(false)` is an explicit clean classification.
    #[serde(default)]
    pub explicit: Option<bool>,

    /// Container/codec description, e.g. "FLAC audio file".
    pub kind: Option<String>,
    pub track_type: Option<String>,
    #[serde(default)]
    pub media: crate::media::MediaMetadata,

    // Audio properties
    pub path: Option<String>,
    pub size_bytes: Option<u64>,
    /// Milliseconds, matching the iTunes XML `Total Time` field.
    pub duration_ms: Option<u64>,
    /// Kilobits per second, matching the iTunes XML `Bit Rate` field.
    pub bit_rate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u16>,
    pub channels: Option<u16>,

    // Dates. iTunes stores these as ISO-8601 with timezone offsets.
    pub date_added: Option<String>,
    pub date_modified: Option<String>,
    pub play_date_utc: Option<String>,
    /// Stamped when a track is advanced past inside its first seconds.
    ///
    /// Unlike the play date, the library XML carries this under the bare key
    /// `Skip Date` while still writing a UTC value, and a track that has never
    /// been skipped carries no such key at all.
    #[serde(default)]
    pub skip_date_utc: Option<String>,

    // Engagement
    pub play_count: Option<u32>,
    /// How many times the track has been advanced past inside its first
    /// seconds. Moves only together with [`Track::skip_date_utc`].
    #[serde(default)]
    pub skip_count: Option<u32>,
    pub rating: Option<Rating>,
    /// Imported computed-rating state; manual edits explicitly clear this flag.
    #[serde(default)]
    pub rating_computed: Option<bool>,
    /// When the manual rating last changed, in Unix epoch milliseconds.
    ///
    /// Absent for ratings imported from files or older libraries that carry no
    /// timestamp; the next timestamped edit fills it in.
    #[serde(default)]
    pub rating_updated_at: Option<u64>,
    pub album_rating: Option<Rating>,

    // Folder bookkeeping, retained because the XML carries it.
    pub file_folder_count: Option<u32>,
    pub library_folder_count: Option<u32>,

    pub artwork_count: Option<u32>,
}

impl Track {
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or("(unknown)")
    }

    pub fn display_artist(&self) -> &str {
        self.artist.as_deref().unwrap_or("Unknown Artist")
    }

    pub fn display_album(&self) -> &str {
        self.album.as_deref().unwrap_or("Unknown Album")
    }

    /// True when the track points at a resolvable file on disk.
    pub fn has_media(&self) -> bool {
        self.path.is_some()
    }
}

/// How a metadata edit changes the explicit-lyrics classification.
///
/// A full-track edit from Get Info always sends one of the three concrete
/// states; shared edits such as Album Info leave the per-track classification
/// untouched.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExplicitEdit {
    #[default]
    Unchanged,
    Unknown,
    Explicit,
    Clean,
}

/// A library-only metadata edit. File tags are deliberately not touched here;
/// the caller decides whether a later explicit tag-write pass is appropriate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackMetadataEdit {
    pub name: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub composer: Option<String>,
    pub grouping: Option<String>,
    pub comment: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub compilation: Option<bool>,
    pub explicit: ExplicitEdit,
    /// `Some` replaces the alternate-title list; `None` leaves it untouched.
    pub alternate_titles: Option<Vec<TitleAlias>>,
}

/// A recovered location for a track whose file moved. Only the fields that
/// describe the file itself are carried; titles, credits, ratings, play
/// history and playlist membership stay with the existing library entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackRelink {
    pub id: TrackId,
    /// The file location in the library's own URL form.
    pub location: String,
    pub size_bytes: Option<u64>,
    pub duration_ms: Option<u64>,
    pub bit_rate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u16>,
    pub channels: Option<u16>,
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlaylistId(pub u64);

/// How a playlist's membership is decided.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Membership {
    /// Explicit, ordered track list authored by the user.
    Explicit(Vec<TrackId>),
    /// Derived from a predicate tree. `cached` is invalidated by library revision.
    Smart {
        criteria: SmartCriteria,
        cached: Vec<TrackId>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub playlist_id: PlaylistId,
    pub persistent_id: Option<u64>,
    pub name: String,
    pub visible: bool,
    /// iTunes' built-in classification; `None` for user playlists.
    pub distinguished_kind: Option<i64>,
    /// Eternal-native pin/favourite flag. Pinned explicit and smart playlists
    /// stay visible at the top of the Playlists menu; iTunes XML never owns this.
    #[serde(default)]
    pub pinned: bool,
    pub membership: Membership,
}

// ---------------------------------------------------------------------------
// Smart playlists
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    Podcast,
    MediaKind,
    Checked,
    Name,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Composer,
    Kind,
    Comment,
    Grouping,
    TrackNumber,
    DiscNumber,
    Year,
    Rating,
    AlbumRating,
    PlayCount,
    PlayTime,
    DateAdded,
    LastPlayed,
    Size,
    BitRate,
    SampleRate,
}

impl Field {
    /// The literal key iTunes uses in its XML `Smart Criteria` payloads.
    pub fn itunes_key(self) -> &'static str {
        match self {
            Field::Podcast => "Podcast",
            Field::MediaKind => "Media Kind",
            Field::Checked => "Checked",
            Field::Name => "Name",
            Field::Artist => "Artist",
            Field::Album => "Album",
            Field::AlbumArtist => "Album Artist",
            Field::Genre => "Genre",
            Field::Composer => "Composer",
            Field::Kind => "Kind",
            Field::Comment => "Comment",
            Field::Grouping => "Grouping",
            Field::TrackNumber => "Track Number",
            Field::DiscNumber => "Disc Number",
            Field::Year => "Year",
            Field::Rating => "Rating",
            Field::AlbumRating => "Album Rating",
            Field::PlayCount => "Play Count",
            Field::PlayTime => "Total Time",
            Field::DateAdded => "Date Added",
            Field::LastPlayed => "Last Played",
            Field::Size => "Size",
            Field::BitRate => "Bit Rate",
            Field::SampleRate => "Sample Rate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operator {
    Is,
    IsNot,
    Contains,
    DoesNotContain,
    BeginsWith,
    EndsWith,
    LessThan,
    GreaterThan,
    /// iTunes' "is in the range" for numeric fields.
    InRange,
    InLast,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Str(String),
    Int(i64),
    /// Inclusive range for `InRange`.
    Range(i64, i64),
    Bool(bool),
}

/// One predicate against a single field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub field: Field,
    pub operator: Operator,
    pub value: Value,
}

/// Boolean combination, mirroring iTunes' nested rule groups.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Rule {
    Condition(Condition),
    /// `Any` is OR, `All` is AND.
    Any(Vec<Rule>),
    All(Vec<Rule>),
    Not(Box<Rule>),
    /// A nested Smart Playlist referenced by name, as iTunes allows.
    Playlist(String),
    /// Eternal-native extension: tracks whose full release date falls within
    /// the rolling calendar-month window ending today (UTC). Imported iTunes
    /// criteria never produce this variant.
    ReleaseWithinMonths {
        months: u32,
    },
    /// Retained rather than interpreted as an empty, match-all rule.
    Unsupported(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartCriteria {
    pub root: Rule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<crate::smart_limits::SmartLimit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported: Option<ImportedSmartCriteria>,
}

/// Original binary data and a readable interpretation, independent of playlist names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedSmartCriteria {
    pub smart_info: Vec<u8>,
    pub smart_criteria: Vec<u8>,
    pub decoded: Option<serde_json::Value>,
    pub live_update: bool,
    pub only_checked: bool,
    /// A nonempty list prevents refresh and preserves iTunes' cached membership.
    pub diagnostics: Vec<String>,
}

// ---------------------------------------------------------------------------
// Library
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Library {
    /// Monotonic counter; bumped on every mutation to invalidate smart caches.
    pub revision: u64,
    pub tracks: BTreeMap<TrackId, Track>,
    pub playlists: BTreeMap<PlaylistId, Playlist>,
    pub library_persistent_id: Option<u64>,
    pub music_folder: Option<String>,
}

impl Library {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_track(&mut self, track: Track) -> TrackId {
        self.revision += 1;
        let id = track.track_id;
        self.tracks.insert(id, track);
        id
    }

    pub fn add_playlist(&mut self, playlist: Playlist) -> PlaylistId {
        self.revision += 1;
        let id = playlist.playlist_id;
        self.playlists.insert(id, playlist);
        id
    }

    /// Check or uncheck a track, the way iTunes' checkbox does.
    ///
    /// The original refreshes its smart playlists after a checked-state change,
    /// so the library's revision moves: the revision is what tells a host that
    /// the cached memberships are stale.
    pub fn set_track_checked(&mut self, id: TrackId, checked: bool) -> Result<(), String> {
        let track = self
            .tracks
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown track {id}"))?;
        track.media.disabled = Some(!checked);
        self.revision += 1;
        Ok(())
    }

    /// Point existing library entries at recovered files.
    ///
    /// The whole set is validated before the first entry moves, so a batch that
    /// names an unknown track or an empty location cannot leave a half-relinked
    /// library behind. Identity is deliberately preserved: the persistent id,
    /// title, credits, ratings, play and skip history and playlist membership
    /// all stay with the entry. Only the file's own path and technical fields
    /// change.
    pub fn relink_tracks(&mut self, edits: &[TrackRelink]) -> Result<(), String> {
        for edit in edits {
            if edit.location.trim().is_empty() {
                return Err(format!("Track {} has no location to relink to", edit.id));
            }
            if !self.tracks.contains_key(&edit.id) {
                return Err(format!("Unknown track {}", edit.id));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        for edit in edits {
            let Some(track) = self.tracks.get_mut(&edit.id) else {
                continue;
            };
            track.path = Some(edit.location.clone());
            if let Some(value) = edit.size_bytes {
                track.size_bytes = Some(value);
            }
            if let Some(value) = edit.duration_ms {
                track.duration_ms = Some(value);
            }
            if let Some(value) = edit.bit_rate_kbps {
                track.bit_rate_kbps = Some(value);
            }
            if let Some(value) = edit.sample_rate_hz {
                track.sample_rate_hz = Some(value);
            }
            if let Some(value) = edit.bit_depth {
                track.bit_depth = Some(value);
            }
            if let Some(value) = edit.channels {
                track.channels = Some(value);
            }
            if let Some(value) = &edit.kind {
                track.kind = Some(value.clone());
            }
        }
        self.revision += 1;
        Ok(())
    }

    /// Set or clear a track's rating as a fresh edit at the current time.
    ///
    /// A rating change reaches the original's updater, so the revision moves
    /// here for the same reason.
    pub fn set_track_rating(&mut self, id: TrackId, rating: Option<Rating>) -> Result<(), String> {
        let existing = self
            .track(id)
            .and_then(|track| track.rating_updated_at)
            .unwrap_or(0);
        let updated_at = now_epoch_ms().max(existing.saturating_add(1));
        self.set_track_rating_at(id, rating, updated_at).map(|_| ())
    }

    /// Apply a rating event with an explicit timestamp using newest-wins.
    ///
    /// Returns `Ok(true)` when the event was applied and the revision moved.
    /// Returns `Ok(false)` when an event with the same or newer timestamp is
    /// already recorded; equal timestamps with a different value keep the
    /// existing rating so concurrent devices converge on the same state.
    pub fn set_track_rating_at(
        &mut self,
        id: TrackId,
        rating: Option<Rating>,
        updated_at: u64,
    ) -> Result<bool, String> {
        let track = self
            .tracks
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown track {id}"))?;
        if rating.is_some_and(|value| value > 100) {
            return Err("Rating must be between 0 and 100".into());
        }
        if let Some(existing) = track.rating_updated_at {
            if updated_at <= existing {
                return Ok(false);
            }
        }
        track.rating = rating;
        track.rating_computed = Some(false);
        track.rating_updated_at = Some(updated_at);
        self.revision += 1;
        Ok(true)
    }

    /// Set or clear the album rating shared by the tracks in one album group.
    ///
    /// Album membership is a view decision, so the caller supplies the track
    /// identities. Validate the whole set first: a half-applied album rating is
    /// worse than a rejected one. The revision moves once for the edit.
    pub fn set_album_rating(
        &mut self,
        ids: &[TrackId],
        rating: Option<Rating>,
    ) -> Result<(), String> {
        if rating.is_some_and(|value| value > 100) {
            return Err("Album rating must be between 0 and 100".into());
        }
        if let Some(unknown) = ids.iter().find(|id| !self.tracks.contains_key(id)) {
            return Err(format!("Unknown track {unknown}"));
        }
        for id in ids {
            if let Some(track) = self.tracks.get_mut(id) {
                track.album_rating = rating;
            }
        }
        if !ids.is_empty() {
            self.revision += 1;
        }
        Ok(())
    }

    /// Rename a track.
    ///
    /// A title edit reaches the original's updater, so the revision moves here
    /// for the same reason.
    pub fn set_track_name(&mut self, id: TrackId, name: Option<String>) -> Result<(), String> {
        let track = self
            .tracks
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown track {id}"))?;
        track.name = name;
        self.revision += 1;
        Ok(())
    }

    /// Apply a library-only metadata edit. Returns whether anything changed.
    ///
    /// Validation happens before the first field is touched, so a bad year or
    /// number cannot leave a half-edited track in the library.
    pub fn set_track_metadata(
        &mut self,
        id: TrackId,
        edit: &TrackMetadataEdit,
    ) -> Result<bool, String> {
        if edit
            .name
            .as_deref()
            .is_some_and(|name| name.trim().is_empty())
        {
            return Err("Song name cannot be empty.".into());
        }
        if edit.track_number.is_some_and(|number| number == 0) {
            return Err("Track number must be 1 or greater.".into());
        }
        if edit.disc_number.is_some_and(|number| number == 0) {
            return Err("Disc number must be 1 or greater.".into());
        }
        let alternate_titles = edit
            .alternate_titles
            .as_ref()
            .map(|aliases| normalize_title_aliases(aliases))
            .transpose()?;
        let track = self
            .tracks
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown track {id}"))?;
        let explicit = match edit.explicit {
            ExplicitEdit::Unchanged => track.explicit,
            ExplicitEdit::Unknown => None,
            ExplicitEdit::Explicit => Some(true),
            ExplicitEdit::Clean => Some(false),
        };
        let changed = track.name != edit.name
            || track.artist != edit.artist
            || track.album != edit.album
            || track.album_artist != edit.album_artist
            || track.composer != edit.composer
            || track.grouping != edit.grouping
            || track.comment != edit.comment
            || track.genre != edit.genre
            || track.year != edit.year
            || track.track_number != edit.track_number
            || track.disc_number != edit.disc_number
            || track.media.compilation != edit.compilation
            || track.explicit != explicit
            || alternate_titles
                .as_ref()
                .is_some_and(|aliases| track.alternate_titles != *aliases);
        let old_name = track.name.clone();
        let old_artist = track.artist.clone();
        let old_album = track.album.clone();
        let old_album_artist = track.album_artist.clone();
        let old_composer = track.composer.clone();
        track.name = edit.name.clone();
        track.artist = edit.artist.clone();
        track.album = edit.album.clone();
        track.album_artist = edit.album_artist.clone();
        track.composer = edit.composer.clone();
        track.grouping = edit.grouping.clone();
        track.comment = edit.comment.clone();
        track.genre = edit.genre.clone();
        track.year = edit.year;
        track.track_number = edit.track_number;
        track.disc_number = edit.disc_number;
        track.media.compilation = edit.compilation;
        track.media.compilation_diagnostic = None;
        track.explicit = explicit;
        if let Some(aliases) = alternate_titles {
            track.alternate_titles = aliases;
        }
        // A sort override that merely mirrored the old display value should
        // follow the edit. A deliberately different custom sort stays put.
        if track.sort_name.is_some() && track.sort_name == old_name {
            track.sort_name = edit.name.clone();
        }
        if track.sort_artist.is_some() && track.sort_artist == old_artist {
            track.sort_artist = edit.artist.clone();
        }
        if track.sort_album.is_some() && track.sort_album == old_album {
            track.sort_album = edit.album.clone();
        }
        if track.sort_album_artist.is_some() && track.sort_album_artist == old_album_artist {
            track.sort_album_artist = edit.album_artist.clone();
        }
        if track.sort_composer.is_some() && track.sort_composer == old_composer {
            track.sort_composer = edit.composer.clone();
        }
        if !changed {
            return Ok(false);
        }
        self.revision += 1;
        Ok(true)
    }

    /// Remove a track from the library.
    ///
    /// The original's behaviour for a removal was not observed, so this is
    /// recorded as the contract's conservative reading: a removal changes what
    /// the rules select, so the revision moves and the cached memberships are
    /// stale. The track also leaves the explicit playlists that held it.
    pub fn remove_track(&mut self, id: TrackId) -> Result<(), String> {
        self.remove_tracks(&[id])
    }

    /// Remove several tracks in one movement.
    ///
    /// The whole set is checked first, so a selection containing one unknown
    /// identity removes nothing: a half-applied delete would leave the library
    /// in a state the operator did not ask for and could not describe.
    ///
    /// This is a *library* movement only. It never touches a file on disk -
    /// moving a file is a separate, deliberate act that the caller performs after
    /// asking - so a track that is removed and whose file is kept can be added
    /// again afterwards.
    ///
    /// Explicit playlists lose the tracks they held. A smart playlist's cached
    /// membership is left alone and its rules are not re-evaluated here; the next
    /// refresh recomputes it, which is the same treatment every other edit gets.
    pub fn remove_tracks(&mut self, ids: &[TrackId]) -> Result<(), String> {
        if let Some(unknown) = ids.iter().find(|id| !self.tracks.contains_key(id)) {
            return Err(format!("Unknown track {unknown}"));
        }
        for id in ids {
            self.tracks.remove(id);
        }
        for playlist in self.playlists.values_mut() {
            if let Membership::Explicit(items) = &mut playlist.membership {
                items.retain(|item| !ids.contains(item));
            }
        }
        self.revision += 1;
        Ok(())
    }

    /// Record a play that has finished.
    ///
    /// The original makes both movements of a completed play at the same
    /// moment, when the track *ends*: the play date is stamped with that
    /// moment and the play count moves up by one. Neither moved while the
    /// track was still playing - a track two minutes into its run still read
    /// no plays and carried no play date - and both moved together in the
    /// instant the track reached its end.
    ///
    /// The playlists that select on either follow: "Top 25 Most Played"
    /// follows the count and "Recently Played" follows the date, and the
    /// original's own updater ran at that same instant.
    pub fn record_completed_play(&mut self, id: TrackId, played_at: String) -> Result<(), String> {
        let track = self
            .tracks
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown track {id}"))?;
        track.play_date_utc = Some(played_at);
        track.play_count = Some(track.play_count.unwrap_or(0).saturating_add(1));
        self.revision += 1;
        Ok(())
    }

    /// Record a skip.
    ///
    /// The original makes both skip movements at one moment, when a track is
    /// advanced past: the skip date is stamped with that moment and the skip
    /// count moves up by one. The play date and the play count stay where they
    /// were - a skipped track is not a played one - and an advance after the
    /// track's first seconds writes nothing at all, so a host only calls this
    /// for an advance inside that window.
    pub fn record_skip(&mut self, id: TrackId, skipped_at: String) -> Result<(), String> {
        let track = self
            .tracks
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown track {id}"))?;
        track.skip_date_utc = Some(skipped_at);
        track.skip_count = Some(track.skip_count.unwrap_or(0).saturating_add(1));
        self.revision += 1;
        Ok(())
    }

    /// True when the library has changed since `revision`.
    ///
    /// A host uses this to decide that the smart memberships it holds are
    /// stale, instead of reusing a snapshot.
    pub fn changed_since(&self, revision: u64) -> bool {
        self.revision != revision
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.tracks.get(&id)
    }

    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    /// Tracks that were imported from an iTunes XML and point at real media.
    pub fn tracks_with_media(&self) -> impl Iterator<Item = &Track> {
        self.tracks.values().filter(|t| t.has_media())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_edits_follow_matching_sort_overrides_but_keep_custom_ones() {
        let mut library = Library::default();
        let id = library.add_track(Track {
            track_id: TrackId(1),
            name: Some("Old".into()),
            sort_name: Some("Old".into()),
            artist: Some("Old Artist".into()),
            sort_artist: Some("Custom Sort".into()),
            ..Default::default()
        });
        let edit = TrackMetadataEdit {
            name: Some("New".into()),
            artist: Some("New Artist".into()),
            ..Default::default()
        };
        assert!(library.set_track_metadata(id, &edit).unwrap());
        let track = library.track(id).unwrap();
        assert_eq!(track.name.as_deref(), Some("New"));
        assert_eq!(track.sort_name.as_deref(), Some("New"));
        assert_eq!(track.sort_artist.as_deref(), Some("Custom Sort"));
    }

    #[test]
    fn alternate_titles_normalize_validate_and_deduplicate() {
        let aliases = normalize_title_aliases(&[
            TitleAlias {
                title: " Whore ".into(),
                language: "EN".into(),
                kind: "translate".into(),
                source: "".into(),
            },
            TitleAlias {
                title: "whore".into(),
                language: "en".into(),
                kind: "translation".into(),
                source: "manual".into(),
            },
            TitleAlias {
                title: "Whore".into(),
                language: "en".into(),
                kind: "transliteration".into(),
                source: "manual".into(),
            },
            TitleAlias {
                title: "   ".into(),
                language: "ar".into(),
                kind: "alias".into(),
                source: "manual".into(),
            },
        ])
        .unwrap();
        assert_eq!(aliases.len(), 2);
        assert_eq!(aliases[0].title, "Whore");
        assert_eq!(aliases[0].kind, "translation");
        assert_eq!(aliases[1].kind, "romanization");
        assert!(normalize_title_aliases(&[TitleAlias {
            title: "Title".into(),
            language: "en us".into(),
            kind: "translation".into(),
            source: "manual".into(),
        }])
        .is_err());
        assert!(normalize_title_aliases(&[TitleAlias {
            title: "Title".into(),
            language: "en".into(),
            kind: "guess".into(),
            source: "manual".into(),
        }])
        .is_err());
    }

    #[test]
    fn explicit_rating_edit_preserves_alternate_titles() {
        let mut library = Library::default();
        let id = library.add_track(Track {
            name: Some("шлюха".into()),
            alternate_titles: vec![TitleAlias {
                title: "Whore".into(),
                language: "en".into(),
                kind: "translation".into(),
                source: "manual".into(),
            }],
            ..Default::default()
        });
        let edit = TrackMetadataEdit {
            alternate_titles: Some(vec![TitleAlias {
                title: "Slut".into(),
                language: "en".into(),
                kind: "translation".into(),
                source: "manual".into(),
            }]),
            ..Default::default()
        };
        assert!(library.set_track_metadata(id, &edit).unwrap());
        assert_eq!(library.track(id).unwrap().alternate_titles[0].title, "Slut");
        let retains = TrackMetadataEdit {
            explicit: ExplicitEdit::Explicit,
            ..Default::default()
        };
        assert!(library.set_track_metadata(id, &retains).unwrap());
        assert_eq!(library.track(id).unwrap().alternate_titles[0].title, "Slut");
    }

    #[test]
    fn relinking_keeps_identity_and_engagement() {
        let mut library = Library::default();
        let id = library.add_track(Track {
            track_id: TrackId(7),
            persistent_id: Some(PersistentId(70)),
            path: Some("file://localhost/C:/old/song.flac".into()),
            name: Some("Song".into()),
            artist: Some("Artist".into()),
            rating: Some(80),
            play_count: Some(12),
            duration_ms: Some(1000),
            ..Default::default()
        });
        let revision = library.revision;
        library
            .relink_tracks(&[TrackRelink {
                id,
                location: "file://localhost/C:/new/song.flac".into(),
                size_bytes: Some(42),
                duration_ms: Some(2000),
                kind: Some("FLAC audio file".into()),
                ..Default::default()
            }])
            .unwrap();
        let track = library.track(id).unwrap();
        assert_eq!(
            track.path.as_deref(),
            Some("file://localhost/C:/new/song.flac")
        );
        assert_eq!(track.size_bytes, Some(42));
        assert_eq!(track.duration_ms, Some(2000));
        assert_eq!(track.name.as_deref(), Some("Song"));
        assert_eq!(track.artist.as_deref(), Some("Artist"));
        assert_eq!(track.rating, Some(80));
        assert_eq!(track.play_count, Some(12));
        assert_eq!(track.persistent_id, Some(PersistentId(70)));
        assert!(library.revision > revision);
    }

    #[test]
    fn a_bad_relink_rejects_the_whole_batch() {
        let mut library = Library::default();
        let id = library.add_track(Track {
            track_id: TrackId(1),
            path: Some("file://localhost/C:/old/one.mp3".into()),
            ..Default::default()
        });
        let error = library
            .relink_tracks(&[
                TrackRelink {
                    id,
                    location: "file://localhost/C:/new/one.mp3".into(),
                    ..Default::default()
                },
                TrackRelink {
                    id: TrackId(99),
                    location: "file://localhost/C:/new/two.mp3".into(),
                    ..Default::default()
                },
            ])
            .unwrap_err();
        assert!(error.contains("99"));
        assert_eq!(
            library.track(id).unwrap().path.as_deref(),
            Some("file://localhost/C:/old/one.mp3")
        );
    }

    #[test]
    fn explicit_edits_can_set_clear_and_preserve_unknown() {
        let mut library = Library::default();
        let id = library.add_track(Track {
            track_id: TrackId(1),
            ..Default::default()
        });
        assert_eq!(library.track(id).unwrap().explicit, None);

        let unchanged = TrackMetadataEdit {
            explicit: ExplicitEdit::Unchanged,
            ..Default::default()
        };
        assert!(!library.set_track_metadata(id, &unchanged).unwrap());
        assert_eq!(library.track(id).unwrap().explicit, None);

        let explicit = TrackMetadataEdit {
            explicit: ExplicitEdit::Explicit,
            ..Default::default()
        };
        assert!(library.set_track_metadata(id, &explicit).unwrap());
        assert_eq!(library.track(id).unwrap().explicit, Some(true));

        let clean = TrackMetadataEdit {
            explicit: ExplicitEdit::Clean,
            ..Default::default()
        };
        assert!(library.set_track_metadata(id, &clean).unwrap());
        assert_eq!(library.track(id).unwrap().explicit, Some(false));

        let unknown = TrackMetadataEdit {
            explicit: ExplicitEdit::Unknown,
            ..Default::default()
        };
        assert!(library.set_track_metadata(id, &unknown).unwrap());
        assert_eq!(library.track(id).unwrap().explicit, None);
    }
}
