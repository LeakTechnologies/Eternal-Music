//! Naming a disc from its MusicBrainz identifier.
//!
//! The reference resolves CD names through Gracenote, which Eternal does not
//! ship or call. MusicBrainz is the open equivalent: a disc identifier computed
//! from the table of contents is exchanged for release and track names. Only the
//! identifier is sent - it is a hash of the track offsets and contains nothing
//! about the library or the machine.
//!
//! This module parses the answers. It performs no network calls and is
//! platform-agnostic; the host supplies the bytes.

use anyhow::{bail, Result};
use serde_json::Value;

/// One release the disc identifier resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscCandidate {
    /// The MusicBrainz release id, which the cover-art archive also uses.
    pub release_id: String,
    /// The release group this edition belongs to, when the answer supplied it.
    pub release_group_id: Option<String>,
    pub title: String,
    pub artist: String,
    /// Ordered MusicBrainz artist ids for the release credit.
    pub artist_ids: Vec<String>,
    pub date: Option<String>,
    pub country: Option<String>,
    /// This medium's position in a multi-disc release, starting at 1.
    pub disc_number: Option<u32>,
    /// Total discs in the release that supplied the match.
    pub disc_total: Option<u32>,
    pub track_count: usize,
    /// Cover art is published for this release. Its absence is not proof that
    /// none exists - the archive is separate from the database - so this is a
    /// hint for choosing between pressings, not a claim.
    pub cover_art: bool,
    pub tracks: Vec<NamedTrack>,
}

/// One track's names, in the disc's own order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedTrack {
    /// The position on the medium, as a number. A disc's track number is what
    /// the file's track tag should carry.
    pub position: u32,
    pub title: String,
    /// Local tag form of the credit. Collaborators are semicolon-separated so
    /// the library's rule system gives every credited act its own identity;
    /// featured performers retain the documented `feat.` marker.
    pub artist: String,
    /// Ordered MusicBrainz artist ids for the track credit.
    pub artist_ids: Vec<String>,
    /// The recording identity shared across releases.
    pub recording_id: Option<String>,
    /// This recording's appearance on this release.
    pub release_track_id: Option<String>,
    pub length_ms: Option<u64>,
}

impl DiscCandidate {
    /// How well this release matches a disc with `audio_tracks` audio tracks.
    ///
    /// A release with the wrong number of tracks is almost certainly a
    /// different pressing or a different disc that shares a TOC; a release with
    /// cover art is more use than one without; and between equals the earliest
    /// pressing wins, because that is the one the disc was most likely cut from.
    fn score(&self, audio_tracks: usize, preferred_countries: &[&str]) -> (bool, usize, bool, i64) {
        let matches = self.track_count == audio_tracks && self.tracks.len() == audio_tracks;
        let region_rank = self
            .country
            .as_deref()
            .and_then(|country| {
                preferred_countries
                    .iter()
                    .position(|preferred| preferred.eq_ignore_ascii_case(country))
            })
            .unwrap_or(preferred_countries.len());
        let date = self
            .date
            .as_deref()
            .filter(|date| date.len() >= 4)
            .and_then(|date| date.get(..4))
            .and_then(|year| year.parse::<i64>().ok())
            .unwrap_or(i64::MAX);
        (!matches, region_rank, !self.cover_art, date)
    }
}

/// Choose the release that best fits a disc with `audio_tracks` audio tracks,
/// preferring the user's regional pressing order when supplied.
///
/// Returns `None` when the identifier resolved to nothing, which is the normal
/// answer for a disc MusicBrainz has never seen.
pub fn best_match_prefer<'a>(
    candidates: &'a [DiscCandidate],
    audio_tracks: usize,
    preferred_countries: &[&str],
) -> Option<&'a DiscCandidate> {
    candidates
        .iter()
        .min_by_key(|candidate| candidate.score(audio_tracks, preferred_countries))
        // A release with the wrong track count is a different disc, so it is not
        // a fallback: naming six tracks from a ten-track pressing would be worse
        // than leaving them numbered.
        .filter(|candidate| candidate.track_count == audio_tracks)
}

