//! Get Info data, metadata validation and the library-only metadata edit.
//! Audio-file tag writing remains a separate, explicit operation.
use crate::{
    album_artwork,
    ui::{ArtistToken, InfoData, InfoPair},
    view::LibraryView,
};
use eternal_core::artist_credits::{ArtistCredits, CreditRole};
use eternal_core::{ExplicitEdit, TitleAlias, Track, TrackId, TrackMetadataEdit};
use slint::{Model, ModelRc, SharedString, VecModel};
use std::rc::Rc;

pub struct InfoSession {
    rows: Vec<TrackId>,
    index: usize,
}

impl InfoSession {
    pub fn for_track(track: TrackId) -> Self {
        Self {
            rows: vec![track],
            index: 0,
        }
    }
    pub fn open(view: &LibraryView, row: i32) -> Option<Self> {
        view.track_at(row)?;
        Some(Self {
            rows: view.visible.clone(),
            index: row as usize,
        })
    }
    pub fn current(&self) -> TrackId {
        self.rows[self.index]
    }
    pub fn has_previous(&self) -> bool {
        self.index > 0
    }
    pub fn has_next(&self) -> bool {
        self.index + 1 < self.rows.len()
    }
    pub fn navigate(&mut self, delta: i32) -> bool {
        let next = match delta {
            -1 if self.has_previous() => self.index - 1,
            1 if self.has_next() => self.index + 1,
            _ => return false,
        };
        self.index = next;
        true
    }
}

use crate::media_import::source_path;

/// Human-readable file size shared by Get Info and the library table.
/// Megabyte values use decimal MB (1,000,000 bytes), matching the table.
pub(crate) fn format_file_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{:.0} KB", bytes as f64 / 1_000.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn populate(window: &crate::ui::AppWindow, view: &LibraryView, session: &InfoSession) -> bool {
    let Some(track) = view.library.track(session.current()) else {
        return false;
    };
    let overrides = crate::artist_credit_overrides();
    let key = eternal_sync::artist_credit_key(
        track.artist.as_deref().unwrap_or_default(),
        track.display_name(),
        track.display_album(),
    );
    window.set_info_data(data_with_credits(track, overrides.get(&key)));
    window.set_info_metadata_status("".into());
    window.set_info_metadata_error(false);
    // Preparation runs on the artwork worker, which publishes the cover and the
    // gallery when this song's snapshot is ready. Clear the previous song's
    // cover and pictures first so a song with no readable file cannot leave the
    // last song's gallery on screen.
    window.set_info_has_artwork(false);
    window.set_info_artwork(slint::Image::default());
    window.set_info_artwork_items(ModelRc::new(VecModel::default()));
    window.set_info_artwork_selected(0);
    window.set_info_artwork_primary(
        album_artwork::primary_index(&album_artwork::AlbumRef::from_track(track)).unwrap_or(0)
            as i32,
    );
    window.set_info_has_previous(session.has_previous());
    window.set_info_has_next(session.has_next());
    true
}

fn pairs(values: Vec<(&str, Option<String>)>) -> ModelRc<InfoPair> {
    Rc::new(VecModel::from(
        values
            .into_iter()
            .map(|(label, value)| InfoPair {
                label: label.into(),
                value: value.unwrap_or_else(|| "—".into()).into(),
            })
            .collect::<Vec<_>>(),
    ))
    .into()
}

/// The importer writes `Eternal <version> CD import; discid=<id>` into the
/// track comment, which is also carried by the library XML. Reading that
/// marker back keeps the source and version visible after a restart without
/// adding a second provenance field. A hand-written comment that merely
/// mentions a disc import is not treated as importer provenance.
fn cd_import_label(comment: Option<&str>) -> Option<String> {
    let comment = comment?.trim();
    let (prefix, _) = comment.split_once(" CD import")?;
    let version = prefix.trim().strip_prefix("Eternal ")?;
    if version.is_empty() {
        return Some("Imported from CD using Eternal".into());
    }
    Some(format!("Imported from CD using Eternal {version}"))
}

