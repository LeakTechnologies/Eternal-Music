//! Ordered artist credits derived from library metadata.
//!
//! The raw tag is always retained. This module only builds a presentation and
//! identity layer: a separator is not by itself proof that a name is several
//! artists. The local parser splits the documented semicolon form; a resolver
//! can replace that provisional result with an authoritative artist-credit
//! array (for example one returned by MusicBrainz).

use serde::{Deserialize, Serialize};

/// The only separator Eternal splits without external evidence.
pub const LOCAL_SEPARATOR: char = ';';

/// Readable fallback used when no authoritative join phrase is available.
pub const FALLBACK_JOIN: &str = " \u{00b7} ";

/// What the credit says the artist did on this recording.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CreditRole {
    #[default]
    Unspecified,
    /// The sole or main billed lead for this recording.
    #[serde(alias = "primary")]
    Main,
    /// An equal-billing collaborator. Every member of a joint credit shares it.
    Collaborator,
    /// A featured guest with a verse/performance on another artist's track.
    Featured,
    Remixer,
}

impl CreditRole {
    pub fn is_featured(self) -> bool {
        self == Self::Featured
    }

    /// Main and equal collaborators own the release; guests and remixers do not.
    pub fn owns_release(self) -> bool {
        matches!(self, Self::Main | Self::Collaborator | Self::Unspecified)
    }

    pub fn is_owner_or_lead(self) -> bool {
        matches!(self, Self::Main | Self::Collaborator)
    }
}

/// Where a resolved credit came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreditSource {
    #[default]
    LocalTags,
    MusicBrainz,
    UserCorrection,
}

/// One credited artist in the order it appears on the recording.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistCredit {
    /// The identity name. This is what artist navigation and grouping use.
    pub name: String,
    /// The name as printed on this recording, which may be an alias or variant.
    pub credited_name: String,
    /// Optional MusicBrainz artist identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_mbid: Option<String>,
    /// Text that follows this credit before the next one. Empty on the last.
    pub join_phrase: String,
    pub role: CreditRole,
    pub source: CreditSource,
}

/// The raw and structured view of one track's performer credits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistCredits {
    /// The original tag value, byte-for-byte.
    pub raw_artist: String,
    /// Ordered identities. A single unrecognized value is one unresolved credit.
    pub credits: Vec<ArtistCredit>,
    /// Human-readable credit assembled from the ordered entries.
    pub display_credit: String,
    /// The one artist string to send to scrobbling providers. It is separate
    /// from the presentation credits: a track can be split across several
    /// artists for navigation while still scrobbling as one joint credit.
    /// Absence means use [`ArtistCredits::raw_artist`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrobble_artist: Option<String>,
}

