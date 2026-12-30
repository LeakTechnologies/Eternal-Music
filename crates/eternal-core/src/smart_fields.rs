// Generated from cvzi/itunes_smartplaylist (MIT) data_structure.py. Do not hand-edit.
// Regenerate with the script recorded in CHANGELOG; the decoder is verified against it.

/// Criteria taking string data.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StringField {
    Album = 0x03,
    AlbumArtist = 0x47,
    Artist = 0x04,
    Category = 0x37,
    Comments = 0x0e,
    Composer = 0x12,
    Description = 0x36,
    Genre = 0x08,
    Grouping = 0x27,
    Kind = 0x09,
    Name = 0x02,
    Show = 0x3e,
    SortAlbum = 0x4f,
    SortAlbumartist = 0x51,
    SortComposer = 0x52,
    SortName = 0x4e,
    SortShow = 0x53,
    VideoRating = 0x59,
}

impl StringField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x03 => Some(StringField::Album),
            0x47 => Some(StringField::AlbumArtist),
            0x04 => Some(StringField::Artist),
            0x37 => Some(StringField::Category),
            0x0e => Some(StringField::Comments),
            0x12 => Some(StringField::Composer),
            0x36 => Some(StringField::Description),
            0x08 => Some(StringField::Genre),
            0x27 => Some(StringField::Grouping),
            0x09 => Some(StringField::Kind),
            0x02 => Some(StringField::Name),
            0x3e => Some(StringField::Show),
            0x4f => Some(StringField::SortAlbum),
            0x51 => Some(StringField::SortAlbumartist),
            0x52 => Some(StringField::SortComposer),
            0x4e => Some(StringField::SortName),
            0x53 => Some(StringField::SortShow),
            0x59 => Some(StringField::VideoRating),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "StringField"
    }
}

/// Criteria taking integer data.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntField {
    BPM = 0x23,
    BitRate = 0x05,
    Compilation = 0x1f,
    DiskNumber = 0x18,
    Plays = 0x16,
    Rating = 0x19,
    Podcast = 0x39,
    SampleRate = 0x06,
    Season = 0x3f,
    Size = 0x0c,
    Skips = 0x44,
    Duration = 0x0d,
    TrackNumber = 0x0b,
    Year = 0x07,
}

impl IntField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x23 => Some(IntField::BPM),
            0x05 => Some(IntField::BitRate),
            0x1f => Some(IntField::Compilation),
            0x18 => Some(IntField::DiskNumber),
            0x16 => Some(IntField::Plays),
            0x19 => Some(IntField::Rating),
            0x39 => Some(IntField::Podcast),
            0x06 => Some(IntField::SampleRate),
            0x3f => Some(IntField::Season),
            0x0c => Some(IntField::Size),
            0x44 => Some(IntField::Skips),
            0x0d => Some(IntField::Duration),
            0x0b => Some(IntField::TrackNumber),
            0x07 => Some(IntField::Year),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "IntField"
    }
}

/// Criteria taking boolean data.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanField {
    HasArtwork = 0x25,
    Purchased = 0x29,
    Checked = 0x1d,
}

impl BooleanField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x25 => Some(BooleanField::HasArtwork),
            0x29 => Some(BooleanField::Purchased),
            0x1d => Some(BooleanField::Checked),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "BooleanField"
    }
}

/// Criteria taking date data.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateField {
    DateAdded = 0x10,
    DateModified = 0x0a,
    LastPlayed = 0x17,
    LastSkipped = 0x45,
}

impl DateField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x10 => Some(DateField::DateAdded),
            0x0a => Some(DateField::DateModified),
            0x17 => Some(DateField::LastPlayed),
            0x45 => Some(DateField::LastSkipped),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "DateField"
    }
}

/// Criteria matching a media kind.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKindField {
    MediaKind = 0x3c,
}

impl MediaKindField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x3c => Some(MediaKindField::MediaKind),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "MediaKindField"
    }
}

/// Criteria matching a playlist persistent id.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistField {
    PlaylistPersistentID = 0x28,
}

impl PlaylistField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x28 => Some(PlaylistField::PlaylistPersistentID),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "PlaylistField"
    }
}

/// Criteria matching iCloud status.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudField {
    iCloudStatus = 0x86,
}

impl CloudField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x86 => Some(CloudField::iCloudStatus),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "CloudField"
    }
}

/// Criteria matching loved status.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoveField {
    Love = 0x9a,
}

impl LoveField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x9a => Some(LoveField::Love),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "LoveField"
    }
}

/// Criteria matching a location kind.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationField {
    Location = 0x85,
}

impl LocationField {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x85 => Some(LocationField::Location),
            _ => None,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        "LocationField"
    }
}

/// Media kind constant to display name.
pub static MEDIA_KIND_NAMES: &[(u32, &str)] = &[
    (0x1, "Music"),
    (0x2, "Movie"),
    (0x4, "Podcast"),
    (0x8, "Audiobook"),
    (0x20, "Music Video"),
    (0x40, "TV Show"),
    (0x400, "Home Video"),
    (0x10000, "iTunes Extras"),
    (0x100000, "Voice Memo"),
    (0x1021b1, "Music"),
    (0x200000, "iTunes U"),
    (0x208004, "Undesired Music"),
    (0x20a004, "Undesired Other"),
    (0xc00000, "Book"),
    (0xc00008, "Book or Audiobook"),
];

/// iCloud status to display name.
pub static ICLOUD_STATUS_NAMES: &[(u32, &str)] = &[
    (0x1, "Purchased"),
    (0x2, "Matched"),
    (0x3, "Uploaded"),
    (0x4, "Ineligible"),
    (0x5, "Local Only"),
    (0x7, "Duplicate"),
    (0x9, "No Longer Available"),
];

/// Loved status to display name.
pub static LOVE_STATUS_NAMES: &[(u32, &str)] = &[(0x0, "None"), (0x2, "Loved"), (0x3, "Disliked")];

/// Location kind to display name.
pub static LOCATION_KIND_NAMES: &[(u32, &str)] = &[(0x1, "Computer"), (0x10, "iCloud")];