/// Convert the editable sheet values into a validated library edit.
///
/// Empty text clears an optional field. A malformed year or number is rejected
/// before the library is touched rather than being silently dropped.
pub fn metadata_edit(info: &InfoData) -> Result<TrackMetadataEdit, String> {
    let text = |value: &str| {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_owned())
    };
    let number = |value: &str, label: &str| -> Result<Option<u32>, String> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(None);
        }
        let parsed = value
            .parse::<u32>()
            .map_err(|_| format!("{label} must be a whole number."))?;
        if parsed == 0 {
            return Err(format!("{label} must be 1 or greater."));
        }
        Ok(Some(parsed))
    };
    let name = info.name.trim();
    if name.is_empty() {
        return Err("Song name cannot be empty.".into());
    }
    let year = {
        let value = info.year.trim();
        if value.is_empty() {
            None
        } else {
            let parsed = value
                .parse::<i32>()
                .map_err(|_| "Year must be a whole number.".to_owned())?;
            (parsed > 0).then_some(parsed)
        }
    };
    let compilation = match info.compilation.trim().to_lowercase().as_str() {
        "" | "\u{2014}" | "-" => None,
        "yes" | "true" | "1" => Some(true),
        "no" | "false" | "0" => Some(false),
        _ => return Err("Compilation must be Yes or No.".into()),
    };
    let alternate_title = info.alternate_title.trim();
    let alternate_titles = if alternate_title.is_empty() {
        Some(Vec::new())
    } else {
        Some(vec![TitleAlias {
            title: alternate_title.to_owned(),
            language: info.alternate_language.trim().to_owned(),
            kind: info.alternate_kind.trim().to_owned(),
            source: "manual".to_owned(),
        }])
    };
    Ok(TrackMetadataEdit {
        name: Some(name.to_owned()),
        artist: text(&info.artist),
        album: text(&info.album),
        album_artist: text(&info.album_artist),
        composer: text(&info.composer),
        grouping: text(&info.grouping),
        comment: text(&info.comments),
        genre: text(&info.genre),
        year,
        track_number: number(&info.track_number, "Track number")?,
        disc_number: number(&info.disc_number, "Disc number")?,
        compilation,
        explicit: if info.explicit_known {
            if info.explicit {
                ExplicitEdit::Explicit
            } else {
                ExplicitEdit::Clean
            }
        } else {
            ExplicitEdit::Unknown
        },
        alternate_titles,
    })
}

fn display_chip_name(value: &str) -> String {
    if value.contains(';') {
        value
            .split(';')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{00b7} ")
    } else {
        value.trim().to_owned()
    }
}

fn chip_names_from_credits(credits: &ArtistCredits) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for credit in &credits.credits {
        let label = if credit.credited_name.trim().is_empty() {
            &credit.name
        } else {
            &credit.credited_name
        };
        let mut label = display_chip_name(label);
        if label.is_empty() {
            continue;
        }
        if credit.role == CreditRole::Featured {
            label = format!("feat. {label}");
        }
        if !names
            .iter()
            .any(|existing| existing.to_lowercase() == label.to_lowercase())
        {
            names.push(label);
        }
    }
    names
}

fn raw_chip_fallback(raw: Option<&str>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if let Some(raw) = raw {
        for part in raw.split(';') {
            let label = display_chip_name(part);
            if !label.is_empty()
                && !names
                    .iter()
                    .any(|existing| existing.to_lowercase() == label.to_lowercase())
            {
                names.push(label);
            }
        }
    }
    names
}

/// Compact, instantly identifiable quality chips for the Get Info header.
/// They only describe fields that were actually probed or imported; missing
/// information stays absent rather than being guessed.
pub fn codec_chips(track: &Track) -> Vec<String> {
    let format = quality_format(track);
    let lossless = format.as_deref().is_some_and(is_lossless_format);
    let lossy = format.as_deref().is_some_and(is_lossy_format);
    let mut chips = Vec::new();
    if let Some(format) = format {
        chips.push(format);
    }
    let resolution = resolution_label(track);
    let hi_res = !lossy
        && (track.bit_depth.is_some_and(|depth| depth > 16)
            || track.sample_rate_hz.is_some_and(|rate| rate > 48_000));
    if hi_res {
        chips.push("Hi-Res".into());
    } else if lossless {
        chips.push("Lossless".into());
    }
    if let Some(resolution) = resolution {
        chips.push(resolution);
    }
    if !lossless {
        if let Some(rate) = track.bit_rate_kbps.filter(|rate| *rate > 0) {
            chips.push(if rate >= 1000 {
                format!("{:.2} mbps", rate as f32 / 1000.0)
            } else {
                format!("{rate} kbps")
            });
        }
    }
    chips
}

fn quality_format(track: &Track) -> Option<String> {
    if let Some(kind) = track.kind.as_deref() {
        let normalized = kind.trim().to_ascii_lowercase();
        let mapped = match normalized.as_str() {
            "flac audio file" => Some("FLAC"),
            "mpeg audio file" => Some("MP3"),
            "aac audio file" => Some("AAC"),
            "apple lossless audio file" => Some("ALAC"),
            "ogg vorbis audio file" => Some("Ogg Vorbis"),
            "opus audio file" => Some("Opus"),
            "wav audio file" => Some("WAV"),
            "aiff audio file" => Some("AIFF"),
            "core audio audio file" => Some("CAF"),
            _ => None,
        };
        if let Some(label) = mapped {
            return Some(label.to_owned());
        }
    }
    if let Some(extension) = track
        .path
        .as_deref()
        .and_then(|path| std::path::Path::new(path).extension())
        .and_then(|extension| extension.to_str())
    {
        let extension = extension
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        if !extension.is_empty() {
            return Some(match extension.as_str() {
                "flac" => "FLAC".into(),
                "mp3" => "MP3".into(),
                "m4a" | "mp4" => "M4A".into(),
                "aac" => "AAC".into(),
                "alac" => "ALAC".into(),
                "wav" => "WAV".into(),
                "aif" | "aiff" => "AIFF".into(),
                "ogg" => "Ogg Vorbis".into(),
                "opus" => "Opus".into(),
                other => other.to_ascii_uppercase(),
            });
        }
    }
    track.kind.as_deref().and_then(|kind| {
        let cleaned = kind
            .trim()
            .trim_end_matches(" audio file")
            .trim_end_matches(" Audio File")
            .trim();
        (!cleaned.is_empty()).then(|| cleaned.to_ascii_uppercase())
    })
}