impl ArtistCredits {
    /// Build the provisional local view without rewriting or over-interpreting
    /// the raw value. Semicolons separate performers, and the conventional
    /// `feat.` / `ft.` / `featuring` marker separates a primary performer from
    /// a featured contributor. The raw tag is retained; display text stays the
    /// catalogue's own spelling.
    pub fn from_local(raw_artist: &str) -> Self {
        let segments: Vec<&str> = raw_artist
            .split(LOCAL_SEPARATOR)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect();

        if segments.is_empty() {
            return Self {
                raw_artist: raw_artist.to_owned(),
                credits: Vec::new(),
                display_credit: String::new(),
                scrobble_artist: None,
            };
        }

        struct LocalPart {
            name: String,
            role: CreditRole,
            feature_join: Option<String>,
        }

        let mut parts: Vec<LocalPart> = Vec::new();
        for segment in &segments {
            let segment = *segment;
            if let Some((featured, join)) = split_leading_feature(segment) {
                if let Some(previous) = parts.last_mut() {
                    previous.feature_join = Some(join);
                }
                parts.push(LocalPart {
                    name: featured.to_owned(),
                    role: CreditRole::Featured,
                    feature_join: None,
                });
                continue;
            }
            let (lead, featured) = split_featured(segment);
            if lead.is_empty() {
                continue;
            }
            if let Some((guest, join)) = featured {
                parts.push(LocalPart {
                    name: lead.to_owned(),
                    role: CreditRole::Main,
                    feature_join: Some(join),
                });
                parts.push(LocalPart {
                    name: guest.to_owned(),
                    role: CreditRole::Featured,
                    feature_join: None,
                });
            } else {
                parts.push(LocalPart {
                    name: lead.to_owned(),
                    role: CreditRole::Main,
                    feature_join: None,
                });
            }
        }

        // Some taggers write the same performer once per source field. Keep the
        // first credit and the raw tag, but do not repeat the name in every
        // presentation surface.
        let mut seen = std::collections::HashSet::new();
        parts.retain(|part| seen.insert(part.name.trim().to_lowercase()));

        // One non-featured credit is the main solo artist; multiple
        // semicolon-separated non-featured credits are equal collaborators.
        let non_featured_count = parts
            .iter()
            .filter(|part| part.role != CreditRole::Featured)
            .count();
        for part in &mut parts {
            if part.role != CreditRole::Featured {
                part.role = if non_featured_count > 1 {
                    CreditRole::Collaborator
                } else {
                    CreditRole::Main
                };
            }
        }

        let len = parts.len();
        let credits: Vec<ArtistCredit> = parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let current_featured = part.role == CreditRole::Featured;
                let next_featured = parts
                    .get(index + 1)
                    .is_some_and(|next| next.role == CreditRole::Featured);
                let (identity_name, credited_name) = normalize_credit_name(&part.name, part.role);
                let join_phrase = if index + 1 == len {
                    String::new()
                } else if next_featured && !current_featured {
                    part.feature_join
                        .clone()
                        .unwrap_or_else(|| " feat. ".to_owned())
                } else if current_featured && next_featured {
                    if index + 2 == len {
                        " & ".to_owned()
                    } else {
                        ", ".to_owned()
                    }
                } else {
                    " \u{00b7} ".to_owned()
                };
                ArtistCredit {
                    name: identity_name,
                    credited_name,
                    artist_mbid: None,
                    join_phrase,
                    role: part.role,
                    source: CreditSource::LocalTags,
                }
            })
            .collect();

        Self {
            raw_artist: raw_artist.to_owned(),
            display_credit: display_credit(&credits),
            credits,
            scrobble_artist: None,
        }
    }

    /// Migrate legacy `primary` credits and keep the role taxonomy coherent:
    /// one non-featured credit is `main`, several are equal `collaborators`.
    pub fn normalized_roles(mut self) -> Self {
        let non_featured = self
            .credits
            .iter()
            .filter(|credit| credit.role.owns_release())
            .count();
        if non_featured > 1 {
            for credit in &mut self.credits {
                if credit.role == CreditRole::Main {
                    credit.role = CreditRole::Collaborator;
                }
            }
        }
        self.display_credit = display_credit(&self.credits);
        self
    }

    /// Resolve album-artist ownership from the album-artist tag and the
    /// release's performer credits. A joint tag such as
    /// `LE SSERAFIM, ILLit, KATSEYE` is reconciled to the performer identities
    /// only when every performer appears in the album-artist string; this keeps
    /// names containing commas intact while making joint albums co-owned.
    pub fn from_album_artist(raw_album_artist: &str, performers: &ArtistCredits) -> Self {
        let direct = Self::from_local(raw_album_artist);
        let direct_owners = direct
            .credits
            .iter()
            .filter(|credit| credit.role.owns_release())
            .count();
        if direct_owners != 1 {
            return direct;
        }
        let performer_owners: Vec<&ArtistCredit> = performers
            .credits
            .iter()
            .filter(|credit| credit.role.owns_release())
            .collect();
        if performer_owners.len() <= 1 {
            return direct;
        }
        let combined = raw_album_artist.trim().to_lowercase();
        if !performer_owners
            .iter()
            .all(|credit| combined.contains(&credit.name.trim().to_lowercase()))
        {
            return direct;
        }
        let last = performer_owners.len() - 1;
        let credits: Vec<ArtistCredit> = performer_owners
            .iter()
            .enumerate()
            .map(|(index, credit)| ArtistCredit {
                name: credit.name.clone(),
                credited_name: credit.credited_name.clone(),
                artist_mbid: credit.artist_mbid.clone(),
                join_phrase: if index == last {
                    String::new()
                } else {
                    " \u{00b7} ".to_owned()
                },
                role: CreditRole::Collaborator,
                source: credit.source,
            })
            .collect();
        let display_credit = display_credit(&credits);
        Self {
            raw_artist: raw_album_artist.to_owned(),
            credits,
            display_credit,
            scrobble_artist: None,
        }
    }

    /// Replace provisional local credits with an authoritative ordered list.
    /// The raw tag is retained. Callers must supply the joins the source uses.
    pub fn from_resolved(raw_artist: &str, credits: Vec<ArtistCredit>) -> Self {
        let display_credit = display_credit(&credits);
        Self {
            raw_artist: raw_artist.to_owned(),
            credits,
            display_credit,
            scrobble_artist: None,
        }
    }

    /// Build an authoritative view from a MusicBrainz artist-credit array.
    ///
    /// This parser accepts the JSON shape used by the MusicBrainz web service:
    /// each entry has `name`, an optional nested `artist.id`, and an optional
    /// `joinphrase`.
    pub fn from_musicbrainz(raw_artist: &str, value: &serde_json::Value) -> Option<Self> {
        let entries = value.as_array()?;
        let mut credits = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let credited_name = entry.get("name")?.as_str()?.trim().to_owned();
            if credited_name.is_empty() {
                return None;
            }
            let artist = entry.get("artist");
            let name = artist
                .and_then(|artist| artist.get("name"))
                .and_then(|name| name.as_str())
                .unwrap_or(&credited_name)
                .trim()
                .to_owned();
            let artist_mbid = artist
                .and_then(|artist| artist.get("id"))
                .and_then(|id| id.as_str())
                .map(str::to_owned);
            let join_phrase = if index + 1 == entries.len() {
                String::new()
            } else {
                entry
                    .get("joinphrase")
                    .and_then(|join| join.as_str())
                    .unwrap_or(FALLBACK_JOIN)
                    .to_owned()
            };
            credits.push(ArtistCredit {
                name,
                credited_name,
                artist_mbid,
                join_phrase,
                role: CreditRole::Unspecified,
                source: CreditSource::MusicBrainz,
            });
        }
        if credits.is_empty() {
            return None;
        }
        Some(Self::from_resolved(raw_artist, credits))
    }

    /// Split an unresolved local comma credit only when the title or a single
    /// album-artist owner provides explicit evidence for collaboration. This
    /// keeps comma-containing names such as `Earth, Wind & Fire` intact while
    /// treating `ITZY, Oliver Heldens` on `IT'z ME` (album artist `ITZY`) as
    /// two credits. Authoritative MusicBrainz credits are never guessed at.
    pub fn with_collaboration_evidence(mut self, title: &str, album_artist: &str) -> Self {
        let mut expanded = Vec::with_capacity(self.credits.len());
        let mut changed = false;
        for credit in self.credits.drain(..) {
            if credit.source != CreditSource::LocalTags || !credit.name.contains(',') {
                expanded.push(credit);
                continue;
            }
            let parts = comma_credit_parts(&credit.name);
            if parts.len() < 2 || !comma_credit_has_evidence(&parts, title, album_artist) {
                expanded.push(credit);
                continue;
            }
            changed = true;
            let last = parts.len() - 1;
            for (index, part) in parts.into_iter().enumerate() {
                let (identity, credited) = normalize_credit_name(&part, credit.role);
                expanded.push(ArtistCredit {
                    name: identity,
                    credited_name: credited,
                    artist_mbid: credit.artist_mbid.clone(),
                    join_phrase: if index == last {
                        credit.join_phrase.clone()
                    } else {
                        ", ".to_owned()
                    },
                    role: credit.role,
                    source: credit.source,
                });
            }
        }
        self.credits = expanded;
        if !changed {
            return self;
        }
        self.normalized_roles()
    }

    /// Apply explicit featured-role evidence from a title suffix such as
    /// `(feat. $ana & Vale42)` without changing the title or the raw artist
    /// tag. Only trailing credits whose names appear in that parenthetical are
    /// promoted to Featured; leads keep their order and the display joins use
    /// `feat.` between lead and featured and `&` between featured artists.
    pub fn with_title_featured(mut self, title: &str) -> Self {
        if self.credits.len() < 2 {
            return self;
        }
        let Some(featured) = featured_phrase_from_title(title) else {
            return self;
        };
        let mut changed = false;
        for index in 1..self.credits.len() {
            let credit = &self.credits[index];
            let credited = if credit.credited_name.trim().is_empty() {
                &credit.name
            } else {
                &credit.credited_name
            };
            if title_contains_credit_name(&featured, credited)
                || title_contains_credit_name(&featured, &credit.name)
            {
                self.credits[index].role = CreditRole::Featured;
                changed = true;
            }
        }
        if !changed {
            return self;
        }
        let non_featured = self
            .credits
            .iter()
            .filter(|credit| credit.role != CreditRole::Featured)
            .count();
        for credit in &mut self.credits {
            if credit.role != CreditRole::Featured {
                credit.role = if non_featured > 1 {
                    CreditRole::Collaborator
                } else {
                    CreditRole::Main
                };
            }
        }
        let last = self.credits.len().saturating_sub(1);
        for index in 0..self.credits.len() {
            let current_featured = self.credits[index].role == CreditRole::Featured;
            let next_featured = self
                .credits
                .get(index + 1)
                .is_some_and(|next| next.role == CreditRole::Featured);
            self.credits[index].join_phrase = if index == last {
                String::new()
            } else if current_featured && next_featured {
                if index + 1 == last {
                    " & ".to_owned()
                } else {
                    ", ".to_owned()
                }
            } else if next_featured {
                " feat. ".to_owned()
            } else if current_featured {
                " feat. ".to_owned()
            } else {
                self.credits[index].join_phrase.clone()
            };
        }
        self.display_credit = display_credit(&self.credits);
        self
    }

    /// Set the one artist string used for scrobbling. An empty value clears the
    /// override, so scrobbling falls back to the original raw artist tag.
    pub fn with_scrobble_artist(mut self, value: impl Into<String>) -> Self {
        let value = value.into();
        self.scrobble_artist = (!value.trim().is_empty()).then_some(value);
        self
    }

    /// The artist string for one scrobble. Split presentation credits do not
    /// change this by themselves; the original joint tag remains the default.
    pub fn scrobble_artist(&self) -> &str {
        self.scrobble_artist
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&self.raw_artist)
    }

    /// Presentation-only collaboration wording for adjacent non-featured
    /// performers (for example `x` turns "Dua Lipa; Angele" into
    /// "Dua Lipa x Angele"). Raw fields, identity names and featured joins stay
    /// intact; only the displayed join phrases change.
    pub fn with_collaborator_separator(&self, separator: &str) -> Self {
        let mut copy = self.clone();
        let separator = separator.trim();
        if separator.is_empty() || copy.credits.len() < 2 {
            return copy;
        }
        for index in 0..copy.credits.len().saturating_sub(1) {
            let current_featured = copy.credits[index].role == CreditRole::Featured;
            let next_featured = copy.credits[index + 1].role == CreditRole::Featured;
            if !current_featured && !next_featured {
                copy.credits[index].join_phrase = format!(" {separator} ");
            }
        }
        copy.display_credit = display_credit(&copy.credits);
        copy
    }

    /// Presentation copy using a preferred feature-billing marker while the
    /// stored credits, joins and raw tag remain canonical.
    pub fn display_credit_with_feature_marker(&self, marker: &str) -> String {
        let normalized = match marker
            .trim()
            .trim_end_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "ft" => "ft.",
            "featuring" => "featuring",
            _ => "feat.",
        };
        if normalized == "feat." {
            return self.display_credit.clone();
        }
        self.display_credit
            .replace(" feat. ", &format!(" {normalized} "))
    }

    /// The first credited identity, used by providers that can carry only one
    /// artist string. This is a presentation decision, not a new identity.
    pub fn primary(&self) -> Option<&ArtistCredit> {
        self.credits.first()
    }

    /// The stable key for an identity: a resolver ID when present, otherwise
    /// the normalized credited name.
    pub fn identity_key(credit: &ArtistCredit) -> String {
        credit
            .artist_mbid
            .as_deref()
            .map(|id| format!("mbid:{id}"))
            .unwrap_or_else(|| format!("name:{}", credit.name.trim().to_lowercase()))
    }
}

