//! Eternal core: library domain, iTunes XML import, smart playlists, scanning,
//! decoding and playback abstractions.
//!
//! This crate is deliberately platform-agnostic so the same core can back the
//! Windows desktop shell and a future Android build. Nothing here may depend on
//! `windows`, on a UI toolkit, or on FFmpeg being loaded at runtime.

pub mod album_context;
pub mod album_context_host;
pub mod archive;
pub mod artist_credits;
pub mod artwork;
pub mod artwork_compare;
mod artwork_process;
pub mod cdda;
pub mod collation;
pub mod decode;
pub mod encode;
pub mod explicit;
pub mod freshness;
pub mod lyrics;
pub mod media;
pub mod metadata;
pub mod mix;
pub mod model;
pub mod organize;
pub mod playback;
pub mod plist;
pub mod probe;
pub mod scan;
pub mod smart;
pub mod smart_criteria;
pub mod smart_fields;
mod smart_import;
pub mod smart_limits;
pub mod write;

pub use cdda::{CdToc, CdTrack, CddaReader, CddaTrack};
pub use decode::{open_decoder, Decoder, PcmBlock};
pub use encode::{Converted, Converter, Encoder, EncoderSettings, Tags};
pub use mix::{select_mix, MixPick, MixRequest, MixTrack};
pub use model::{
    normalize_title_aliases, Condition, ExplicitEdit, Field, Library, Membership, Operator,
    PersistentId, Playlist, PlaylistId, Rule, SmartCriteria, TitleAlias, Track, TrackId,
    TrackMetadataEdit, TrackRelink, Value,
};
pub use playback::{
    decode_fully, AudioOutput, CddaOpener, PlayState, Player, PlayerStatus, QueueItem, RepeatMode,
};
pub use plist::{import_itunes_xml, location_to_path, xml_timestamp};
pub use probe::{probe_all, AudioFormat, FfprobeBackend, ProbedAudio, Prober};
pub use scan::scan_folder;
pub use smart::{
    ensure_fresh_releases_playlist, fresh_releases_criteria, refresh_smart_playlists,
    FRESH_RELEASES_MONTHS, FRESH_RELEASES_PERSISTENT_ID,
};
pub use write::{Applied, Document};