fn is_lossless_format(format: &str) -> bool {
    matches!(
        format.to_ascii_uppercase().as_str(),
        "FLAC" | "ALAC" | "WAV" | "AIFF" | "PCM" | "DSF" | "DFF"
    )
}

fn is_lossy_format(format: &str) -> bool {
    matches!(
        format.to_ascii_uppercase().as_str(),
        "MP3" | "AAC" | "M4A" | "OGG VORBIS" | "OPUS" | "WMA"
    )
}

fn resolution_label(track: &Track) -> Option<String> {
    let rate = track.sample_rate_hz.filter(|rate| *rate > 0).map(|rate| {
        if rate % 1000 == 0 {
            format!("{} kHz", rate / 1000)
        } else {
            format!("{:.1} kHz", rate as f32 / 1000.0)
        }
    });
    match (track.bit_depth.filter(|depth| *depth > 0), rate) {
        (Some(depth), Some(rate)) => Some(format!("{depth}-bit / {rate}")),
        (None, Some(rate)) => Some(rate),
        (Some(depth), None) => Some(format!("{depth}-bit")),
        (None, None) => None,
    }
}

/// Performer chips for one track: resolved credits win, then local tags.
/// Semicolon-separated raw credits are split, featured acts keep `feat.`,
/// and duplicate names collapse.
pub fn performer_chips(track: &Track, resolved: Option<&ArtistCredits>) -> Vec<String> {
    let local = ArtistCredits::from_local(track.artist.as_deref().unwrap_or_default());
    let credits = resolved.unwrap_or(&local);
    let mut names = chip_names_from_credits(credits);
    if names.is_empty() {
        names = raw_chip_fallback(track.artist.as_deref());
    }
    names
}

/// Album Artist credit chips, separate from the track performer tag.
pub fn album_artist_chips(track: &Track) -> Vec<String> {
    let credits = ArtistCredits::from_local(track.album_artist.as_deref().unwrap_or_default());
    let mut names = chip_names_from_credits(&credits);
    if names.is_empty() {
        names = raw_chip_fallback(track.album_artist.as_deref());
    }
    names
}

/// Render a raw Artist tag as display text without exposing the local
/// semicolon separator. The stored raw value is not modified here.
pub fn display_artist_for_raw(raw: &str) -> String {
    let credits = ArtistCredits::from_local(raw);
    if credits.display_credit.trim().is_empty() {
        display_chip_name(raw)
    } else {
        credits.display_credit
    }
}

fn performer_name_from_chip(chip: &str) -> (&str, bool) {
    if let Some(name) = chip.strip_prefix("feat. ") {
        (name.trim(), true)
    } else {
        (chip.trim(), false)
    }
}

/// Convert editable performer chips back into the canonical raw Artist tag:
/// equal/main performers use the documented semicolon separator and featured
/// guests use leading `feat.` segments so roles survive a round trip.
pub fn chips_to_raw_artist(chips: &[String]) -> String {
    let mut main = Vec::new();
    let mut featured = Vec::new();
    for chip in chips {
        let (name, is_featured) = performer_name_from_chip(chip);
        if name.is_empty() {
            continue;
        }
        if is_featured {
            featured.push(name);
        } else {
            main.push(name);
        }
    }
    if main.is_empty() && featured.len() == 1 {
        return format!("feat. {}", featured[0]);
    }
    let mut raw = String::new();
    for name in main {
        if !raw.is_empty() {
            raw.push(eternal_core::artist_credits::LOCAL_SEPARATOR);
        }
        raw.push_str(name);
    }
    for guest in featured {
        if !raw.is_empty() {
            raw.push(eternal_core::artist_credits::LOCAL_SEPARATOR);
        }
        raw.push_str("feat. ");
        raw.push_str(guest);
    }
    raw
}

/// Add one or more artist chips from typed text. Semicolons split the shared
/// local artist form (`Dua Lipa; Angele`), a leading `feat.`/`ft.`/`featuring`
/// marker creates a featured guest chip, and names already listed are skipped
/// case-insensitively. Returns how many chips were added.
pub fn add_artists_from_text(chips: &mut Vec<String>, text: &str) -> Result<usize, String> {
    let parts: Vec<&str> = text
        .split(eternal_core::artist_credits::LOCAL_SEPARATOR)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return Err("Enter an artist name.".into());
    }
    let mut added = 0usize;
    for part in parts {
        let lower = part.to_ascii_lowercase();
        let mut name = part;
        let mut featured = false;
        for marker in [
            "featuring ",
            "feat. ",
            "feat.",
            "ft. ",
            "ft.",
            "feat ",
            "ft ",
        ] {
            if lower.starts_with(marker) {
                name = part[marker.len()..].trim();
                featured = true;
                break;
            }
        }
        if name.is_empty() {
            continue;
        }
        if name.contains(eternal_core::artist_credits::LOCAL_SEPARATOR) {
            return Err("Artist names cannot contain a semicolon.".into());
        }
        if chips.iter().any(|chip| {
            let (existing, _) = performer_name_from_chip(chip);
            existing.eq_ignore_ascii_case(name)
        }) {
            continue;
        }
        chips.push(if featured {
            format!("feat. {name}")
        } else {
            name.to_owned()
        });
        added += 1;
    }
    if added == 0 {
        return Err("Those artists are already listed.".into());
    }
    Ok(added)
}

