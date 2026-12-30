//! Transient audio-disc sources: never inserted into the music library.
use crate::activation::RowClicks;
use crate::ui::{AppWindow, MenuEntry, SourceRow};
use eternal_core::cdda::{CdToc, CdTrack, CddaTrack};
use eternal_core::metadata::DiscCandidate;
use eternal_core::{Player, QueueItem};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, PartialEq)]
struct Disc {
    drive: char,
    toc: CdToc,
}

#[derive(Debug, PartialEq, Eq)]
struct DiscReconcile {
    selected_removed: bool,
    selected_replaced: bool,
    next_drive: i32,
    changed: bool,
}

/// Reconcile the selected disc against a fresh scan. A drive letter is not a
/// medium identity: the TOC identifies the disc, and a different TOC is a
/// replacement even when the same drive letter is reused.
fn reconcile_discs(previous: &[Disc], found: &[Disc], selected_drive: i32) -> DiscReconcile {
    let old_selected = previous
        .iter()
        .find(|disc| disc.drive as i32 == selected_drive);
    let new_selected = found
        .iter()
        .find(|disc| disc.drive as i32 == selected_drive);
    let selected_removed = selected_drive >= 0 && new_selected.is_none();
    let selected_replaced = old_selected
        .zip(new_selected)
        .is_some_and(|(old, new)| old.toc != new.toc);
    let next_drive = if selected_removed || selected_drive < 0 {
        found.first().map(|disc| disc.drive as i32).unwrap_or(-1)
    } else {
        selected_drive
    };
    DiscReconcile {
        selected_removed,
        selected_replaced,
        next_drive,
        changed: selected_removed || selected_replaced || (selected_drive < 0 && next_drive >= 0),
    }
}
/// The label the sidebar uses for a disc.
///
/// Once the catalogue names the release, the release title is the name of the
/// CD. The drive letter remains only as a placeholder while the lookup is
/// pending, or when the catalogue knows nothing about the disc.
fn disc_label(drive: char, names: Option<&DiscCandidate>) -> String {
    names
        .map(|names| names.title.trim())
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Audio CD ({drive}:)"))
}

/// The CD page's rows for a disc.
///
/// The disc's **shape** always comes from the table of contents: its track
/// count and its durations are facts about the medium, so a lookup that is
/// wrong, absent, or has not answered yet can never change how many rows the
/// page has. Only the names come from the catalogue.
fn fill_disc_page(window: &AppWindow, disc: &Disc, names: Option<&DiscCandidate>) {
    let tracks: Vec<_> = disc.toc.audio_tracks().collect();
    let rows: Vec<ModelRc<SharedString>> = tracks
        .iter()
        .map(|track| {
            let seconds = track.length_lba / 75;
            let named = names.and_then(|names| {
                names
                    .tracks
                    .iter()
                    .find(|named| named.position == track.number as u32)
            });
            let cells: Vec<SharedString> = vec![
                track.number.to_string().into(),
                String::new().into(),
                named
                    .map(|named| named.title.clone())
                    .unwrap_or_else(|| format!("Track {:02}", track.number))
                    .into(),
                format!("{}:{:02}", seconds / 60, seconds % 60).into(),
                named
                    .map(|named| {
                        eternal_core::artist_credits::ArtistCredits::from_local(&named.artist)
                            .display_credit
                    })
                    .unwrap_or_default()
                    .into(),
                names
                    .map(|names| names.title.clone())
                    .unwrap_or_default()
                    .into(),
                String::new().into(),
            ];
            Rc::new(VecModel::from(cells)).into()
        })
        .collect();
    match names {
        // The page is about the release as well as the medium, so a named disc
        // leads with the artist it was catalogued under.
        Some(names) => {
            let artist = eternal_core::artist_credits::ArtistCredits::from_local(&names.artist)
                .display_credit;
            window.set_disc_title(format!("{artist} \u{2014} {}", names.title).into())
        }
        None => window.set_disc_title(disc_label(disc.drive, None).into()),
    }
    let minutes: u32 = tracks.iter().map(|track| track.length_lba).sum::<u32>() / 75 / 60;
    let count = rows.len();
    window.set_disc_summary(format!("{count} songs, {minutes} minutes").into());
    window.set_disc_rows(Rc::new(VecModel::from(rows)).into());
    window.set_disc_can_play(count > 0);
    if count == 0 {
        window.set_disc_selected_row(-1);
        window.set_disc_playing_row(-1);
    } else if window.get_disc_selected_row() < 0 || window.get_disc_selected_row() >= count as i32 {
        window.set_disc_selected_row(0);
    }
}