/// Choose the release that best fits a disc with `audio_tracks` audio tracks.
///
/// Returns `None` when the identifier resolved to nothing, which is the normal
/// answer for a disc MusicBrainz has never seen.
pub fn best_match(candidates: &[DiscCandidate], audio_tracks: usize) -> Option<&DiscCandidate> {
    best_match_prefer(candidates, audio_tracks, &[])
}

/// One release a text search returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseHit {
    pub release_id: String,
    pub title: String,
    pub artist: String,
    pub date: Option<String>,
    pub track_count: usize,
    pub cover_art: bool,
}

/// Parse the answer to `/ws/2/release/?query=…`.
///
/// The search returns one entry per release, already carrying the artist credit
/// and whether the cover archive has a front image, so naming an album and
/// deciding about artwork is one request rather than two.
pub fn parse_release_search(response: &[u8]) -> Result<Vec<ReleaseHit>> {
    let value: Value = serde_json::from_slice(response)?;
    if value.get("error").is_some() {
        bail!(
            "MusicBrainz answered with an error: {}",
            value["error"].as_str().unwrap_or("unknown")
        );
    }
    let Some(releases) = value.get("releases").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(releases
        .iter()
        .filter_map(|release| {
            Some(ReleaseHit {
                release_id: release.get("id").and_then(Value::as_str)?.to_owned(),
                title: string(release, "title")?,
                artist: artist_credit(release),
                date: string(release, "date"),
                track_count: release
                    .get("track-count")
                    .and_then(Value::as_u64)
                    .unwrap_or_default() as usize,
                cover_art: release
                    .get("cover-art-archive")
                    .and_then(|archive| archive.get("front"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect())
}

/// Choose the release that names an album best.
///
/// A release whose title matches the tags exactly is preferred over one that
/// merely matched the query; among equals, one with cover art wins. This is a
/// *naming* decision, not an identity claim: the answer says which catalogue
/// entry best describes these tags.
pub fn best_release<'a>(hits: &'a [ReleaseHit], album: &str) -> Option<&'a ReleaseHit> {
    let wanted = album.trim().to_lowercase();
    hits.iter()
        .min_by_key(|hit| (!hit.cover_art, hit.title.trim().to_lowercase() != wanted))
        .or_else(|| hits.first())
}

/// Parse the answer to `/ws/2/discid/<id>?inc=artists+recordings`.
pub fn parse_disc_lookup(response: &[u8]) -> Result<Vec<DiscCandidate>> {
    let value: Value = serde_json::from_slice(response)?;
    if value.get("error").is_some() {
        bail!(
            "MusicBrainz answered with an error: {}",
            value["error"].as_str().unwrap_or("unknown")
        );
    }
    let Some(releases) = value.get("releases").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut candidates = Vec::new();
    for release in releases {
        let Some(id) = release.get("id").and_then(Value::as_str) else {
            continue;
        };
        // The identifier is looked up across every medium; a boxed set or
        // multi-disc album answers with several, and the disc is one of them.
        // Treat each medium as its own candidate so a Disc 2 identifier is not
        // rejected because Disc 1 was listed first.
        let Some(media) = release.get("media").and_then(Value::as_array) else {
            continue;
        };
        let disc_total = u32::try_from(media.len()).ok();
        for (medium_index, medium) in media.iter().enumerate() {
            let tracks: Vec<NamedTrack> = medium
                .get("tracks")
                .and_then(Value::as_array)
                .map(|tracks| tracks.iter().filter_map(parse_track).collect())
                .unwrap_or_default();
            if tracks.is_empty() {
                continue;
            }
            let disc_number = medium
                .get("position")
                .and_then(Value::as_u64)
                .and_then(|position| u32::try_from(position).ok())
                .or_else(|| u32::try_from(medium_index + 1).ok());
            let track_count = medium
                .get("track-count")
                .and_then(Value::as_u64)
                .map(|count| count as usize)
                .unwrap_or(tracks.len());
            candidates.push(DiscCandidate {
                release_id: id.to_owned(),
                release_group_id: release
                    .get("release-group")
                    .and_then(|group| group.get("id"))
                    .and_then(Value::as_str)
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned),
                title: string(release, "title").unwrap_or_default(),
                artist: artist_credit(release),
                artist_ids: artist_ids(release),
                date: string(release, "date"),
                country: string(release, "country"),
                disc_number,
                disc_total,
                track_count,
                cover_art: release
                    .get("cover-art-archive")
                    .and_then(|archive| archive.get("front"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                tracks,
            });
        }
    }
    Ok(candidates)
}

fn parse_track(track: &Value) -> Option<NamedTrack> {
    let recording = track.get("recording");
    let title = string(track, "title")
        .or_else(|| recording.and_then(|recording| string(recording, "title")))?;
    let position = track
        .get("position")
        .and_then(Value::as_u64)
        .or_else(|| {
            track
                .get("number")
                .and_then(Value::as_str)
                .and_then(|number| number.parse().ok())
        })
        .unwrap_or_default() as u32;
    let credit_source = if track.get("artist-credit").is_some() {
        track
    } else {
        recording.unwrap_or(track)
    };
    let length = track.get("length").and_then(Value::as_u64).or_else(|| {
        recording
            .and_then(|recording| recording.get("length"))
            .and_then(Value::as_u64)
    });
    Some(NamedTrack {
        position,
        artist: local_artist_credit(credit_source),
        artist_ids: artist_ids(credit_source),
        title,
        recording_id: recording
            .and_then(|recording| recording.get("id"))
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned),
        release_track_id: track
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned),
        length_ms: length,
    })
}

/// The ordered artist identities in a MusicBrainz credit. The display text can
/// be joined by arbitrary punctuation; this is the part Florian can use.
fn artist_ids(value: &Value) -> Vec<String> {
    value
        .get("artist-credit")
        .and_then(Value::as_array)
        .map(|credit| {
            credit
                .iter()
                .filter_map(|part| {
                    part.get("artist")
                        .and_then(|artist| artist.get("id"))
                        .and_then(Value::as_str)
                })
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The credit in Eternal's documented local tag form. Collaborating acts get
/// the semicolon separator so both become real identities in the library;
/// featured acts keep the `feat.` marker. A single credit is unchanged.
fn local_artist_credit(value: &Value) -> String {
    let Some(credit) = value.get("artist-credit").and_then(Value::as_array) else {
        return String::new();
    };
    let entries: Vec<(&str, &str)> = credit
        .iter()
        .filter_map(|part| {
            let name = part.get("name").and_then(Value::as_str)?.trim();
            if name.is_empty() {
                return None;
            }
            let join = part
                .get("joinphrase")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some((name, join))
        })
        .collect();
    if entries.len() <= 1 {
        return entries
            .first()
            .map(|(name, _)| (*name).to_owned())
            .unwrap_or_default();
    }
    let mut text = String::new();
    let mut featured = false;
    for (index, (name, join)) in entries.iter().enumerate() {
        if index > 0 {
            text.push(';');
            if featured {
                text.push_str("feat. ");
            }
        }
        text.push_str(name);
        let lower = join.trim_start().to_ascii_lowercase();
        if ["feat", "ft", "featuring"]
            .iter()
            .any(|marker| lower.starts_with(marker))
        {
            featured = true;
        }
    }
    text
}

/// The credit, joined the way the response spells it: each name followed by its
/// join phrase ("A & B" is `["A", " & ", "B"]`).
fn artist_credit(value: &Value) -> String {
    let Some(credit) = value.get("artist-credit").and_then(Value::as_array) else {
        return String::new();
    };
    let mut text = String::new();
    for part in credit {
        if let Some(name) = part.get("name").and_then(Value::as_str) {
            text.push_str(name);
        }
        if let Some(join) = part.get("joinphrase").and_then(Value::as_str) {
            text.push_str(join);
        }
    }
    text
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}