/// Toggle one chip between a main collaborator and a featured guest. The
/// underlying artist name and identity never change.
pub fn toggle_performer_featured(chips: &mut Vec<String>, index: usize) -> bool {
    let Some(chip) = chips.get(index) else {
        return false;
    };
    let (name, featured) = performer_name_from_chip(chip);
    let name = name.to_owned();
    if name.is_empty() {
        return false;
    }
    chips[index] = if featured {
        name
    } else {
        format!("feat. {name}")
    };
    true
}

/// Remove one performer chip by index. Returns whether an entry was removed.
pub fn remove_performer_chip(chips: &mut Vec<String>, index: usize) -> bool {
    if index < chips.len() {
        chips.remove(index);
        true
    } else {
        false
    }
}

/// Presentation symbols offered in the Sorting tab for equal-billed
/// collaborator credits.
pub fn collaboration_style_symbol(style: &str) -> &'static str {
    match style {
        "x" => "x",
        "amp" => "&",
        "plus" => "+",
        _ => "\u{00b7}",
    }
}

pub fn collaboration_style_for_credits(credits: &ArtistCredits) -> &'static str {
    for pair in credits.credits.windows(2) {
        if pair[0].role == CreditRole::Featured || pair[1].role == CreditRole::Featured {
            continue;
        }
        match pair[0].join_phrase.trim() {
            "x" => return "x",
            "&" => return "amp",
            "+" => return "plus",
            _ => {}
        }
    }
    "dot"
}

pub fn apply_collaboration_style(credits: &ArtistCredits, style: &str) -> ArtistCredits {
    credits.with_collaborator_separator(collaboration_style_symbol(style))
}

fn chip_token(chip: &str) -> ArtistToken {
    let (name, featured) = performer_name_from_chip(chip);
    ArtistToken {
        name: name.to_owned().into(),
        featured,
    }
}

fn chip_tokens(chips: Vec<String>) -> ModelRc<ArtistToken> {
    Rc::new(VecModel::from(
        chips
            .iter()
            .map(|chip| chip_token(chip))
            .collect::<Vec<_>>(),
    ))
    .into()
}

fn chip_strings_from_tokens(model: &ModelRc<ArtistToken>) -> Vec<String> {
    (0..model.row_count())
        .filter_map(|index| model.row_data(index))
        .map(|token| {
            if token.featured {
                format!("feat. {}", token.name)
            } else {
                token.name.to_string()
            }
        })
        .collect()
}

pub fn artist_chip_strings(info: &InfoData) -> Vec<String> {
    chip_strings_from_tokens(&info.artist_chips)
}

pub fn album_artist_chip_strings(info: &InfoData) -> Vec<String> {
    chip_strings_from_tokens(&info.album_artist_chips)
}

fn set_artist_chips(info: &mut InfoData, chips: Vec<String>) {
    let raw = chips_to_raw_artist(&chips);
    let credits = ArtistCredits::from_local(&raw);
    let styled = apply_collaboration_style(&credits, info.collaboration_style.as_str());
    info.display_artist = if styled.display_credit.trim().is_empty() {
        display_chip_name(&raw).into()
    } else {
        styled.display_credit.into()
    };
    info.artist = raw.into();
    info.artist_chips = chip_tokens(chips);
}

fn set_album_artist_chips(info: &mut InfoData, chips: Vec<String>) {
    let raw = chips_to_raw_artist(&chips);
    info.album_artist = raw.into();
    info.album_artist_chips = chip_tokens(chips);
}

/// Add typed artist names to the Artist field and refresh the draft's raw
/// Artist, display credit and chips together.
pub fn add_artist_text(info: &mut InfoData, text: &str) -> Result<usize, String> {
    let mut chips = artist_chip_strings(info);
    let added = add_artists_from_text(&mut chips, text)?;
    set_artist_chips(info, chips);
    Ok(added)
}

pub fn remove_artist_chip(info: &mut InfoData, index: usize) -> bool {
    let mut chips = artist_chip_strings(info);
    if !remove_performer_chip(&mut chips, index) {
        return false;
    }
    set_artist_chips(info, chips);
    true
}

pub fn toggle_artist_role(info: &mut InfoData, index: usize) -> bool {
    let mut chips = artist_chip_strings(info);
    if !toggle_performer_featured(&mut chips, index) {
        return false;
    }
    set_artist_chips(info, chips);
    true
}

/// Add typed artist names to Album Artist and refresh its raw tag and chips.
pub fn add_album_artist_text(info: &mut InfoData, text: &str) -> Result<usize, String> {
    let mut chips = album_artist_chip_strings(info);
    let added = add_artists_from_text(&mut chips, text)?;
    set_album_artist_chips(info, chips);
    Ok(added)
}

pub fn remove_album_artist_chip(info: &mut InfoData, index: usize) -> bool {
    let mut chips = album_artist_chip_strings(info);
    if !remove_performer_chip(&mut chips, index) {
        return false;
    }
    set_album_artist_chips(info, chips);
    true
}