/// Remove a drive's name when the medium changes or leaves. A name belongs to
/// one disc, not to the drive: keeping it would label the next disc with the
/// previous disc's release until the next catalogue answer arrived.
fn forget_changed_discs(
    named: &mut HashMap<char, DiscCandidate>,
    asked: &mut HashSet<String>,
    previous: &[Disc],
    found: &[Disc],
) {
    for old in previous {
        let new = found.iter().find(|new| new.drive == old.drive);
        if new.is_some_and(|new| new.toc == old.toc) {
            continue;
        }
        named.remove(&old.drive);
        asked.remove(&old.toc.musicbrainz_disc_id());
        if let Some(new) = new {
            // A different disc in the same drive may already have a lookup
            // result from an earlier insertion. Forget both identities so the
            // new medium is resolved rather than inheriting the old label.
            asked.remove(&new.toc.musicbrainz_disc_id());
        }
    }
    for new in found {
        if !previous.iter().any(|old| old.drive == new.drive) {
            named.remove(&new.drive);
            asked.remove(&new.toc.musicbrainz_disc_id());
        }
    }
}

/// Leave no stale disc release, rows or summary behind when the medium leaves.
/// When the CD import panel is open it stays available with an empty state, so
/// inserting the next disc fills the panel automatically instead of requiring
/// a manual Refresh. Otherwise the disc page itself closes.
fn clear_disc_page(window: &AppWindow) {
    let import_open = window.get_conversion_open() && window.get_conversion_source() == 1;
    if !import_open {
        window.set_disc_open(false);
    }
    window.set_disc_title("".into());
    window.set_disc_summary("".into());
    let rows: Vec<ModelRc<SharedString>> = Vec::new();
    window.set_disc_rows(Rc::new(VecModel::from(rows)).into());
    window.set_disc_can_play(false);
    window.set_disc_selected_row(-1);
    window.set_disc_playing_row(-1);
    if import_open {
        crate::conversion::clear_disc_import_state(window, "No readable audio disc. Insert a CD.");
    }
}

fn selected_track_number(window: &AppWindow, row: i32) -> Option<u8> {
    let rows = window.get_disc_rows();
    let row = if row >= 0 { row as usize } else { 0 };
    rows.row_data(row)
        .and_then(|cells| cells.row_data(0))
        .and_then(|cell| cell.as_str().parse().ok())
}

/// Build a player queue that reads the selected disc directly. The queue
/// contains every audio track on the disc, with the selected track as the
/// starting point, so Previous and Next stay on the medium without touching the
/// library.
fn disc_queue(
    disc: &Disc,
    names: Option<&DiscCandidate>,
    selected: u8,
) -> Option<(Vec<QueueItem>, usize)> {
    let tracks: Vec<CdTrack> = disc.toc.audio_tracks().cloned().collect();
    if tracks.is_empty() {
        return None;
    }
    let selected = tracks
        .iter()
        .position(|track| track.number == selected)
        .unwrap_or(0);
    let album = names
        .map(|names| names.title.trim())
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| disc_label(disc.drive, None));
    let album_artist = names.map(|names| names.artist.clone()).unwrap_or_default();
    let queue = tracks
        .iter()
        .map(|track| {
            let named = names.and_then(|names| {
                names
                    .tracks
                    .iter()
                    .find(|named| named.position == track.number as u32)
            });
            let title = named
                .map(|named| named.title.clone())
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| format!("Track {:02}", track.number));
            let artist = named
                .map(|named| named.artist.clone())
                .filter(|artist| !artist.trim().is_empty())
                .unwrap_or_else(|| album_artist.clone());
            QueueItem {
                track_id: None,
                title,
                artist,
                album: album.clone(),
                path: PathBuf::new(),
                duration_seconds: Some(track.duration_seconds()),
                cdda: Some(CddaTrack {
                    drive: disc.drive,
                    track: track.clone(),
                }),
            }
        })
        .collect();
    Some((queue, selected))
}

