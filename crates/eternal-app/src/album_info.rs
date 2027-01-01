//! Album-level Get Info data, validation and library-only edit.
//!
//! This is deliberately separate from the per-track Get Info session. An album
//! edit applies the shared fields to every track in the selected album while
//! preserving each track's own title, numbers and credits.
use crate::{album_artwork, ui::AlbumInfoData, view::LibraryView};
use eternal_core::{ExplicitEdit, Track, TrackId, TrackMetadataEdit};

pub struct AlbumInfoSession {
    ids: Vec<TrackId>,
}

impl AlbumInfoSession {
    pub fn for_tracks(view: &LibraryView, ids: impl IntoIterator<Item = TrackId>) -> Option<Self> {
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<TrackId> = ids
            .into_iter()
            .filter(|id| view.library.track(*id).is_some())
            .filter(|id| seen.insert(*id))
            .collect();
        (!ids.is_empty()).then_some(Self { ids })
    }
}

pub struct AlbumMetadataEdit {
    pub album: String,
    pub album_artist: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub compilation: Option<bool>,
}

fn text(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn most_common<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let mut counts = std::collections::HashMap::<&str, usize>::new();
    for value in values.filter(|value| !value.trim().is_empty()) {
        *counts.entry(value).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(left.0)))
        .map(|(value, _)| value.to_owned())
        .unwrap_or_default()
}

pub fn populate(
    window: &crate::ui::AppWindow,
    view: &LibraryView,
    session: &AlbumInfoSession,
) -> bool {
    let tracks: Vec<&Track> = session
        .ids
        .iter()
        .filter_map(|id| view.library.track(*id))
        .collect();
    let Some(first) = tracks.first() else {
        return false;
    };

    let album = first
        .album
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "Unknown Album".to_owned());
    let album_artist = most_common(
        tracks
            .iter()
            .filter_map(|track| track.album_artist.as_deref().or(track.artist.as_deref())),
    );
    let year = tracks
        .iter()
        .filter_map(|track| track.year.filter(|year| *year > 0))
        .next()
        .map(|year| year.to_string())
        .unwrap_or_default();
    let genre = most_common(tracks.iter().filter_map(|track| track.genre.as_deref()));
    let compilation = tracks
        .iter()
        .filter_map(|track| track.media.compilation)
        .next()
        .map(|value| if value { "Yes" } else { "No" })
        .unwrap_or("");
    let total_ms: u64 = tracks
        .iter()
        .map(|track| track.duration_ms.unwrap_or(0))
        .sum();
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
    let album_ref = album_artwork::AlbumRef::new(&album, &album_artist);
    let cover_path = album_artwork::primary(&album_ref);
    let cover = cover_path
        .as_deref()
        .and_then(|path| slint::Image::load_from_path(path).ok())
        .unwrap_or_default();
    let has_cover = cover.size().width > 0;
    let count = tracks.len();

    window.set_album_info_data(AlbumInfoData {
        album: album.into(),
        album_artist: album_artist.into(),
        year: year.into(),
        genre: genre.into(),
        compilation: compilation.into(),
        track_count: format!("{count} track{}", if count == 1 { "" } else { "s" }).into(),
        duration: duration.into(),
        cover,
        has_cover,
    });
    window.set_album_info_status("".into());
    window.set_album_info_error(false);
    true
}

pub fn metadata_edit(data: &AlbumInfoData) -> Result<AlbumMetadataEdit, String> {
    let album = data.album.trim();
    if album.is_empty() {
        return Err("Album title cannot be empty.".into());
    }
    let year = {
        let value = data.year.trim();
        if value.is_empty() {
            None
        } else {
            let parsed = value
                .parse::<i32>()
                .map_err(|_| "Year must be a whole number.".to_owned())?;
            if parsed <= 0 {
                return Err("Year must be 1 or greater.".into());
            }
            Some(parsed)
        }
    };
    let compilation = match data.compilation.trim().to_lowercase().as_str() {
        "" => None,
        "yes" | "true" | "1" => Some(true),
        "no" | "false" | "0" => Some(false),
        _ => return Err("Compilation must be Yes or No.".into()),
    };
    Ok(AlbumMetadataEdit {
        album: album.to_owned(),
        album_artist: text(&data.album_artist),
        year,
        genre: text(&data.genre),
        compilation,
    })
}

/// Apply the shared album fields to every current album track. Each track keeps
/// its own title, artist, composer, grouping, comment and track/disc numbers.
pub fn apply(
    view: &mut LibraryView,
    session: &AlbumInfoSession,
    edit: &AlbumMetadataEdit,
) -> Result<bool, String> {
    // Build every edit before mutating so a malformed track cannot leave the
    // album half-updated.
    let mut edits = Vec::with_capacity(session.ids.len());
    for id in &session.ids {
        let track = view
            .library
            .track(*id)
            .ok_or_else(|| format!("Unknown track {id}"))?;
        edits.push((
            *id,
            TrackMetadataEdit {
                name: track.name.clone(),
                artist: track.artist.clone(),
                album: Some(edit.album.clone()),
                album_artist: edit.album_artist.clone(),
                composer: track.composer.clone(),
                grouping: track.grouping.clone(),
                comment: track.comment.clone(),
                genre: edit.genre.clone(),
                year: edit.year,
                track_number: track.track_number,
                disc_number: track.disc_number,
                compilation: edit.compilation,
                explicit: ExplicitEdit::Unchanged,
                alternate_titles: None,
            },
        ));
    }
    let mut changed = false;
    for (id, edit) in edits {
        changed |= view.library.set_track_metadata(id, &edit)?;
    }
    if changed {
        view.rebuild();
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::AlbumInfoData;

    #[test]
    fn album_edit_rejects_empty_titles_and_bad_compilation_text() {
        let mut data = AlbumInfoData {
            album: "Album".into(),
            album_artist: "".into(),
            year: "".into(),
            genre: "".into(),
            compilation: "".into(),
            track_count: "".into(),
            duration: "".into(),
            cover: slint::Image::default(),
            has_cover: false,
        };
        assert!(metadata_edit(&data).is_ok());
        data.album = "  ".into();
        assert!(metadata_edit(&data).is_err());
        data.album = "Album".into();
        data.compilation = "Sometimes".into();
        assert!(metadata_edit(&data).is_err());
    }
}