pub fn toggle_album_artist_role(info: &mut InfoData, index: usize) -> bool {
    let mut chips = album_artist_chip_strings(info);
    if !toggle_performer_featured(&mut chips, index) {
        return false;
    }
    set_album_artist_chips(info, chips);
    true
}

/// Update the presentation-only collaboration separator preview. Raw tags and
/// the stored artist list are untouched.
pub fn set_collaboration_style(info: &mut InfoData, style: &str) {
    let chips = artist_chip_strings(info);
    let from_chips = chips_to_raw_artist(&chips);
    let raw = if from_chips.trim().is_empty() {
        info.artist.to_string()
    } else {
        from_chips
    };
    let credits = ArtistCredits::from_local(&raw);
    let styled = apply_collaboration_style(&credits, style);
    info.display_artist = if styled.display_credit.trim().is_empty() {
        display_chip_name(&raw).into()
    } else {
        styled.display_credit.into()
    };
    info.collaboration_style = style.into();
    info.collaboration_style_custom = true;
}

fn data_with_credits(track: &Track, resolved: Option<&ArtistCredits>) -> InfoData {
    let text = |value: &Option<String>| value.clone().unwrap_or_default().into();
    let number = |value: Option<u32>| value.map(|n| n.to_string()).unwrap_or_default().into();
    let local_credits = ArtistCredits::from_local(track.artist.as_deref().unwrap_or_default());
    let display_credits = resolved.unwrap_or(&local_credits);
    let display_artist = if display_credits.display_credit.trim().is_empty() {
        display_chip_name(track.artist.as_deref().unwrap_or_default())
    } else {
        display_credits.display_credit.clone()
    };
    let performer_chips = chip_tokens(performer_chips(track, resolved));
    let album_artist_chips = chip_tokens(album_artist_chips(track));
    let collaboration_style = collaboration_style_for_credits(display_credits);
    let codec_chips = Rc::new(VecModel::from(
        codec_chips(track)
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ));
    let alternate = track.alternate_titles.first();
    InfoData {
        name: track.display_name().into(),
        artist: text(&track.artist),
        display_artist: display_artist.into(),
        album: text(&track.album),
        album_artist: text(&track.album_artist),
        composer: text(&track.composer),
        grouping: text(&track.grouping),
        comments: text(&track.comment),
        genre: text(&track.genre),
        year: track.year.map(|n| n.to_string()).unwrap_or_default().into(),
        track_number: number(track.track_number),
        disc_number: number(track.disc_number),
        compilation: match track.media.is_compilation() {
            Ok(Some(true)) => "Yes",
            Ok(Some(false)) => "No",
            // The field is editable text, so an unknown value stays blank: a
            // placeholder would be submitted as the value and rejected as
            // "not Yes or No" when the dialog is saved.
            _ => "",
        }
        .into(),
        explicit: track.explicit == Some(true),
        explicit_known: track.explicit.is_some(),
        duration: track
            .duration_ms
            .map(|ms| format!("{}:{:02}", ms / 60000, ms / 1000 % 60))
            .unwrap_or_default()
            .into(),
        import_source: cd_import_label(track.comment.as_deref())
            .unwrap_or_default()
            .into(),
        location: track
            .path
            .as_deref()
            .map(|path| {
                source_path(path)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| path.into())
            })
            .unwrap_or_default()
            .into(),
        summary_left: pairs(vec![
            ("Kind", track.kind.clone()),
            ("Size", track.size_bytes.map(format_file_size)),
            ("Bit Rate", track.bit_rate_kbps.map(|v| format!("{v} kbps"))),
            (
                "Sample Rate",
                track.sample_rate_hz.map(|v| format!("{v} Hz")),
            ),
            ("Date Modified", track.date_modified.clone()),
            ("Plays", track.play_count.map(|v| v.to_string())),
            ("Last Played", track.play_date_utc.clone()),
        ]),
        summary_right: pairs(vec![
            ("Channels", track.channels.map(|v| v.to_string())),
            ("Bit Depth", track.bit_depth.map(|v| format!("{v} bit"))),
        ]),
        artist_chips: performer_chips.into(),
        album_artist_chips: album_artist_chips.into(),
        collaboration_style: collaboration_style.into(),
        collaboration_style_custom: false,
        codec_chips: codec_chips.into(),
        alternate_title: alternate
            .map(|alias| alias.title.clone())
            .unwrap_or_default()
            .into(),
        alternate_language: alternate
            .map(|alias| alias.language.clone())
            .unwrap_or_default()
            .into(),
        alternate_kind: alternate
            .map(|alias| alias.kind.clone())
            .unwrap_or_else(|| "translation".into())
            .into(),
    }
}