fn comma_credit_parts(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn comma_credit_has_evidence(parts: &[String], title: &str, album_artist: &str) -> bool {
    let album = album_artist.trim();
    if !album.is_empty()
        && parts
            .iter()
            .any(|part| part.to_lowercase() == album.to_lowercase())
    {
        return true;
    }
    for inner in title_parentheticals(title) {
        let lower = inner.trim().to_lowercase();
        for marker in ["with ", "prod.", "prod ", "produced by "] {
            let Some(rest) = lower.strip_prefix(marker) else {
                continue;
            };
            let phrase = rest.trim();
            if phrase.is_empty() {
                continue;
            }
            if parts
                .iter()
                .skip(1)
                .any(|part| title_contains_credit_name(phrase, part))
            {
                return true;
            }
        }
    }
    false
}

fn title_parentheticals(title: &str) -> Vec<&str> {
    let mut result = Vec::new();
    for (open_index, open) in title.char_indices() {
        if open != '(' && open != '[' {
            continue;
        }
        let close = if open == '(' { ')' } else { ']' };
        let rest = &title[open_index + open.len_utf8()..];
        if let Some(end) = rest.find(close) {
            let inner = rest[..end].trim();
            if !inner.is_empty() {
                result.push(inner);
            }
        }
    }
    result
}

fn normalize_credit_name(name: &str, role: CreditRole) -> (String, String) {
    let trimmed = name.trim();
    if role == CreditRole::Featured {
        if let Some((left, right)) = trimmed.rsplit_once(" of ") {
            let left = left.trim();
            let right = right.trim();
            let right_words = right.split_whitespace().count();
            // Conservative: keep affiliation in credited name, but use the
            // performer identity for grouping/navigation (e.g. "j-hope of BTS").
            if !left.is_empty()
                && !right.is_empty()
                && right_words <= 4
                && !right.contains(';')
                && !right.contains('&')
                && !right.contains(',')
            {
                return (left.to_owned(), trimmed.to_owned());
            }
        }
    }
    (trimmed.to_owned(), trimmed.to_owned())
}

const FEATURE_MARKERS: [&str; 5] = ["featuring", "feat.", "feat", "ft.", "ft"];

/// Default presentation billing is always the single canonical `feat.` form,
/// regardless of which source marker (`feat`, `ft.`, `featuring`, ...) was
/// written. Raw tags retain their original spelling.
fn feature_join(_marker: &str) -> String {
    " feat. ".to_owned()
}

fn canonical_join_phrase(join: &str) -> String {
    let lower = join.trim().to_ascii_lowercase();
    if FEATURE_MARKERS
        .iter()
        .any(|marker| lower == *marker || lower.starts_with(&format!("{marker} ")))
    {
        " feat. ".to_owned()
    } else {
        join.to_owned()
    }
}

/// A segment beginning with `feat`, `feat.`, `ft`, `ft.` or `featuring` marks
/// that artist and any following segment as featured, with optional period.
fn split_leading_feature(value: &str) -> Option<(&str, String)> {
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    for marker in FEATURE_MARKERS {
        if !lower.starts_with(marker) {
            continue;
        }
        let rest = &trimmed[marker.len()..];
        let period_ends_marker = marker.ends_with('.');
        let has_separator = rest.is_empty()
            || rest.chars().next().is_some_and(char::is_whitespace)
            || period_ends_marker;
        if !has_separator {
            continue;
        }
        let featured = rest.trim();
        if !featured.is_empty() {
            return Some((featured, feature_join(&trimmed[..marker.len()])));
        }
    }
    None
}

/// Split the conventional featured-artist marker without treating a comma or
/// ampersand inside a name as a separator. The marker is matched
/// case-insensitively, with or without a trailing period, but the original
/// spelling remains in the raw tag and in each credited name.
fn split_featured(value: &str) -> (&str, Option<(&str, String)>) {
    let lower = value.to_ascii_lowercase();
    for marker in FEATURE_MARKERS {
        let mut offset = 0;
        while let Some(found) = lower[offset..].find(marker) {
            let start = offset + found;
            let end = start + marker.len();
            let before = value[..start].chars().next_back();
            let rest = &value[end..];
            let before_is_space = before.is_some_and(char::is_whitespace);
            let rest_has_separator = rest.chars().next().is_some_and(char::is_whitespace)
                || (marker.ends_with('.') && !rest.is_empty());
            if before_is_space && rest_has_separator {
                let lead = value[..start].trim();
                let featured = rest.trim();
                if !lead.is_empty() && !featured.is_empty() {
                    return (lead, Some((featured, feature_join(&value[start..end]))));
                }
            }
            offset = end;
            if offset >= lower.len() {
                break;
            }
        }
    }
    (value.trim(), None)
}

fn featured_phrase_from_title(title: &str) -> Option<String> {
    for (open_index, open) in title.char_indices() {
        if open != '(' && open != '[' {
            continue;
        }
        let close = if open == '(' { ')' } else { ']' };
        let rest = &title[open_index + open.len_utf8()..];
        let Some(end) = rest.find(close) else {
            continue;
        };
        let inner = rest[..end].trim();
        let lower = inner.to_ascii_lowercase();
        for marker in ["feat.", "feat ", "ft.", "ft ", "featuring "] {
            if lower.starts_with(marker) {
                let phrase = inner[marker.len()..].trim();
                if !phrase.is_empty() {
                    return Some(phrase.to_owned());
                }
            }
        }
    }
    None
}

fn title_contains_credit_name(featured: &str, name: &str) -> bool {
    let haystack = featured.to_lowercase();
    let needle = name.trim().to_lowercase();
    if needle.is_empty() {
        return false;
    }
    let mut offset = 0;
    while let Some(found) = haystack[offset..].find(&needle) {
        let start = offset + found;
        let end = start + needle.len();
        let before = haystack[..start].chars().next_back();
        let after = haystack[end..].chars().next();
        let at_boundary =
            |character: Option<char>| character.map_or(true, |value| !value.is_alphanumeric());
        if at_boundary(before) && at_boundary(after) {
            return true;
        }
        offset = end;
        if offset >= haystack.len() {
            break;
        }
    }
    false
}

fn display_credit(credits: &[ArtistCredit]) -> String {
    let mut text = String::new();
    for credit in credits {
        text.push_str(&credit.credited_name);
        text.push_str(&canonical_join_phrase(&credit.join_phrase));
    }
    text.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semicolon_is_the_only_local_separator_and_raw_is_kept() {
        let credits = ArtistCredits::from_local("Trikk;MEUTE");
        assert_eq!(credits.raw_artist, "Trikk;MEUTE");
        assert_eq!(credits.credits.len(), 2);
        assert_eq!(credits.credits[0].name, "Trikk");
        assert_eq!(credits.credits[1].name, "MEUTE");
        assert_eq!(credits.credits[0].role, CreditRole::Collaborator);
        assert_eq!(credits.credits[1].role, CreditRole::Collaborator);
        assert_eq!(credits.display_credit, "Trikk \u{00b7} MEUTE");
    }

    #[test]
    fn repeated_local_artist_segments_are_collapsed_for_display() {
        let credits = ArtistCredits::from_local("aespa;aespa;aespa;aespa");
        assert_eq!(credits.raw_artist, "aespa;aespa;aespa;aespa");
        assert_eq!(credits.credits.len(), 1);
        assert_eq!(credits.display_credit, "aespa");
    }

    #[test]
    fn a_repeated_primary_does_not_duplicate_a_featured_credit() {
        let credits = ArtistCredits::from_local("aespa;aespa feat. Ty Dolla $ign;aespa");
        assert_eq!(credits.credits.len(), 2);
        assert_eq!(credits.display_credit, "aespa feat. Ty Dolla $ign");
    }

    #[test]
    fn commas_and_ampersands_are_not_blindly_split() {
        for raw in ["INJI, Eddie Zuko", "Earth, Wind & Fire", "Trikk & MEUTE"] {
            let credits = ArtistCredits::from_local(raw);
            assert_eq!(credits.credits.len(), 1, "{raw}");
            assert_eq!(credits.raw_artist, raw);
            assert_eq!(credits.display_credit, raw);
        }
    }

    #[test]
    fn a_featured_artist_becomes_a_separate_credit_without_changing_the_display() {
        let credits = ArtistCredits::from_local("aespa feat. Ty Dolla $ign");
        assert_eq!(credits.raw_artist, "aespa feat. Ty Dolla $ign");
        assert_eq!(credits.credits.len(), 2);
        assert_eq!(credits.credits[0].name, "aespa");
        assert_eq!(credits.credits[0].role, CreditRole::Main);
        assert_eq!(credits.credits[0].join_phrase, " feat. ");
        assert_eq!(credits.credits[1].name, "Ty Dolla $ign");
        assert_eq!(credits.credits[1].role, CreditRole::Featured);
        assert_eq!(credits.display_credit, "aespa feat. Ty Dolla $ign");
    }

    #[test]
    fn feature_markers_without_periods_normalize_to_canonical_feat() {
        let dropped_period = ArtistCredits::from_local("JENNIE feat Doechii");
        assert_eq!(dropped_period.display_credit, "JENNIE feat. Doechii");
        assert_eq!(dropped_period.credits[1].role, CreditRole::Featured);

        let ft = ArtistCredits::from_local("JENNIE ft Doechii");
        assert_eq!(ft.display_credit, "JENNIE feat. Doechii");
        assert_eq!(ft.credits[1].role, CreditRole::Featured);

        let ft_dot = ArtistCredits::from_local("JENNIE ft. Doechii");
        assert_eq!(ft_dot.display_credit, "JENNIE feat. Doechii");

        let featuring = ArtistCredits::from_local("JENNIE featuring Doechii");
        assert_eq!(featuring.display_credit, "JENNIE feat. Doechii");
        assert_eq!(featuring.credits[1].role, CreditRole::Featured);
        assert_eq!(featuring.raw_artist, "JENNIE featuring Doechii");
    }

    #[test]
    fn collaborator_separator_changes_only_presentation_join() {
        let credits = ArtistCredits::from_local("Dua Lipa;Ang\u{00e8}le");
        assert_eq!(credits.display_credit, "Dua Lipa \u{00b7} Ang\u{00e8}le");
        assert_eq!(
            credits.with_collaborator_separator("x").display_credit,
            "Dua Lipa x Ang\u{00e8}le"
        );
        assert_eq!(
            credits.with_collaborator_separator("&").display_credit,
            "Dua Lipa & Ang\u{00e8}le"
        );
        let with_guest = ArtistCredits::from_local("Lead;Other;feat. Guest");
        assert_eq!(
            with_guest.with_collaborator_separator("+").display_credit,
            "Lead + Other feat. Guest"
        );
        assert_eq!(credits.raw_artist, "Dua Lipa;Ang\u{00e8}le");
    }

    #[test]
    fn display_credit_feature_marker_override_changes_only_presentation() {
        let credits = ArtistCredits::from_local("LISA;ft ROSAL\u{00cd}A");
        assert_eq!(credits.display_credit, "LISA feat. ROSAL\u{00cd}A");
        assert_eq!(
            credits.display_credit_with_feature_marker("ft."),
            "LISA ft. ROSAL\u{00cd}A"
        );
        assert_eq!(
            credits.display_credit_with_feature_marker("feat."),
            "LISA feat. ROSAL\u{00cd}A"
        );
        assert_eq!(credits.raw_artist, "LISA;ft ROSAL\u{00cd}A");
        assert_eq!(credits.credits[1].role, CreditRole::Featured);
    }

    #[test]
    fn solo_main_equal_collaborators_and_featured_are_distinct_roles() {
        let solo = ArtistCredits::from_local("LE SSERAFIM");
        assert_eq!(solo.credits[0].role, CreditRole::Main);

        let joint = ArtistCredits::from_local("LE SSERAFIM;ILLit;KATSEYE");
        assert_eq!(
            joint
                .credits
                .iter()
                .map(|credit| credit.role)
                .collect::<Vec<_>>(),
            vec![
                CreditRole::Collaborator,
                CreditRole::Collaborator,
                CreditRole::Collaborator
            ]
        );
        assert_eq!(
            joint.display_credit,
            "LE SSERAFIM \u{00b7} ILLit \u{00b7} KATSEYE"
        );

        let featured = ArtistCredits::from_local("LISA;feat ROSAL\u{00cd}A");
        assert_eq!(featured.credits[0].role, CreditRole::Main);
        assert_eq!(featured.credits[1].role, CreditRole::Featured);
        assert_eq!(featured.display_credit, "LISA feat. ROSAL\u{00cd}A");

        let featured_joint = ArtistCredits::from_local("A;B;feat C");
        assert_eq!(
            featured_joint
                .credits
                .iter()
                .map(|credit| credit.role)
                .collect::<Vec<_>>(),
            vec![
                CreditRole::Collaborator,
                CreditRole::Collaborator,
                CreditRole::Featured
            ]
        );
    }

    #[test]
    fn legacy_primary_roles_normalize_after_deserialization() {
        let legacy_multi: ArtistCredits = serde_json::from_value(serde_json::json!({
            "raw_artist": "LE SSERAFIM;ILLit;KATSEYE",
            "display_credit": "LE SSERAFIM \u{00b7} ILLit \u{00b7} KATSEYE",
            "credits": [
                {"name": "LE SSERAFIM", "credited_name": "LE SSERAFIM", "join_phrase": " \u{00b7} ", "role": "primary", "source": "local_tags"},
                {"name": "ILLit", "credited_name": "ILLit", "join_phrase": " \u{00b7} ", "role": "primary", "source": "local_tags"},
                {"name": "KATSEYE", "credited_name": "KATSEYE", "join_phrase": "", "role": "primary", "source": "local_tags"}
            ]
        })).unwrap();
        assert_eq!(legacy_multi.credits[0].role, CreditRole::Main);
        let normalized = legacy_multi.normalized_roles();
        assert!(normalized
            .credits
            .iter()
            .all(|credit| credit.role == CreditRole::Collaborator));

        let legacy_single: ArtistCredits = serde_json::from_value(serde_json::json!({
            "raw_artist": "LISA",
            "display_credit": "LISA",
            "credits": [
                {"name": "LISA", "credited_name": "LISA", "join_phrase": "", "role": "primary", "source": "local_tags"}
            ]
        })).unwrap();
        assert_eq!(
            legacy_single.normalized_roles().credits[0].role,
            CreditRole::Main
        );
    }

    #[test]
    fn album_artist_reconciles_joint_comma_credit_without_breaking_single_names() {
        let joint_performers = ArtistCredits::from_local("LE SSERAFIM;ILLit;KATSEYE");
        let joint_album =
            ArtistCredits::from_album_artist("LE SSERAFIM, ILLit, KATSEYE", &joint_performers);
        assert_eq!(
            joint_album
                .credits
                .iter()
                .map(|credit| credit.role)
                .collect::<Vec<_>>(),
            vec![
                CreditRole::Collaborator,
                CreditRole::Collaborator,
                CreditRole::Collaborator
            ]
        );
        assert_eq!(
            joint_album
                .credits
                .iter()
                .map(|credit| credit.name.as_str())
                .collect::<Vec<_>>(),
            vec!["LE SSERAFIM", "ILLit", "KATSEYE"]
        );

        let single_owner = ArtistCredits::from_album_artist(
            "JENNIE",
            &ArtistCredits::from_local("JENNIE;Dua Lipa"),
        );
        assert_eq!(single_owner.credits.len(), 1);
        assert_eq!(single_owner.credits[0].name, "JENNIE");
        assert_eq!(single_owner.credits[0].role, CreditRole::Main);

        let comma_name = ArtistCredits::from_album_artist(
            "Tyler, the Creator",
            &ArtistCredits::from_local("Tyler, the Creator"),
        );
        assert_eq!(comma_name.credits.len(), 1);
        assert_eq!(comma_name.credits[0].name, "Tyler, the Creator");
        assert_eq!(comma_name.credits[0].role, CreditRole::Main);
    }

    #[test]
    fn leading_feature_segments_mark_following_artists_featured() {
        let credits = ArtistCredits::from_local("J Balvin;Dua Lipa;Bad Bunny;feat. Tainy");
        assert_eq!(credits.credits.len(), 4);
        assert_eq!(
            credits
                .credits
                .iter()
                .map(|credit| credit.role)
                .collect::<Vec<_>>(),
            vec![
                CreditRole::Collaborator,
                CreditRole::Collaborator,
                CreditRole::Collaborator,
                CreditRole::Featured,
            ]
        );
        assert_eq!(
            credits.display_credit,
            "J Balvin \u{00b7} Dua Lipa \u{00b7} Bad Bunny feat. Tainy"
        );

        let multiple = ArtistCredits::from_local("Lead;feat Tainy;feat Vale42");
        assert_eq!(multiple.credits[1].role, CreditRole::Featured);
        assert_eq!(multiple.credits[2].role, CreditRole::Featured);
        assert_eq!(multiple.display_credit, "Lead feat. Tainy & Vale42");
    }

    #[test]
    fn slash_inside_a_name_is_preserved() {
        let credits = ArtistCredits::from_local("Tri/xon;AUNTY RAYZOR;Trikk;Dixon");
        assert_eq!(credits.credits.len(), 4);
        assert_eq!(credits.credits[0].name, "Tri/xon");
        assert_eq!(credits.raw_artist, "Tri/xon;AUNTY RAYZOR;Trikk;Dixon");
    }

    #[test]
    fn musicbrainz_join_phrases_drive_display() {
        let value = serde_json::json!([
            {
                "name": "Trikk",
                "joinphrase": " & ",
                "artist": {"name": "Trikk", "id": "e54ff6a7-88f3-41c7-b2d3-0247ddf4a283"}
            },
            {
                "name": "MEUTE",
                "joinphrase": "",
                "artist": {"name": "MEUTE", "id": "51692530-fb26-4626-9ca1-703aac6f2bc4"}
            }
        ]);
        let credits = ArtistCredits::from_musicbrainz("Trikk;MEUTE", &value).unwrap();
        assert_eq!(credits.display_credit, "Trikk & MEUTE");
        assert_eq!(credits.raw_artist, "Trikk;MEUTE");
        assert_eq!(credits.credits[0].source, CreditSource::MusicBrainz);
        assert_eq!(
            ArtistCredits::identity_key(&credits.credits[1]),
            "mbid:51692530-fb26-4626-9ca1-703aac6f2bc4"
        );
    }

    #[test]
    fn split_credits_keep_one_joint_scrobble_string() {
        let raw = "Mariah Carey, Krayzie Bone & Wish Bone";
        let credits = ArtistCredits::from_resolved(
            raw,
            vec![
                ArtistCredit {
                    name: "Mariah Carey".into(),
                    credited_name: "Mariah Carey".into(),
                    artist_mbid: None,
                    join_phrase: ", ".into(),
                    role: CreditRole::Main,
                    source: CreditSource::UserCorrection,
                },
                ArtistCredit {
                    name: "Krayzie Bone".into(),
                    credited_name: "Krayzie Bone".into(),
                    artist_mbid: None,
                    join_phrase: " & ".into(),
                    role: CreditRole::Featured,
                    source: CreditSource::UserCorrection,
                },
                ArtistCredit {
                    name: "Wish Bone".into(),
                    credited_name: "Wish Bone".into(),
                    artist_mbid: None,
                    join_phrase: String::new(),
                    role: CreditRole::Featured,
                    source: CreditSource::UserCorrection,
                },
            ],
        )
        .with_scrobble_artist(raw);
        assert_eq!(credits.credits.len(), 3);
        assert_eq!(credits.display_credit, raw);
        assert_eq!(credits.scrobble_artist(), raw);
        assert_eq!(credits.raw_artist, raw);
    }

    #[test]
    fn an_older_cache_entry_defaults_scrobbling_to_the_raw_artist() {
        let value = serde_json::json!({
            "raw_artist": "Mariah Carey & Boyz II Men",
            "credits": [],
            "display_credit": "Mariah Carey & Boyz II Men"
        });
        let credits: ArtistCredits = serde_json::from_value(value).unwrap();
        assert_eq!(credits.scrobble_artist(), "Mariah Carey & Boyz II Men");
        assert!(credits.scrobble_artist.is_none());
    }

    #[test]
    fn scrobble_override_survives_serialization() {
        let credits = ArtistCredits::from_local("Mariah Carey & Dru Hill")
            .with_scrobble_artist("Mariah Carey & Dru Hill");
        let value = serde_json::to_value(&credits).unwrap();
        assert_eq!(value["scrobble_artist"], "Mariah Carey & Dru Hill");
        let round_trip: ArtistCredits = serde_json::from_value(value).unwrap();
        assert_eq!(round_trip, credits);
    }

    #[test]
    fn a_missing_value_is_an_empty_credit_not_an_artist() {
        let credits = ArtistCredits::from_local("  ");
        assert!(credits.credits.is_empty());
        assert!(credits.display_credit.is_empty());
        assert_eq!(credits.raw_artist, "  ");
    }

    #[test]
    fn title_feature_evidence_credits_named_artists_without_changing_the_title() {
        let credits = ArtistCredits::from_local("DJ Blyatman;$ana;Vale42")
            .with_title_featured("Adidas (feat. $ana & Vale42)");
        assert_eq!(credits.raw_artist, "DJ Blyatman;$ana;Vale42");
        assert_eq!(credits.credits.len(), 3);
        assert_eq!(credits.credits[0].name, "DJ Blyatman");
        assert_eq!(credits.credits[0].role, CreditRole::Main);
        assert_eq!(credits.credits[0].join_phrase, " feat. ");
        assert_eq!(credits.credits[1].name, "$ana");
        assert_eq!(credits.credits[1].role, CreditRole::Featured);
        assert_eq!(credits.credits[1].join_phrase, " & ");
        assert_eq!(credits.credits[2].name, "Vale42");
        assert_eq!(credits.credits[2].role, CreditRole::Featured);
        assert_eq!(credits.credits[2].join_phrase, "");
        assert_eq!(credits.display_credit, "DJ Blyatman feat. $ana & Vale42");
    }

    #[test]
    fn title_feature_does_not_promote_an_unlisted_lead_or_split_ambiguity() {
        let unchanged =
            ArtistCredits::from_local("Alpha;Beta").with_title_featured("Song (feat. Gamma)");
        assert_eq!(unchanged.display_credit, "Alpha \u{00b7} Beta");
        assert_eq!(unchanged.credits[1].role, CreditRole::Collaborator);

        let combined = ArtistCredits::from_local("DJ Blyatman;$ana & Vale42")
            .with_title_featured("Adidas (ft $ana & Vale42)");
        assert_eq!(combined.display_credit, "DJ Blyatman feat. $ana & Vale42");
        assert_eq!(combined.credits[1].role, CreditRole::Featured);
    }

    #[test]
    fn three_credit_join_phrases_are_ordered() {
        let value = serde_json::json!([
            {"name": "Katseye", "joinphrase": ", ", "artist": {"name": "Katseye"}},
            {"name": "Illit", "joinphrase": " & ", "artist": {"name": "Illit"}},
            {"name": "LE SSERAFIM", "joinphrase": "", "artist": {"name": "LE SSERAFIM"}}
        ]);
        let credits = ArtistCredits::from_musicbrainz("Katseye;Illit;LE SSERAFIM", &value).unwrap();
        assert_eq!(credits.display_credit, "Katseye, Illit & LE SSERAFIM");
        assert_eq!(credits.credits.len(), 3);
    }

    #[test]
    fn comma_collaboration_evidence_splits_itzy_and_keeps_comma_names() {
        let oliver_title = "TING TING TING (with Oliver Heldens)";
        let oliver = ArtistCredits::from_local("ITZY, Oliver Heldens")
            .with_title_featured(oliver_title)
            .with_collaboration_evidence(oliver_title, "ITZY");
        assert_eq!(
            oliver
                .credits
                .iter()
                .map(|credit| credit.name.as_str())
                .collect::<Vec<_>>(),
            vec!["ITZY", "Oliver Heldens"]
        );
        assert_eq!(oliver.credits[0].role, CreditRole::Collaborator);
        assert_eq!(oliver.credits[1].role, CreditRole::Collaborator);
        assert_eq!(oliver.display_credit, "ITZY, Oliver Heldens");
        assert_eq!(oliver.raw_artist, "ITZY, Oliver Heldens");

        let weapon_title = "Weapon (With Newnion, FLOOR) (Prod.Czaer)";
        let weapon = ArtistCredits::from_local("ITZY, Czaer")
            .with_title_featured(weapon_title)
            .with_collaboration_evidence(weapon_title, "Various Artists");
        assert_eq!(
            weapon
                .credits
                .iter()
                .map(|credit| credit.name.as_str())
                .collect::<Vec<_>>(),
            vec!["ITZY", "Czaer"]
        );
        assert_eq!(weapon.display_credit, "ITZY, Czaer");

        let j_balvin = ArtistCredits::from_local("J Balvin, Dua Lipa, Bad Bunny feat. Tainy")
            .with_title_featured("Un dia (One Day)")
            .with_collaboration_evidence("Un dia (One Day)", "Dua Lipa");
        assert_eq!(
            j_balvin
                .credits
                .iter()
                .map(|credit| credit.name.as_str())
                .collect::<Vec<_>>(),
            vec!["J Balvin", "Dua Lipa", "Bad Bunny", "Tainy"]
        );
        assert_eq!(j_balvin.credits[3].role, CreditRole::Featured);
        assert_eq!(
            j_balvin.display_credit,
            "J Balvin, Dua Lipa, Bad Bunny feat. Tainy"
        );

        let earth = ArtistCredits::from_local("Earth, Wind & Fire")
            .with_title_featured("September")
            .with_collaboration_evidence("September", "Earth, Wind & Fire");
        assert_eq!(earth.credits.len(), 1);
        assert_eq!(earth.credits[0].name, "Earth, Wind & Fire");
        assert_eq!(earth.credits[0].role, CreditRole::Main);

        let unresolved = ArtistCredits::from_local("INJI, Eddie Zuko")
            .with_title_featured("DROP TOP")
            .with_collaboration_evidence("DROP TOP", "");
        assert_eq!(unresolved.credits.len(), 1);
        assert_eq!(unresolved.credits[0].name, "INJI, Eddie Zuko");

        let inji = ArtistCredits::from_local("INJI, Eddie Zuko")
            .with_title_featured("DROP TOP")
            .with_collaboration_evidence("DROP TOP", "INJI");
        assert_eq!(inji.credits.len(), 2);
        assert_eq!(inji.credits[0].name, "INJI");
        assert_eq!(inji.credits[1].name, "Eddie Zuko");
    }
}