fn activate_row(
    window: &AppWindow,
    discs: &[Disc],
    named: &HashMap<char, DiscCandidate>,
    player: &Player,
    row: i32,
) {
    let drive = window.get_selected_disc();
    let Some(disc) = discs.iter().find(|disc| disc.drive as i32 == drive) else {
        window.set_message("The selected disc is no longer available.".into());
        return;
    };
    let track = selected_track_number(window, row)
        .or_else(|| disc.toc.audio_tracks().next().map(|track| track.number));
    let Some(track) = track else {
        window.set_message("This disc has no audio tracks.".into());
        return;
    };
    let Some((queue, selected)) = disc_queue(disc, named.get(&disc.drive), track) else {
        window.set_message("This disc has no audio tracks.".into());
        return;
    };
    let queue_len = queue.len();
    if let Err(error) = player.set_queue_at(queue, selected) {
        window.set_message(format!("Could not play the CD: {error:#}").into());
        return;
    }
    crate::diagnostics::log(
        "disc",
        &format!(
            "playing {}: track {} of {queue_len} (direct CD-DA)",
            disc.drive, track
        ),
    );
    window.set_disc_selected_row(if row >= 0 { row } else { selected as i32 });
    window.set_loading(true);
    player.play();
}

fn toggle_disc(
    window: &AppWindow,
    discs: &[Disc],
    named: &HashMap<char, DiscCandidate>,
    player: &Player,
    row: i32,
) {
    let status = player.status();
    let drive = window.get_selected_disc();
    let live = status.queue_len > 0
        && status
            .current_cdda
            .as_ref()
            .is_some_and(|track| track.drive as i32 == drive);
    if live && status.state == eternal_core::PlayState::Playing {
        player.pause();
    } else if live && status.state == eternal_core::PlayState::Paused {
        player.resume();
    } else {
        activate_row(window, discs, named, player, row);
    }
}

fn transport_disc(
    window: &AppWindow,
    discs: &[Disc],
    named: &HashMap<char, DiscCandidate>,
    player: &Player,
    step: i32,
    row: i32,
) {
    let status = player.status();
    let drive = window.get_selected_disc();
    let live = status.queue_len > 0
        && status.state != eternal_core::PlayState::Stopped
        && status
            .current_cdda
            .as_ref()
            .is_some_and(|track| track.drive as i32 == drive);
    if !live {
        activate_row(window, discs, named, player, row);
        return;
    }
    if step < 0 {
        if status.position_seconds > 3.0 {
            player.seek(0.0);
        } else {
            player.previous();
        }
    } else {
        player.next();
    }
}

/// Rebuild the sidebar's device rows and the Music popup from the discs present
/// and the names already resolved.
///
/// Called when the drive set changes and again when a lookup answers, so a named
/// disc replaces the drive-letter placeholder without closing and reopening the
/// tray. The selection is keyed by drive (`current` is `selected-disc`), so
/// replacing the model does not lose which disc is selected.
fn rebuild_sources(window: &AppWindow, found: &[Disc], named: &HashMap<char, DiscCandidate>) {
    let mut sources = vec![];
    if !found.is_empty() {
        sources.push(SourceRow {
            title: "DEVICES".into(),
            source: -1,
            kind: 0,
            smart: false,
            pinned: false,
            expanded: false,
        });
    }
    let mut media = vec![MenuEntry {
        title: "Music".into(),
        id: "music".into(),
        enabled: true,
        ..Default::default()
    }];
    for disc in found {
        let title = disc_label(disc.drive, named.get(&disc.drive));
        sources.push(SourceRow {
            title: title.clone().into(),
            source: disc.drive as i32,
            kind: 3,
            smart: false,
            pinned: false,
            expanded: false,
        });
        media.push(MenuEntry {
            title: title.into(),
            id: format!("cd-{}", disc.drive).into(),
            enabled: true,
            ..Default::default()
        });
    }
    window.set_disc_sources(Rc::new(VecModel::from(sources)).into());
    window.set_media_entries(Rc::new(VecModel::from(media)).into());
}