/// Unresolved local-tag view; `populate` applies the resolver override cache.
pub fn data(track: &Track) -> InfoData {
    data_with_credits(track, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;
    #[test]
    fn file_size_displays_in_megabytes_in_get_info() {
        assert_eq!(format_file_size(13_762_408), "13.8 MB");
        assert_eq!(format_file_size(1_500_000), "1.5 MB");
        assert_eq!(format_file_size(12_000), "12 KB");
        assert_eq!(format_file_size(900), "900 B");
        let info = data(&Track {
            size_bytes: Some(13_762_408),
            ..Default::default()
        });
        let rows: Vec<String> = (0..info.summary_left.row_count())
            .filter_map(|index| info.summary_left.row_data(index))
            .map(|pair| format!("{}={}", pair.label, pair.value))
            .collect();
        assert!(rows.iter().any(|row| row == "Size=13.8 MB"), "{rows:?}");
        assert!(!rows.iter().any(|row| row.contains("bytes")), "{rows:?}");
    }

    #[test]
    fn codec_chips_describe_codec_resolution_and_hi_res() {
        let hi_res = Track {
            kind: Some("FLAC audio file".into()),
            path: Some("/music/track.flac".into()),
            bit_depth: Some(24),
            sample_rate_hz: Some(96_000),
            bit_rate_kbps: Some(2304),
            ..Default::default()
        };
        assert_eq!(
            codec_chips(&hi_res),
            vec!["FLAC", "Hi-Res", "24-bit / 96 kHz"]
        );

        let cd_lossless = Track {
            kind: Some("FLAC audio file".into()),
            bit_depth: Some(16),
            sample_rate_hz: Some(44_100),
            ..Default::default()
        };
        assert_eq!(
            codec_chips(&cd_lossless),
            vec!["FLAC", "Lossless", "16-bit / 44.1 kHz"]
        );

        let lossy = Track {
            kind: Some("MPEG audio file".into()),
            path: Some("/music/track.mp3".into()),
            sample_rate_hz: Some(44_100),
            bit_depth: None,
            bit_rate_kbps: Some(320),
            ..Default::default()
        };
        assert_eq!(codec_chips(&lossy), vec!["MP3", "44.1 kHz", "320 kbps"]);

        let alac = Track {
            kind: Some("Apple Lossless audio file".into()),
            bit_depth: Some(24),
            sample_rate_hz: Some(48_000),
            ..Default::default()
        };
        assert_eq!(
            codec_chips(&alac),
            vec!["ALAC", "Hi-Res", "24-bit / 48 kHz"]
        );

        assert!(codec_chips(&Track::default()).is_empty());
    }

    #[test]
    fn artwork_accepts_imported_native_paths_and_xml_file_urls() {
        let native = std::env::temp_dir().join("artwork-100%20-cover.flac");
        assert_eq!(source_path(native.to_str().unwrap()), Some(native));
        assert_eq!(
            source_path("file:///C:/Example/Music/a%20cover.flac"),
            Some(std::path::PathBuf::from("C:/Example/Music/a cover.flac"))
        );
        assert!(source_path("https://example.invalid/cover.flac").is_none());
        assert!(source_path("").is_none());
    }

    #[test]
    fn cd_import_comment_becomes_a_source_label() {
        let info = data(&Track {
            comment: Some("Eternal 0.1.0 CD import; discid=disc-id".into()),
            ..Default::default()
        });
        assert_eq!(
            info.import_source.as_str(),
            "Imported from CD using Eternal 0.1.0"
        );

        let unrelated = data(&Track {
            comment: Some("A favourite from a CD import".into()),
            ..Default::default()
        });
        assert!(unrelated.import_source.is_empty());
    }

    #[test]
    fn metadata_edit_clears_blanks_and_rejects_bad_values() {
        let mut info = data(&Track {
            name: Some("Old name".into()),
            artist: Some("Old artist".into()),
            album: Some("Old album".into()),
            year: Some(2020),
            ..Default::default()
        });
        info.name = "New name".into();
        info.artist = "".into();
        info.year = "".into();
        info.track_number = "2".into();
        info.disc_number = "1".into();
        info.compilation = "Yes".into();
        let edit = metadata_edit(&info).expect("valid edit");
        assert_eq!(edit.name.as_deref(), Some("New name"));
        assert_eq!(edit.artist, None);
        assert_eq!(edit.year, None);
        assert_eq!(edit.track_number, Some(2));
        assert_eq!(edit.compilation, Some(true));
        assert_eq!(edit.explicit, ExplicitEdit::Unknown);
        info.explicit_known = true;
        info.explicit = true;
        assert_eq!(
            metadata_edit(&info).unwrap().explicit,
            ExplicitEdit::Explicit
        );
        info.explicit = false;
        assert_eq!(metadata_edit(&info).unwrap().explicit, ExplicitEdit::Clean);

        info.year = "not a year".into();
        assert!(metadata_edit(&info).is_err());
        info.year = "".into();
        info.name = "   ".into();
        assert!(metadata_edit(&info).is_err());
        info.name = "New name".into();
        info.track_number = "0".into();
        assert!(metadata_edit(&info).is_err());
        info.track_number = "2".into();
        info.compilation = "yes".into();
        assert_eq!(metadata_edit(&info).unwrap().compilation, Some(true));
        info.compilation = "sometimes".into();
        assert!(metadata_edit(&info).is_err());
    }

    #[test]
    fn empty_metadata_stays_absent_rather_than_becoming_a_zero_or_playing_track() {
        let info = data(&Track::default());
        assert_eq!(info.name.as_str(), "(unknown)");
        assert!(info.artist.is_empty());
        assert!(info.year.is_empty());
        assert!(info.location.is_empty());
        assert!(info.compilation.is_empty());
        assert!(!info.explicit);
        assert!(!info.explicit_known);
        assert_eq!(
            info.summary_left.row_data(5).unwrap().value.as_str(),
            "\u{2014}"
        );
        let info = data(&Track {
            name: Some("Selected".into()),
            play_count: Some(0),
            ..Default::default()
        });
        assert_eq!(info.name.as_str(), "Selected");
        assert_eq!(info.summary_left.row_data(5).unwrap().value.as_str(), "0");
    }

    #[test]
    fn unknown_compilation_can_be_saved_without_editing_the_field() {
        let info = data(&Track::default());
        let edit = metadata_edit(&info).expect("blank compilation is not an error");
        assert_eq!(edit.compilation, None);
        for placeholder in ["\u{2014}", "-"] {
            let mut info = info.clone();
            info.compilation = placeholder.into();
            assert_eq!(
                metadata_edit(&info)
                    .expect("placeholder is treated as unset")
                    .compilation,
                None
            );
        }
    }
    #[test]
    fn artists_text_splits_into_chips_and_featured_guests() {
        let mut chips = Vec::new();
        assert_eq!(
            add_artists_from_text(&mut chips, "Dua Lipa; Ang\u{00e8}le").unwrap(),
            2
        );
        assert_eq!(chips, vec!["Dua Lipa", "Ang\u{00e8}le"]);
        assert_eq!(chips_to_raw_artist(&chips), "Dua Lipa;Ang\u{00e8}le");
        assert_eq!(
            display_artist_for_raw(&chips_to_raw_artist(&chips)),
            "Dua Lipa \u{00b7} Ang\u{00e8}le"
        );

        let mut chips = vec!["Lead".to_owned()];
        assert_eq!(
            add_artists_from_text(&mut chips, "feat. Guest; Other").unwrap(),
            2
        );
        assert_eq!(chips, vec!["Lead", "feat. Guest", "Other"]);
        let raw = chips_to_raw_artist(&chips);
        assert_eq!(raw, "Lead;Other;feat. Guest");
        assert_eq!(
            display_artist_for_raw(&raw),
            "Lead \u{00b7} Other feat. Guest"
        );

        // Existing names are skipped; only new names add chips.
        assert_eq!(
            add_artists_from_text(&mut chips, "other; New Guest").unwrap(),
            1
        );
        assert_eq!(chips.last().map(String::as_str), Some("New Guest"));
        assert!(add_artists_from_text(&mut chips, "lead; OTHER").is_err());
        assert!(add_artists_from_text(&mut chips, "   ; ").is_err());

        assert!(toggle_performer_featured(&mut chips, 0));
        assert_eq!(chips[0], "feat. Lead");
        assert!(toggle_performer_featured(&mut chips, 0));
        assert_eq!(chips[0], "Lead");
        assert!(!toggle_performer_featured(&mut chips, 99));

        assert!(remove_performer_chip(&mut chips, 2));
        assert_eq!(chips, vec!["Lead", "feat. Guest", "New Guest"]);
        assert!(!remove_performer_chip(&mut chips, 99));

        let mut feature_only = vec!["feat. Solo Guest".to_owned()];
        assert_eq!(chips_to_raw_artist(&feature_only), "feat. Solo Guest");
        feature_only.push("Main".into());
        assert_eq!(chips_to_raw_artist(&feature_only), "Main;feat. Solo Guest");
    }

    #[test]
    fn artist_and_album_artist_share_the_inline_token_editor_contract() {
        let mut info = data(&Track {
            name: Some("Track".into()),
            artist: Some("Lead".into()),
            album_artist: Some("Album Artist".into()),
            ..Default::default()
        });
        assert_eq!(add_artist_text(&mut info, "Guest; Second").unwrap(), 2);
        assert_eq!(info.artist.as_str(), "Lead;Guest;Second");
        assert_eq!(
            info.display_artist.as_str(),
            "Lead \u{00b7} Guest \u{00b7} Second"
        );
        assert_eq!(artist_chip_strings(&info).len(), 3);
        assert!(toggle_artist_role(&mut info, 2));
        assert_eq!(info.artist.as_str(), "Lead;Guest;feat. Second");
        assert_eq!(
            info.display_artist.as_str(),
            "Lead \u{00b7} Guest feat. Second"
        );
        assert!(remove_artist_chip(&mut info, 1));
        assert_eq!(info.artist.as_str(), "Lead;feat. Second");
        assert_eq!(artist_chip_strings(&info), vec!["Lead", "feat. Second"]);

        assert_eq!(
            add_album_artist_text(&mut info, "Second; Ang\u{00e8}le").unwrap(),
            2
        );
        assert_eq!(
            info.album_artist.as_str(),
            "Album Artist;Second;Ang\u{00e8}le"
        );
        assert_eq!(album_artist_chip_strings(&info).len(), 3);
        assert!(toggle_album_artist_role(&mut info, 2));
        assert_eq!(
            info.album_artist.as_str(),
            "Album Artist;Second;feat. Ang\u{00e8}le"
        );
        assert!(add_album_artist_text(&mut info, "second").is_err());
        assert!(remove_album_artist_chip(&mut info, 1));
        assert_eq!(
            info.album_artist.as_str(),
            "Album Artist;feat. Ang\u{00e8}le"
        );
        assert_eq!(
            metadata_edit(&info).unwrap().album_artist.as_deref(),
            Some("Album Artist;feat. Ang\u{00e8}le")
        );
    }

    #[test]
    fn collaboration_style_changes_display_credit() {
        let credits = ArtistCredits::from_local("Dua Lipa;Ang\u{00e8}le");
        assert_eq!(collaboration_style_for_credits(&credits), "dot");
        assert_eq!(
            apply_collaboration_style(&credits, "x").display_credit,
            "Dua Lipa x Ang\u{00e8}le"
        );
        assert_eq!(
            apply_collaboration_style(&credits, "amp").display_credit,
            "Dua Lipa & Ang\u{00e8}le"
        );
        assert_eq!(
            apply_collaboration_style(&credits, "plus").display_credit,
            "Dua Lipa + Ang\u{00e8}le"
        );
        let x_credits = apply_collaboration_style(&credits, "x");
        assert_eq!(collaboration_style_for_credits(&x_credits), "x");
        assert_eq!(x_credits.raw_artist, "Dua Lipa;Ang\u{00e8}le");

        let mut info = data(&Track {
            artist: Some("Dua Lipa;Ang\u{00e8}le".into()),
            ..Default::default()
        });
        set_collaboration_style(&mut info, "x");
        assert_eq!(info.display_artist.as_str(), "Dua Lipa x Ang\u{00e8}le");
        assert_eq!(info.artist.as_str(), "Dua Lipa;Ang\u{00e8}le");
        assert!(info.collaboration_style_custom);
    }

    #[test]
    fn performer_chips_split_local_collaborations_and_use_resolved_overrides() {
        let local = data(&Track {
            artist: Some("Dua Lipa;BLACKPINK".into()),
            ..Default::default()
        });
        let names: Vec<String> = (0..local.artist_chips.row_count())
            .filter_map(|index| local.artist_chips.row_data(index))
            .map(|token| token.name.to_string())
            .collect();
        assert_eq!(names, vec!["Dua Lipa", "BLACKPINK"]);
        assert!(names.iter().all(|name| !name.contains(';')));

        let track = Track {
            name: Some("Handlebars".into()),
            artist: Some("Jennie".into()),
            album: Some("Ruby".into()),
            ..Default::default()
        };
        use eternal_core::artist_credits::{ArtistCredit, CreditRole, CreditSource};
        let resolved = ArtistCredits::from_resolved(
            "Jennie",
            vec![
                ArtistCredit {
                    name: "JENNIE".into(),
                    credited_name: "JENNIE".into(),
                    artist_mbid: None,
                    join_phrase: "; ".into(),
                    role: CreditRole::Main,
                    source: CreditSource::UserCorrection,
                },
                ArtistCredit {
                    name: "Dua Lipa".into(),
                    credited_name: "Dua Lipa".into(),
                    artist_mbid: None,
                    join_phrase: String::new(),
                    role: CreditRole::Main,
                    source: CreditSource::UserCorrection,
                },
            ],
        );
        assert_eq!(
            performer_chips(&track, Some(&resolved)),
            vec!["JENNIE", "Dua Lipa"]
        );
        assert!(performer_chips(&track, Some(&resolved))
            .iter()
            .all(|name| !name.contains(';')));
        let single_album_artist = Track {
            album_artist: Some("Dua Lipa".into()),
            ..Default::default()
        };
        assert_eq!(album_artist_chips(&single_album_artist), vec!["Dua Lipa"]);
        let with_feature = Track {
            artist: Some("Dua Lipa;feat. BLACKPINK".into()),
            ..Default::default()
        };
        assert_eq!(
            performer_chips(&with_feature, None),
            vec!["Dua Lipa", "feat. BLACKPINK"]
        );
        let collaboration_album = Track {
            album_artist: Some("Dua Lipa;BLACKPINK".into()),
            ..Default::default()
        };
        assert_eq!(
            album_artist_chips(&collaboration_album),
            vec!["Dua Lipa", "BLACKPINK"]
        );
    }

    #[test]
    fn navigation_preserves_duplicate_occurrences_and_never_wraps() {
        let mut view = LibraryView::default();
        view.library.add_track(Track {
            track_id: TrackId(1),
            ..Default::default()
        });
        view.library.add_track(Track {
            track_id: TrackId(2),
            ..Default::default()
        });
        view.visible = vec![TrackId(2), TrackId(1), TrackId(2)];
        assert!(InfoSession::open(&view, -1).is_none());
        assert!(InfoSession::open(&view, 3).is_none());
        let mut session = InfoSession::open(&view, 0).unwrap();
        assert!(!session.navigate(-1));
        assert!(session.navigate(1));
        assert_eq!(session.current(), TrackId(1));
        assert!(session.navigate(1));
        assert_eq!(session.current(), TrackId(2));
        assert!(!session.has_next());
        assert!(!session.navigate(1));
        assert!(!session.navigate(10));
    }
}