pub struct Monitor {
    _timer: slint::Timer,
    stop: Arc<AtomicBool>,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn connect(window: &AppWindow, player: Rc<Player>) -> Monitor {
    let discs = Rc::new(RefCell::new(Vec::<Disc>::new()));
    // Names the catalogue resolved for a drive, and the disc identifiers
    // already asked for, so a lookup runs once per disc rather than on every
    // three-second poll.
    let named: Rc<RefCell<HashMap<char, DiscCandidate>>> = Rc::new(RefCell::new(HashMap::new()));
    let asked: Rc<RefCell<HashSet<String>>> = Rc::new(RefCell::new(HashSet::new()));
    let (name_tx, name_rx) =
        mpsc::channel::<(char, String, Result<Option<DiscCandidate>, String>)>();
    {
        let weak = window.as_weak();
        let discs = discs.clone();
        let named = named.clone();
        window.on_disc_selected(move |drive| {
            let Some(w) = weak.upgrade() else { return };
            let changed = w.get_selected_disc() != drive;
            let discs = discs.borrow();
            let Some(disc) = discs.iter().find(|d| d.drive as i32 == drive) else {
                return;
            };
            let cached = named.borrow().get(&disc.drive).cloned();
            fill_disc_page(&w, disc, cached.as_ref());
            w.set_selected_disc(drive);
            if changed {
                w.set_disc_selected_row(0);
                w.set_disc_playing_row(-1);
                if w.get_conversion_open()
                    && w.get_conversion_source() == 1
                    && !w.get_conversion_busy()
                {
                    crate::conversion::clear_disc_import_state(&w, "Reading selected disc\u{2026}");
                    w.invoke_conversion_scan_cd();
                }
            }
            w.set_disc_open(true);
            w.set_source_picker_open(false);
        });
    }
    {
        let weak = window.as_weak();
        let discs = discs.clone();
        let named = named.clone();
        let player = player.clone();
        window.on_disc_activate(move |row| {
            let Some(w) = weak.upgrade() else { return };
            activate_row(&w, &discs.borrow(), &named.borrow(), &player, row);
        });
    }
    {
        let weak = window.as_weak();
        let discs = discs.clone();
        let named = named.clone();
        let player = player.clone();
        window.on_disc_toggle(move |row| {
            let Some(w) = weak.upgrade() else { return };
            toggle_disc(&w, &discs.borrow(), &named.borrow(), &player, row);
        });
    }
    {
        let weak = window.as_weak();
        let discs = discs.clone();
        let named = named.clone();
        let player = player.clone();
        window.on_disc_transport(move |step| {
            let Some(w) = weak.upgrade() else { return };
            let row = w.get_disc_selected_row();
            transport_disc(&w, &discs.borrow(), &named.borrow(), &player, step, row);
        });
    }
    {
        let weak = window.as_weak();
        let discs = discs.clone();
        let named = named.clone();
        let player = player.clone();
        let clicks = Rc::new(RefCell::new(RowClicks::new()));
        window.on_disc_row_pointer(move |row, eligible, position| {
            if !eligible {
                clicks.borrow_mut().reset();
                return;
            }
            let Some(w) = weak.upgrade() else { return };
            let scale = w.window().scale_factor();
            if clicks.borrow_mut().released(
                row,
                position.x * scale,
                position.y * scale,
                Instant::now(),
            ) {
                activate_row(&w, &discs.borrow(), &named.borrow(), &player, row);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_media_chosen(move |id| {
            let Some(w) = weak.upgrade() else { return };
            w.set_source_picker_open(false);
            if id == "music" {
                crate::close_cd_import_if_open(&w);
                w.set_disc_open(false);
            } else if let Some(letter) = id.strip_prefix("cd-").and_then(|s| s.chars().next()) {
                w.invoke_disc_selected(letter as i32);
            }
        });
    }
    // Polling is off the UI thread and never holds an optical-drive handle
    // between scans. Identical results do not rebuild the selection/model.
    let (tx, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    std::thread::spawn(move || {
        while !stopped.load(Ordering::Relaxed) {
            if tx.send(scan()).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
    let timer = slint::Timer::default();
    let weak = window.as_weak();
    let discs = discs.clone();
    let named = named.clone();
    let asked = asked.clone();
    let name_tx = name_tx.clone();
    let player = player.clone();
    let mut previous: Option<Vec<Disc>> = None;
    let mut retry_after: HashMap<String, Instant> = HashMap::new();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(150),
        move || {
            let Some(w) = weak.upgrade() else { return };
            let status = player.status();
            let playing_row =
                if !w.get_disc_open() || status.state == eternal_core::PlayState::Stopped {
                    -1
                } else {
                    status
                        .current_cdda
                        .as_ref()
                        .filter(|track| track.drive as i32 == w.get_selected_disc())
                        .and_then(|track| {
                            let rows = w.get_disc_rows();
                            (0..rows.row_count())
                                .find(|&row| {
                                    rows.row_data(row)
                                        .and_then(|cells| cells.row_data(0))
                                        .and_then(|cell| cell.as_str().parse::<u8>().ok())
                                        == Some(track.track.number)
                                })
                                .map(|row| row as i32)
                        })
                        .unwrap_or(-1)
                };
            if w.get_disc_playing_row() != playing_row {
                w.set_disc_playing_row(playing_row);
            }
            while let Ok(found) = rx.try_recv() {
                if previous.as_ref() == Some(&found) {
                    continue;
                }
                let previous_discs = previous.clone().unwrap_or_default();
                forget_changed_discs(
                    &mut named.borrow_mut(),
                    &mut asked.borrow_mut(),
                    &previous_discs,
                    &found,
                );
                // A medium that left or changed cannot keep playing from the
                // old TOC. Stop before the next read turns into an error.
                let current_invalid = player.status().current_cdda.as_ref().is_some_and(|track| {
                    let Some(new) = found.iter().find(|disc| disc.drive == track.drive) else {
                        return true;
                    };
                    previous_discs
                        .iter()
                        .find(|disc| disc.drive == track.drive)
                        .is_some_and(|old| old.toc != new.toc)
                });
                if current_invalid {
                    player.stop();
                }
                crate::diagnostics::log(
                    "disc",
                    &format!("{} readable audio CD source(s)", found.len()),
                );
                let names = named.borrow();
                rebuild_sources(&w, &found, &names);
                drop(names);
                let transition = reconcile_discs(&previous_discs, &found, w.get_selected_disc());
                if transition.selected_removed {
                    clear_disc_page(&w);
                    w.set_selected_disc(-1);
                }
                let next_drive = transition.next_drive;
                if w.get_selected_disc() != next_drive {
                    w.set_selected_disc(next_drive);
                }
                let active_changed = transition.changed;
                *discs.borrow_mut() = found.clone();
                let import_open = w.get_conversion_open() && w.get_conversion_source() == 1;
                if active_changed && import_open {
                    if w.get_conversion_busy() {
                        w.invoke_conversion_stop();
                    }
                    crate::conversion::clear_disc_import_state(
                        &w,
                        if next_drive >= 0 {
                            "Disc changed; reading new disc\u{2026}"
                        } else {
                            "No readable audio disc. Insert a CD."
                        },
                    );
                }
                // Refresh only after replacing the model used by the selection callback.
                if w.get_disc_open() && next_drive >= 0 {
                    w.invoke_disc_selected(next_drive);
                }
                if active_changed && import_open && next_drive >= 0 && !w.get_conversion_busy() {
                    w.invoke_conversion_scan_cd();
                }
                previous = Some(found);
            }
            // Ask the catalogue about each disc once per identifier; a failed
            // lookup (for example a MusicBrainz 503) is retried after a
            // cooldown instead of leaving the medium permanently unnamed.
            {
                let current = discs.borrow();
                for disc in current.iter() {
                    let id = disc.toc.musicbrainz_disc_id();
                    let tracks = disc.toc.audio_tracks().count();
                    if id.is_empty() || tracks == 0 || asked.borrow().contains(&id) {
                        continue;
                    }
                    if retry_after
                        .get(&id)
                        .is_some_and(|retry_at| Instant::now() < *retry_at)
                    {
                        continue;
                    }
                    asked.borrow_mut().insert(id.clone());
                    let names = name_tx.clone();
                    let drive = disc.drive;
                    std::thread::spawn(move || {
                        let result = crate::conversion::lookup_disc(&id, tracks);
                        let _ = names.send((drive, id, result));
                    });
                }
            }
            // Names that arrived since the last tick. The sidebar row takes the
            // release title at once, and a disc already on screen is redrawn
            // with its tracks, so a disc is named without the import dialog
            // ever being opened.
            while let Ok((drive, id, result)) = name_rx.try_recv() {
                let candidate = match result {
                    Ok(Some(candidate)) => candidate,
                    Ok(None) => {
                        crate::diagnostics::log(
                            "disc",
                            &format!("{drive}: MusicBrainz does not know {id}"),
                        );
                        continue;
                    }
                    Err(reason) => {
                        crate::diagnostics::log("disc", &format!("{drive}: {reason}"));
                        retry_after.insert(id.clone(), Instant::now() + Duration::from_secs(30));
                        asked.borrow_mut().remove(&id);
                        continue;
                    }
                };
                retry_after.remove(&id);
                crate::diagnostics::log(
                    "disc",
                    &format!("{drive}: named {} - {}", candidate.artist, candidate.title),
                );
                named.borrow_mut().insert(drive, candidate);
                let discs = discs.borrow();
                let names = named.borrow();
                rebuild_sources(&w, &discs, &names);
                if w.get_disc_open() && w.get_selected_disc() == drive as i32 {
                    if let Some(disc) = discs.iter().find(|disc| disc.drive == drive) {
                        fill_disc_page(&w, disc, names.get(&drive));
                    }
                }
            }
        },
    );
    Monitor {
        _timer: timer,
        stop,
    }
}

#[cfg(windows)]
fn scan() -> Vec<Disc> {
    use eternal_core::cdda::CddaReader;
    eternal_windows::cdrom_drives()
        .into_iter()
        .filter_map(|drive| {
            let toc = eternal_windows::CdromDevice::open(drive)
                .and_then(|d| d.toc())
                .ok()?;
            (toc.audio_tracks().count() > 0).then_some(Disc { drive, toc })
        })
        .collect()
}
#[cfg(not(windows))]
fn scan() -> Vec<Disc> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(title: &str) -> DiscCandidate {
        DiscCandidate {
            release_id: "release".into(),
            release_group_id: None,
            title: title.into(),
            artist: "Kraftwerk".into(),
            artist_ids: Vec::new(),
            date: None,
            country: None,
            disc_number: None,
            disc_total: None,
            track_count: 6,
            cover_art: false,
            tracks: Vec::new(),
        }
    }

    #[test]
    fn a_catalogued_release_title_names_the_sidebar_row() {
        assert_eq!(
            disc_label('G', Some(&named("The Man-Machine"))),
            "The Man-Machine"
        );
    }

    #[test]
    fn an_unknown_or_blank_title_keeps_the_drive_placeholder() {
        assert_eq!(disc_label('G', None), "Audio CD (G:)");
        assert_eq!(disc_label('G', Some(&named("   "))), "Audio CD (G:)");
    }

    fn two_track_disc() -> Disc {
        Disc {
            drive: 'G',
            toc: CdToc {
                first_track: 1,
                last_track: 2,
                leadout_lba: 225,
                tracks: vec![
                    CdTrack {
                        number: 1,
                        audio: true,
                        start_lba: 0,
                        length_lba: 75,
                    },
                    CdTrack {
                        number: 2,
                        audio: true,
                        start_lba: 75,
                        length_lba: 150,
                    },
                ],
            },
        }
    }

    #[test]
    fn a_disc_queue_reads_the_selected_track_and_keeps_the_rest_of_the_disc() {
        let disc = two_track_disc();
        let names = DiscCandidate {
            release_id: "release".into(),
            release_group_id: None,
            title: "The Man-Machine".into(),
            artist: "Kraftwerk".into(),
            artist_ids: Vec::new(),
            date: None,
            country: None,
            disc_number: None,
            disc_total: None,
            track_count: 2,
            cover_art: true,
            tracks: vec![
                eternal_core::metadata::NamedTrack {
                    position: 1,
                    title: "The Robots".into(),
                    artist: "Kraftwerk".into(),
                    artist_ids: Vec::new(),
                    recording_id: None,
                    release_track_id: None,
                    length_ms: None,
                },
                eternal_core::metadata::NamedTrack {
                    position: 2,
                    title: "Spacelab".into(),
                    artist: String::new(),
                    artist_ids: Vec::new(),
                    recording_id: None,
                    release_track_id: None,
                    length_ms: None,
                },
            ],
        };
        let (queue, selected) = disc_queue(&disc, Some(&names), 2).unwrap();
        assert_eq!(selected, 1);
        assert_eq!(queue.len(), 2);
        assert_eq!(queue[1].title, "Spacelab");
        assert_eq!(queue[1].artist, "Kraftwerk");
        assert_eq!(queue[1].album, "The Man-Machine");
        assert!(queue[1].path.as_os_str().is_empty());
        let cdda = queue[1].cdda.as_ref().unwrap();
        assert_eq!(cdda.drive, 'G');
        assert_eq!(cdda.track.number, 2);
        assert_eq!(cdda.track.start_lba, 75);
    }

    #[test]
    fn disc_reconcile_clears_eject_and_detects_same_drive_replacement() {
        let old = two_track_disc();
        let unchanged = reconcile_discs(&[old.clone()], &[old.clone()], old.drive as i32);
        assert!(!unchanged.changed);
        assert_eq!(unchanged.next_drive, old.drive as i32);

        let removed = reconcile_discs(&[old.clone()], &[], old.drive as i32);
        assert!(removed.selected_removed);
        assert!(removed.changed);
        assert_eq!(removed.next_drive, -1);

        let mut replacement = old.clone();
        replacement.toc.tracks[0].length_lba = 100;
        let replaced = reconcile_discs(&[old.clone()], &[replacement.clone()], old.drive as i32);
        assert!(replaced.selected_replaced);
        assert!(replaced.changed);
        assert_eq!(replaced.next_drive, old.drive as i32);

        let inserted = reconcile_discs(&[], &[old.clone()], -1);
        assert!(inserted.changed);
        assert_eq!(inserted.next_drive, old.drive as i32);
    }

    #[test]
    fn an_unnamed_disc_uses_track_numbers_for_the_queue() {
        let disc = two_track_disc();
        let (queue, selected) = disc_queue(&disc, None, 1).unwrap();
        assert_eq!(selected, 0);
        assert_eq!(queue[0].title, "Track 01");
        assert_eq!(queue[0].album, "Audio CD (G:)");
        assert!(queue[0].artist.is_empty());
    }

    #[test]
    fn a_drive_name_belongs_to_the_medium_not_the_drive() {
        let disc = two_track_disc();
        let mut cache = HashMap::from([('G', named("The Man-Machine"))]);
        let mut asked = HashSet::from([disc.toc.musicbrainz_disc_id()]);

        forget_changed_discs(
            &mut cache,
            &mut asked,
            std::slice::from_ref(&disc),
            std::slice::from_ref(&disc),
        );
        assert!(cache.contains_key(&'G'), "the same medium keeps its name");
        assert!(asked.contains(&disc.toc.musicbrainz_disc_id()));

        let mut replacement = disc.clone();
        replacement.toc.leadout_lba += 1;
        forget_changed_discs(
            &mut cache,
            &mut asked,
            std::slice::from_ref(&disc),
            std::slice::from_ref(&replacement),
        );
        assert!(!cache.contains_key(&'G'), "a new medium starts unnamed");
        assert!(!asked.contains(&disc.toc.musicbrainz_disc_id()));

        cache.insert('G', named("The Man-Machine"));
        asked.insert(disc.toc.musicbrainz_disc_id());
        forget_changed_discs(&mut cache, &mut asked, std::slice::from_ref(&disc), &[]);
        assert!(
            !cache.contains_key(&'G'),
            "an ejected medium loses its name"
        );
        assert!(!asked.contains(&disc.toc.musicbrainz_disc_id()));
    }
}
