//! Owner-requested conversion surface. Original files are never edited.
use crate::{picker, ui::AppWindow};
use eternal_core::encode::{Converter, Encoder, EncoderSettings, Tags};
use eternal_core::metadata::{best_match_prefer, parse_disc_lookup, DiscCandidate};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

/// A durable record of the files this importer has written. It lives beside the
/// chosen output folder so moving the library does not lose the association.
const IMPORT_LEDGER: &str = ".eternal-cd-imports.json";

#[derive(Debug, Default, Serialize, Deserialize)]
struct ImportLedger {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    imports: Vec<ImportRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ImportRecord {
    disc_id: String,
    #[serde(default)]
    release_id: Option<String>,
    track_number: u8,
    format: String,
    path: String,
    eternal_version: String,
    imported_at: String,
}

fn ledger_path(destination: &Path) -> PathBuf {
    destination.join(IMPORT_LEDGER)
}

fn load_ledger(destination: &Path) -> ImportLedger {
    let path = ledger_path(destination);
    let Ok(bytes) = std::fs::read(&path) else {
        return ImportLedger {
            version: 1,
            ..Default::default()
        };
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        crate::diagnostics::log(
            "conversion",
            &format!(
                "ignoring unreadable import ledger {}: {error}",
                path.display()
            ),
        );
        ImportLedger {
            version: 1,
            ..Default::default()
        }
    })
}

fn save_ledger(destination: &Path, ledger: &ImportLedger) -> anyhow::Result<()> {
    std::fs::create_dir_all(destination)?;
    let path = ledger_path(destination);
    let temporary = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(ledger)?;
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(&temporary, &path)?;
    Ok(())
}

fn already_imported(
    ledger: &ImportLedger,
    disc_id: &str,
    track: u8,
    format: &str,
) -> Option<PathBuf> {
    ledger
        .imports
        .iter()
        .rev()
        .find(|record| {
            record.disc_id == disc_id
                && record.track_number == track
                && record.format == format
                && Path::new(&record.path).is_file()
        })
        .map(|record| PathBuf::from(&record.path))
}

/// Mark the CD table row for this track after an import result.
fn mark_disc_track(window: &AppWindow, track: u8, failed: bool) {
    let rows = window.get_disc_rows();
    let Some(index) = (0..rows.row_count()).find(|index| {
        rows.row_data(*index)
            .and_then(|cells| cells.row_data(0))
            .and_then(|cell| cell.as_str().parse::<u8>().ok())
            == Some(track)
    }) else {
        return;
    };
    let mut statuses: Vec<i32> = (0..window.get_disc_row_status().row_count())
        .filter_map(|index| window.get_disc_row_status().row_data(index))
        .collect();
    if statuses.len() != rows.row_count() {
        statuses.resize(rows.row_count(), 0);
    }
    statuses[index] = if failed { 2 } else { 1 };
    window.set_disc_row_status(Rc::new(slint::VecModel::from(statuses)).into());
    window.set_disc_import_status_visible(true);
}

enum Update {
    Status(String),
    Progress {
        completed: usize,
        total: usize,
        label: String,
    },
    TrackStatus {
        track: u8,
        failed: bool,
    },
    /// A finished CD track that should enter the library immediately. This
    /// keeps a completed rip from disappearing if the application closes or
    /// restarts before the whole disc finishes.
    TrackImported(PathBuf),
    Finished {
        outputs: Vec<PathBuf>,
        add: bool,
        /// The worker imported each CD track as it completed. File conversion
        /// still imports its whole output list at the end.
        incremental: bool,
        summary: String,
    },
    /// The drives' state, and the disc's names when a lookup answered.
    Disc(String, Option<DiscCandidate>),
}

/// The values one encoder offers, in the panel's order.
///
/// Index 0 of the sample rates is "Auto", which leaves the source's rate alone.
struct Choices {
    bit_rates: Vec<u32>,
    sample_rates: Vec<Option<u32>>,
    bit_rate_default: usize,
    sample_rate_default: usize,
}

/// What an encoder can be told, and what it should start at.
///
/// A lossless or PCM file has no bit-rate setting at all, so its list is empty
/// and the panel hides the row rather than offering values the encoder would
/// refuse.
fn choices(index: i32) -> Choices {
    let auto = || vec![None];
    let rates_with_auto = |values: &[u32]| {
        let mut rates: Vec<Option<u32>> = vec![None];
        rates.extend(values.iter().copied().map(Some));
        rates
    };
    match index {
        // The reference's AAC preset list is not in the retained strings, so
        // the rates offered are the common ones and the panel says "Custom".
        0 => Choices {
            bit_rates: vec![64, 96, 128, 160, 192, 256, 320],
            sample_rates: auto(),
            bit_rate_default: 5,
            sample_rate_default: 0,
        },
        1 => Choices {
            bit_rates: Vec::new(),
            sample_rates: auto(),
            bit_rate_default: 0,
            sample_rate_default: 0,
        },
        2 => Choices {
            bit_rates: EncoderSettings::MP3_BITRATES.to_vec(),
            sample_rates: rates_with_auto(&EncoderSettings::MP3_SAMPLE_RATES),
            bit_rate_default: EncoderSettings::MP3_BITRATES
                .iter()
                .position(|rate| *rate == 192)
                .unwrap_or(0),
            sample_rate_default: 0,
        },
        3 | 4 => Choices {
            bit_rates: Vec::new(),
            sample_rates: rates_with_auto(&EncoderSettings::PCM_SAMPLE_RATES),
            bit_rate_default: 0,
            sample_rate_default: 0,
        },
        _ => Choices {
            bit_rates: Vec::new(),
            sample_rates: auto(),
            bit_rate_default: 0,
            sample_rate_default: 0,
        },
    }
}

fn settings(
    index: i32,
    bit_rate: usize,
    sample_rate: usize,
    channels: i32,
) -> anyhow::Result<EncoderSettings> {
    let mut settings = match index {
        0 => EncoderSettings::aac_default(),
        1 => EncoderSettings::lossless(Encoder::AppleLossless),
        2 => EncoderSettings::mp3_default(),
        3 => EncoderSettings::lossless(Encoder::Aiff),
        4 => EncoderSettings::lossless(Encoder::Wav),
        5 => EncoderSettings::lossless(Encoder::Flac),
        _ => anyhow::bail!("Choose an output format"),
    };
    let choice = choices(index);
    if settings.encoder.is_lossy() {
        settings.bitrate_kbps = choice.bit_rates.get(bit_rate).copied();
    }
    settings.sample_rate_hz = choice.sample_rates.get(sample_rate).copied().flatten();
    settings.channels = match channels {
        1 => eternal_core::encode::Channels::Mono,
        2 => eternal_core::encode::Channels::Stereo,
        _ => eternal_core::encode::Channels::Automatic,
    };
    settings.validate()?;
    Ok(settings)
}

/// Push an encoder's lists into the panel and reset its indices to that
/// encoder's defaults.
fn show_choices(window: &AppWindow, index: i32) -> Choices {
    let choice = choices(index);
    window.set_conversion_bit_rates(
        Rc::new(slint::VecModel::from(
            choice
                .bit_rates
                .iter()
                .map(|rate| slint::SharedString::from(format!("{rate} kbps")))
                .collect::<Vec<_>>(),
        ))
        .into(),
    );
    window.set_conversion_sample_rates(
        Rc::new(slint::VecModel::from(
            choice
                .sample_rates
                .iter()
                .map(|rate| match rate {
                    Some(rate) => {
                        slint::SharedString::from(format!("{:.1} kHz", *rate as f64 / 1000.0))
                    }
                    None => slint::SharedString::from("Auto"),
                })
                .collect::<Vec<_>>(),
        ))
        .into(),
    );
    window.set_conversion_bit_rate_visible(!choice.bit_rates.is_empty());
    window.set_conversion_sample_rate_visible(choice.sample_rates.len() > 1);
    window.set_conversion_bit_rate(choice.bit_rate_default as i32);
    window.set_conversion_sample_rate(choice.sample_rate_default as i32);
    choice
}

/// Push the chosen files into the panel's queue, one row each.
fn show_queue(window: &AppWindow, paths: &[PathBuf]) {
    let names: Vec<slint::SharedString> = paths
        .iter()
        .map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string())
                .into()
        })
        .collect();
    window.set_conversion_queue(Rc::new(slint::VecModel::from(names)).into());
    window.set_conversion_has_files(!paths.is_empty());
}

/// Write the panel's choices back to the remembered state.
///
/// Only the three settings that cost the operator a decision are kept. The
/// chosen *files* are not: a conversion of the same list twice is a rare enough
/// intent that restoring a stale list would be more surprising than helpful.
fn remember_settings(window: &AppWindow, remembered: &Rc<RefCell<crate::state::AppState>>) {
    let destination = PathBuf::from(window.get_conversion_destination().trim());
    let mut state = remembered.borrow_mut();
    state.conversion_destination = (!destination.as_os_str().is_empty()).then_some(destination);
    state.conversion_encoder = Some(window.get_conversion_encoder());
    state.conversion_add = Some(window.get_conversion_add());
    state.conversion_bit_rate = Some(window.get_conversion_bit_rate());
    state.conversion_sample_rate = Some(window.get_conversion_sample_rate());
    state.conversion_channels = Some(window.get_conversion_channels());
    state.save();
}

/// Timer ownership keeps background results connected for the window lifetime.
///
/// The destination, the encoder and the "add to library" choice are restored
/// from the remembered state and written back when the panel closes or a run
/// starts: re-entering them on every launch was a chore the panel can do
/// without.
pub fn connect(
    window: &AppWindow,
    import: Rc<dyn Fn(Vec<PathBuf>, bool)>,
    remembered: Rc<RefCell<crate::state::AppState>>,
) -> slint::Timer {
    let paths = Rc::new(RefCell::new(Vec::<PathBuf>::new()));
    let stop = Arc::new(AtomicBool::new(false));
    // The names the last disc lookup resolved, kept so the import can use them
    // without asking again.
    let disc_names: Rc<RefCell<Option<DiscCandidate>>> = Rc::new(RefCell::new(None));
    let (sender, receiver) = mpsc::channel();
    {
        let state = remembered.borrow();
        if let Some(destination) = &state.conversion_destination {
            window.set_conversion_destination(destination.to_string_lossy().into_owned().into());
        } else if let Some(base) =
            std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        {
            window.set_conversion_destination(
                PathBuf::from(base)
                    .join("Music")
                    .join("Eternal")
                    .join("Converted")
                    .to_string_lossy()
                    .into_owned()
                    .into(),
            );
        }
        // An encoder the panel cannot offer is dropped rather than trusted: the
        // index is the panel's order, and a stale one would silently pick a
        // different format than the one that was remembered.
        let restored = state.conversion_encoder.unwrap_or(5).clamp(0, 5);
        crate::diagnostics::log(
            "conversion",
            &format!(
                "restored format index {restored} (remembered: {:?})",
                state.conversion_encoder
            ),
        );
        window.set_conversion_encoder(restored);
        window.set_conversion_add(state.conversion_add.unwrap_or(true));
    }
    window.set_conversion_status("".into());
    {
        let weak = window.as_weak();
        window.on_conversion_browse(move || {
            let Some(w) = weak.upgrade() else { return };
            if w.get_conversion_busy() {
                return;
            }
            match picker::choose_output_folder() {
                Ok(Some(path)) => {
                    w.set_conversion_destination(path.to_string_lossy().into_owned().into())
                }
                Ok(None) => {}
                Err(error) => w.set_conversion_status(
                    format!("Could not choose destination: {error:#}").into(),
                ),
            }
        });
    }
    {
        let weak = window.as_weak();
        let paths = paths.clone();
        window.on_conversion_choose(move || {
            let Some(w) = weak.upgrade() else { return };
            if w.get_conversion_busy() {
                return;
            }
            match picker::choose_conversion_files() {
                Ok(chosen) if !chosen.is_empty() => {
                    let count = chosen.len();
                    *paths.borrow_mut() = chosen;
                    show_queue(&w, &paths.borrow());
                    w.set_conversion_status(
                        format!("{count} file(s) selected. Ready to convert.").into(),
                    );
                }
                Ok(_) => {}
                Err(error) => w.set_conversion_status(error.to_string().into()),
            }
        });
    }
    {
        let weak = window.as_weak();
        let paths = paths.clone();
        window.on_conversion_remove_from_queue(move |index| {
            let Some(w) = weak.upgrade() else { return };
            if w.get_conversion_busy() {
                return;
            }
            let mut paths = paths.borrow_mut();
            let index = index.max(0) as usize;
            if index < paths.len() {
                let removed = paths.remove(index);
                crate::diagnostics::log(
                    "conversion",
                    &format!("removed {} from the queue", removed.display()),
                );
            }
            show_queue(&w, &paths);
            w.set_conversion_status(format!("{} file(s) selected.", paths.len()).into());
        });
    }
    {
        let weak = window.as_weak();
        let paths = paths.clone();
        window.on_conversion_queue_add(move |path| {
            let Some(w) = weak.upgrade() else { return };
            if w.get_conversion_busy() {
                return;
            }
            let path = PathBuf::from(path.as_str());
            if !path.is_file() {
                w.set_conversion_status(format!("{} is not a file.", path.display()).into());
                return;
            }
            let mut paths = paths.borrow_mut();
            if paths.iter().any(|kept| kept == &path) {
                w.set_conversion_status("That file is already in the queue.".into());
                return;
            }
            paths.push(path);
            show_queue(&w, &paths);
            w.set_conversion_status(format!("{} file(s) selected.", paths.len()).into());
        });
    }
    {
        let weak = window.as_weak();
        window.on_conversion_encoder_changed(move |index| {
            let Some(w) = weak.upgrade() else { return };
            show_choices(&w, index);
        });
    }
    {
        let weak = window.as_weak();
        let stop = stop.clone();
        window.on_conversion_stop(move || {
            stop.store(true, Ordering::Relaxed);
            if let Some(w) = weak.upgrade() {
                w.set_conversion_status(
                    if w.get_conversion_source() == 1 {
                        "Stopping after the current track. Completed imports will be kept."
                    } else {
                        "Stopping after the current file. Completed copies will be kept."
                    }
                    .into(),
                );
            }
        });
    }
    {
        let weak = window.as_weak();
        let sender = sender.clone();
        let remembered = remembered.clone();
        let names = disc_names.clone();
        window.on_conversion_start(move || {
            let Some(w) = weak.upgrade() else { return };
            if w.get_conversion_busy()
                || (w.get_conversion_source() == 0 && paths.borrow().is_empty())
            {
                return;
            }
            remember_settings(&w, &remembered);
            let destination = PathBuf::from(w.get_conversion_destination().trim());
            if !destination.is_absolute() {
                w.set_conversion_status("Enter a full destination folder path.".into());
                return;
            }
            let settings = match settings(
                w.get_conversion_encoder(),
                w.get_conversion_bit_rate().max(0) as usize,
                w.get_conversion_sample_rate().max(0) as usize,
                w.get_conversion_channels(),
            ) {
                Ok(s) => s,
                Err(e) => {
                    w.set_conversion_status(e.to_string().into());
                    return;
                }
            };
            w.set_conversion_progress(0.0);
            w.set_conversion_progress_label("Preparing...".into());
            let disc_rows = w.get_disc_rows().row_count();
            w.set_disc_row_status(Rc::new(slint::VecModel::from(vec![0; disc_rows])).into());
            w.set_disc_import_status_visible(disc_rows > 0);
            if w.get_conversion_source() == 1 {
                let drive = char::from_u32(w.get_selected_disc() as u32)
                    .filter(|c| c.is_ascii_alphabetic());
                let Some(drive) = drive else {
                    w.set_conversion_status(
                        "Choose a readable audio CD in the sidebar first.".into(),
                    );
                    return;
                };
                stop.store(false, Ordering::Relaxed);
                let stop = stop.clone();
                let sender = sender.clone();
                let add = w.get_conversion_add();
                w.set_conversion_busy(true);
                w.set_conversion_status("Preparing audio CD import…".into());
                crate::diagnostics::log("conversion", "started audio CD import");
                let names = names.borrow().clone();
                std::thread::spawn(move || {
                    import_cd(drive, destination, settings, add, names, stop, sender)
                });
                return;
            }
            stop.store(false, Ordering::Relaxed);
            let stop = stop.clone();
            let sender = sender.clone();
            let sources = paths.borrow().clone();
            let add = w.get_conversion_add();
            crate::diagnostics::log(
                "conversion",
                &format!(
                    "started {} file(s), {}",
                    sources.len(),
                    settings.encoder.display_name()
                ),
            );
            w.set_conversion_busy(true);
            w.set_conversion_status("Preparing conversion…".into());
            std::thread::spawn(move || {
                let converter = match Converter::discover() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = sender.send(Update::Finished {
                            outputs: vec![],
                            add: false,
                            incremental: false,
                            summary: format!("Could not start: {e:#}"),
                        });
                        return;
                    }
                };
                let mut outputs = Vec::new();
                let mut failures = Vec::new();
                let count = sources.len();
                for (index, source) in sources.iter().enumerate() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let label = format!(
                        "Converting {} of {count}: {}",
                        index + 1,
                        source.file_name().unwrap_or_default().to_string_lossy()
                    );
                    let _ = sender.send(Update::Progress {
                        completed: index,
                        total: count,
                        label: label.clone(),
                    });
                    let _ = sender.send(Update::Status(label.clone()));
                    match converter.convert(source, &destination, &settings, &Tags::default()) {
                        Ok(result) => outputs.push(result.path),
                        Err(e) => failures.push(format!("{}: {e:#}", source.display())),
                    }
                    let _ = sender.send(Update::Progress {
                        completed: index + 1,
                        total: count,
                        label,
                    });
                }
                let summary = format!(
                    "{}: {} converted, {} failed.\n{}{}",
                    if stop.load(Ordering::Relaxed) {
                        "Stopped"
                    } else {
                        "Finished"
                    },
                    outputs.len(),
                    failures.len(),
                    outputs
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n"),
                    if failures.is_empty() {
                        String::new()
                    } else {
                        format!("\n{}", failures.join("\n"))
                    }
                );
                let saved = outputs.len();
                let failed = failures.len();
                let stopped = stop.load(Ordering::Relaxed);
                let _ = sender.send(Update::Finished {
                    outputs,
                    add,
                    incremental: false,
                    summary,
                });
                crate::diagnostics::log(
                    "conversion",
                    &format!(
                        "file conversion {}: {saved} converted, {failed} failed",
                        if stopped { "stopped" } else { "finished" }
                    ),
                );
            });
        });
    }
    {
        let weak = window.as_weak();
        let remembered = remembered.clone();
        window.on_conversion_closed(move || {
            let Some(w) = weak.upgrade() else { return };
            remember_settings(&w, &remembered);
        });
    }
    {
        let weak = window.as_weak();
        window.on_conversion_scan_cd(move || {
            let Some(w) = weak.upgrade() else { return };
            if w.get_conversion_busy() {
                return;
            }
            w.set_conversion_busy(true);
            w.set_conversion_progress(0.0);
            w.set_conversion_progress_label("Reading optical drives...".into());
            w.set_conversion_cd_status("Reading optical drives…".into());
            let sender = sender.clone();
            std::thread::spawn(move || {
                let inspection = inspect_discs();
                // Naming the disc is a second step, and a failing one must not
                // fail the scan: the panel keeps numbered tracks either way, and
                // says why when the lookup itself went wrong.
                let mut text = inspection.text;
                let names = match (&inspection.musicbrainz_id, inspection.audio_tracks) {
                    (Some(id), count) if count > 0 => match lookup_disc(id, count) {
                        Ok(names) => names,
                        Err(reason) => {
                            crate::diagnostics::log(
                                "conversion",
                                &format!("disc lookup failed: {reason}"),
                            );
                            text.push_str(&format!("\n{reason}."));
                            None
                        }
                    },
                    _ => None,
                };
                let _ = sender.send(Update::Disc(text, names));
            });
        });
    }
    // The lists and the remembered indices are settled once the handlers exist,
    // so restoring the format does not fire the change handler before there is
    // anything to change.
    {
        let state = remembered.borrow();
        let choice = show_choices(window, window.get_conversion_encoder());
        let bit = state
            .conversion_bit_rate
            .unwrap_or(choice.bit_rate_default as i32)
            .max(0) as usize;
        let sample = state
            .conversion_sample_rate
            .unwrap_or(choice.sample_rate_default as i32)
            .max(0) as usize;
        window.set_conversion_bit_rate(bit.min(choice.bit_rates.len().saturating_sub(1)) as i32);
        window.set_conversion_sample_rate(
            sample.min(choice.sample_rates.len().saturating_sub(1)) as i32
        );
        window.set_conversion_channels(state.conversion_channels.unwrap_or(0).clamp(0, 2));
    }
    let timer = slint::Timer::default();
    let weak = window.as_weak();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let Some(w) = weak.upgrade() else { return };
            while let Ok(update) = receiver.try_recv() {
                match update {
                    Update::Status(status) => w.set_conversion_status(status.into()),
                    Update::Progress {
                        completed,
                        total,
                        label,
                    } => {
                        let value = if total == 0 {
                            0.0
                        } else {
                            (completed as f32 / total as f32).clamp(0.0, 1.0)
                        };
                        let percent = (value * 100.0).round() as u32;
                        w.set_conversion_progress(value);
                        w.set_conversion_progress_label(
                            format!("{label} \u{00b7} {percent}%").into(),
                        );
                    }
                    Update::TrackStatus { track, failed } => {
                        mark_disc_track(&w, track, failed);
                    }
                    Update::TrackImported(path) => {
                        import(vec![path], true);
                    }
                    Update::Finished {
                        outputs,
                        add,
                        incremental,
                        summary,
                    } => {
                        w.set_conversion_busy(false);
                        w.set_conversion_status(summary.into());
                        w.set_conversion_progress(1.0);
                        w.set_conversion_progress_label("Finished.".into());
                        if add && !incremental && !outputs.is_empty() {
                            import(outputs, true);
                        }
                    }
                    Update::Disc(status, named) => {
                        w.set_conversion_busy(false);
                        w.set_conversion_progress(0.0);
                        w.set_conversion_progress_label("".into());
                        if let Some(candidate) = &named {
                            crate::diagnostics::log(
                                "conversion",
                                &format!(
                                    "disc named: {} — {} ({} tracks)",
                                    candidate.artist, candidate.title, candidate.track_count
                                ),
                            );
                        }
                        let text = match &named {
                            Some(candidate) => named_status(&status, candidate),
                            None => status,
                        };
                        // A named disc is shown as a release above its track
                        // list; an unnamed one keeps the plain report, which
                        // carries the reason a lookup could not run.
                        match &named {
                            Some(candidate) => {
                                w.set_disc_album(candidate.title.clone().into());
                                w.set_disc_artist(candidate.artist.clone().into());
                                w.set_disc_year(
                                    candidate
                                        .date
                                        .as_deref()
                                        .and_then(|date| date.get(..4))
                                        .unwrap_or_default()
                                        .into(),
                                );
                                let rows: Vec<slint::ModelRc<slint::SharedString>> = candidate
                                    .tracks
                                    .iter()
                                    .map(|track| {
                                        let duration = track
                                            .length_ms
                                            .map(|ms| {
                                                format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
                                            })
                                            .unwrap_or_default();
                                        slint::ModelRc::from(Rc::new(slint::VecModel::from(vec![
                                            slint::SharedString::from(track.position.to_string()),
                                            slint::SharedString::from(track.title.clone()),
                                            slint::SharedString::from(duration),
                                        ])))
                                    })
                                    .collect();
                                w.set_disc_track_rows(Rc::new(slint::VecModel::from(rows)).into());
                                w.set_disc_named(true);
                            }
                            None => w.set_disc_named(false),
                        }
                        *disc_names.borrow_mut() = named;
                        w.set_conversion_cd_status(text.into());
                    }
                }
            }
        },
    );
    timer
}

/// What a scan of the drives found.
struct DiscInspection {
    /// The text the panel shows.
    text: String,
    /// The MusicBrainz identifier of the first readable audio disc.
    musicbrainz_id: Option<String>,
    audio_tracks: usize,
}

#[cfg(windows)]
fn inspect_discs() -> DiscInspection {
    use eternal_core::cdda::CddaReader;
    use eternal_windows::{cdrom_drives, CdromDevice};
    let drives = cdrom_drives();
    let mut lines = Vec::new();
    let mut musicbrainz_id = None;
    let mut audio_tracks = 0usize;
    for letter in drives {
        match CdromDevice::open(letter).and_then(|d| d.toc()) {
            Ok(toc) => {
                let count = toc.audio_tracks().count();
                let id = toc.musicbrainz_disc_id();
                crate::diagnostics::log(
                    "conversion",
                    &format!("{letter}: MusicBrainz disc ID {id}"),
                );
                if musicbrainz_id.is_none() && count > 0 && !id.is_empty() {
                    musicbrainz_id = Some(id);
                    audio_tracks = count;
                }
                lines.push(format!("{letter}: {count} audio track(s)"));
                for track in toc.audio_tracks() {
                    let seconds = track.duration_seconds() as u64;
                    lines.push(format!(
                        "Track {} - {}:{:02}",
                        track.number,
                        seconds / 60,
                        seconds % 60
                    ));
                }
            }
            Err(e) => lines.push(format!("{letter}: could not read an audio disc: {e}")),
        }
    }
    if lines.is_empty() {
        lines.push("No optical drives found.".into());
    }
    lines.push(
        "Track names come from MusicBrainz when the disc is known; only the disc identifier is sent."
            .into(),
    );
    DiscInspection {
        text: lines.join("\n"),
        musicbrainz_id,
        audio_tracks,
    }
}

#[cfg(not(windows))]
fn inspect_discs() -> DiscInspection {
    DiscInspection {
        text: "CD drive access is not implemented on this platform yet.".into(),
        musicbrainz_id: None,
        audio_tracks: 0,
    }
}

/// Ask MusicBrainz to name a disc.
///
/// A lookup that cannot run answers with a reason and the import falls back to
/// numbered tracks: a network problem must not stop a rip, but it should be
/// visible rather than look like an unknown disc.
pub(crate) fn lookup_disc(
    disc_id: &str,
    audio_tracks: usize,
) -> Result<Option<DiscCandidate>, String> {
    const USER_AGENT: &str = "Eternal/0.1.0 (https://github.com/LeakTechnologies/Eternal-Music)";
    let path = format!("/ws/2/discid/{disc_id}?fmt=json&inc=artists+recordings");
    // The service asks for one request per second and sheds load with 503 when it
    // is busy, so a rejected request backs off and retries before giving up.
    const DELAYS_MS: [u64; 5] = [1_000, 2_000, 4_000, 8_000, 15_000];
    let mut last_reason = String::new();
    for attempt in 0..=DELAYS_MS.len() {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(DELAYS_MS[attempt - 1]));
        }
        let response = match eternal_windows::http::get(
            "musicbrainz.org",
            &path,
            &[("User-Agent", USER_AGENT)],
            eternal_windows::http::DEFAULT_LIMIT,
        ) {
            Ok(response) => response,
            Err(error) => {
                last_reason = format!("{error:#}");
                continue;
            }
        };
        if response.status == 429 || response.status == 503 {
            last_reason = format!("MusicBrainz answered {}", response.status);
            continue;
        }
        if !response.is_success() {
            return Err(format!("MusicBrainz answered {}", response.status));
        }
        let candidates = parse_disc_lookup(&response.body).map_err(|error| format!("{error:#}"))?;
        let preferred = preferred_release_countries();
        let preferred_refs: Vec<&str> = preferred.iter().map(String::as_str).collect();
        return Ok(best_match_prefer(&candidates, audio_tracks, &preferred_refs).cloned());
    }
    Err(format!(
        "MusicBrainz is busy; the disc was not named ({last_reason})"
    ))
}

/// Regional pressing preference for disc-ID matching. MusicBrainz often lists
/// a multi-country release with no separate Canadian pressing; Canada shares
/// the North American release, so US is the second choice.
fn preferred_release_countries() -> Vec<String> {
    let country = eternal_windows::user_country_code().unwrap_or_default();
    let mut preferred = Vec::new();
    if !country.is_empty() {
        preferred.push(country.clone());
    }
    let fallback: &[&str] = match country.as_str() {
        "CA" => &["US"],
        "US" => &["CA"],
        "GB" => &["XE", "IE"],
        "IE" => &["GB", "XE"],
        "AU" | "NZ" => &["XE", "GB"],
        "MX" => &["US"],
        _ => &["XE"],
    };
    for code in fallback {
        if !preferred
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(code))
        {
            preferred.push((*code).to_owned());
        }
    }
    preferred
}
/// Resolve the release group for an already identified release.
fn lookup_release_group(release_id: &str) -> Option<String> {
    const USER_AGENT: &str = "Eternal/0.1.0 (https://github.com/LeakTechnologies/Eternal-Music)";
    if release_id.is_empty()
        || !release_id
            .chars()
            .all(|character| character.is_ascii_hexdigit() || character == '-')
    {
        return None;
    }
    let response = eternal_windows::http::get(
        "musicbrainz.org",
        &format!("/ws/2/release/{release_id}?fmt=json&inc=release-groups"),
        &[("User-Agent", USER_AGENT)],
        eternal_windows::http::DEFAULT_LIMIT,
    )
    .ok()?;
    if !response.is_success() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&response.body).ok()?;
    value
        .get("release-group")
        .and_then(|group| group.get("id"))
        .and_then(serde_json::Value::as_str)
        .filter(|id| {
            !id.is_empty()
                && id
                    .chars()
                    .all(|character| character.is_ascii_hexdigit() || character == '-')
        })
        .map(str::to_owned)
}

/// Download a release's front cover into `directory`.
///
/// The identifier comes from a remote answer, so it is checked to be a plain
/// UUID before it is put in a URL: a crafted identifier must not be able to
/// reach another host or another path. A square cover is preferred; when no
/// square image exists at all, the first usable non-square image is kept rather
/// than embedding nothing.
fn fetch_cover(release_id: &str, artist: &str, album: &str, directory: &Path) -> Option<PathBuf> {
    const USER_AGENT: &str = "Eternal/0.1.0 (https://github.com/LeakTechnologies/Eternal-Music)";
    let mut fallback: Option<(Vec<u8>, String)> = None;
    // The label's store rendition is normally the square digital cover, while
    // Cover Art Archive images are often photographs of a physical pressing.
    // Prefer a square image from either source, then keep a non-square one as
    // the last resort instead of leaving the track without a cover.
    match crate::enrich::find_official_cover_candidate(artist, album) {
        Ok(Some((bytes, source))) => {
            if crate::enrich::square_cover(&bytes) {
                return write_cover(directory, &bytes, &format!("the store {source}"));
            }
            crate::diagnostics::log(
                "conversion",
                "official store cover is not square; keeping it only as a fallback",
            );
            fallback = Some((bytes, source));
        }
        Ok(None) => {}
        Err(error) => {
            crate::diagnostics::log(
                "conversion",
                &format!("official cover art lookup failed: {error}"),
            );
        }
    }
    if release_id.is_empty()
        || !release_id
            .chars()
            .all(|character| character.is_ascii_hexdigit() || character == '-')
    {
        crate::diagnostics::log("conversion", "cover art refused: not a plain identifier");
        return fallback.and_then(|(bytes, source)| {
            write_cover(directory, &bytes, &format!("the store fallback {source}"))
        });
    }
    let mut archive_fallback: Option<(Vec<u8>, String)> = None;
    let release_paths = [
        format!("/release/{release_id}/front-1200"),
        format!("/release/{release_id}/front-500"),
    ];
    if let Some(cover) = fetch_square_or_fallback(&release_paths, directory, &mut archive_fallback)
    {
        return Some(cover);
    }
    // A physical pressing can have no release-level image while the release
    // group still has the artwork (Dirty Work is one). The release endpoint is
    // the authoritative way to find that group without guessing a title.
    if let Some(group_id) = lookup_release_group_id(release_id, USER_AGENT) {
        let group_paths = [
            format!("/release-group/{group_id}/front-1200"),
            format!("/release-group/{group_id}/front-500"),
        ];
        if let Some(cover) =
            fetch_square_or_fallback(&group_paths, directory, &mut archive_fallback)
        {
            return Some(cover);
        }
    }
    if let Some((bytes, source)) = fallback.or(archive_fallback) {
        return write_cover(directory, &bytes, &source);
    }
    None
}

fn write_cover(directory: &Path, bytes: &[u8], source: &str) -> Option<PathBuf> {
    let target = directory.join("cover.jpg");
    match std::fs::write(&target, bytes) {
        Ok(()) => {
            crate::diagnostics::log(
                "conversion",
                &format!("cover art taken from {source} ({} bytes)", bytes.len()),
            );
            Some(target)
        }
        Err(error) => {
            crate::diagnostics::log("conversion", &format!("cover art not saved: {error}"));
            None
        }
    }
}

/// Try each archive path in order, returning immediately on a square image.
/// A non-square image is remembered in `archive_fallback` so a later square
/// path can still win; the caller writes the fallback only after every path.
fn fetch_square_or_fallback(
    paths: &[String],
    directory: &Path,
    archive_fallback: &mut Option<(Vec<u8>, String)>,
) -> Option<PathBuf> {
    for path in paths {
        let Some(bytes) = fetch_archive_cover_bytes(path) else {
            continue;
        };
        if crate::enrich::square_cover(&bytes) {
            return write_cover(directory, &bytes, &format!("the archive {path}"));
        }
        crate::diagnostics::log(
            "conversion",
            &format!("archive cover at {path} is not square; holding it as a fallback"),
        );
        if archive_fallback.is_none() {
            *archive_fallback = Some((bytes, format!("the archive {path}")));
        }
    }
    None
}

fn lookup_release_group_id(release_id: &str, user_agent: &str) -> Option<String> {
    let release_lookup = format!("/ws/2/release/{release_id}?fmt=json&inc=release-groups");
    let response = match eternal_windows::http::get(
        "musicbrainz.org",
        &release_lookup,
        &[("User-Agent", user_agent)],
        eternal_windows::http::DEFAULT_LIMIT,
    ) {
        Ok(response) => response,
        Err(error) => {
            crate::diagnostics::log(
                "conversion",
                &format!("release-group lookup failed: {error:#}"),
            );
            return None;
        }
    };
    if !response.is_success() {
        crate::diagnostics::log(
            "conversion",
            &format!("release-group lookup answered {}", response.status),
        );
        return None;
    }
    let value: serde_json::Value = match serde_json::from_slice(&response.body) {
        Ok(value) => value,
        Err(error) => {
            crate::diagnostics::log(
                "conversion",
                &format!("release-group answer was not JSON: {error}"),
            );
            return None;
        }
    };
    let group_id = value
        .get("release-group")
        .and_then(|group| group.get("id"))
        .and_then(serde_json::Value::as_str)
        .filter(|id| {
            !id.is_empty()
                && id
                    .chars()
                    .all(|character| character.is_ascii_hexdigit() || character == '-')
        })
        .map(str::to_owned);
    if group_id.is_none() {
        crate::diagnostics::log("conversion", "release-group has no usable identifier");
    }
    group_id
}

/// Fetch one Cover Art Archive image body. The caller supplies a validated path.
fn fetch_archive_cover_bytes(path: &str) -> Option<Vec<u8>> {
    const USER_AGENT: &str = "Eternal/0.1.0 (https://github.com/LeakTechnologies/Eternal-Music)";
    let response = match eternal_windows::http::get(
        "coverartarchive.org",
        path,
        &[("User-Agent", USER_AGENT)],
        8 * 1024 * 1024,
    ) {
        Ok(response) => response,
        Err(error) => {
            crate::diagnostics::log("conversion", &format!("cover art failed: {error:#}"));
            return None;
        }
    };
    if !response.is_success() {
        crate::diagnostics::log(
            "conversion",
            &format!("cover art answered {}", response.status),
        );
        return None;
    }
    if response.body.is_empty() {
        crate::diagnostics::log("conversion", "cover art answered with nothing");
        return None;
    }
    Some(response.body)
}
/// A file name for a track: the title with the characters Windows forbids
/// replaced, or the track number when nothing usable is left.
fn file_stem(title: &str, number: u8) -> String {
    const FORBIDDEN: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let cleaned: String = title
        .chars()
        .map(|character| {
            if FORBIDDEN.contains(&character) || character.is_control() {
                '_'
            } else {
                character
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    if trimmed.is_empty() {
        format!("Track {number:02}")
    } else {
        trimmed.to_owned()
    }
}

/// Metadata that lets Eternal and Florian recognize an import without relying
/// on a title or a filename. The MusicBrainz keys are Picard's standard names;
/// the Eternal keys record the medium and the build that wrote the file.
fn cd_provenance(
    disc_id: &str,
    imported_at: &str,
    names: Option<&DiscCandidate>,
    named: Option<&eternal_core::metadata::NamedTrack>,
) -> Vec<(String, String)> {
    let version = env!("CARGO_PKG_VERSION");
    let mut pairs = vec![
        ("ETERNAL_SOURCE".into(), "CD".into()),
        ("ETERNAL_DISC_ID".into(), disc_id.to_owned()),
        ("ETERNAL_VERSION".into(), version.to_owned()),
        ("ETERNAL_IMPORTED_AT".into(), imported_at.to_owned()),
        ("encoded_by".into(), format!("Eternal {version}")),
    ];
    if let Some(names) = names {
        pairs.push(("MUSICBRAINZ_ALBUMID".into(), names.release_id.clone()));
        if let Some(group) = &names.release_group_id {
            pairs.push(("MUSICBRAINZ_RELEASEGROUPID".into(), group.clone()));
        }
        if !names.artist_ids.is_empty() {
            pairs.push((
                "MUSICBRAINZ_ALBUMARTISTID".into(),
                names.artist_ids.join(";"),
            ));
        }
    }
    if let Some(named) = named {
        if let Some(recording) = &named.recording_id {
            pairs.push(("MUSICBRAINZ_TRACKID".into(), recording.clone()));
        }
        if let Some(track) = &named.release_track_id {
            pairs.push(("MUSICBRAINZ_RELEASETRACKID".into(), track.clone()));
        }
        if !named.artist_ids.is_empty() {
            pairs.push(("MUSICBRAINZ_ARTISTID".into(), named.artist_ids.join(";")));
        }
    }
    pairs
}

/// Clear the CD import panel's disc-specific draft when the medium leaves or
/// changes. The next readable disc is scanned automatically by the disc poll.
pub(crate) fn clear_disc_import_state(window: &AppWindow, message: &str) {
    window.set_disc_named(false);
    window.set_disc_album("".into());
    window.set_disc_artist("".into());
    window.set_disc_year("".into());
    window.set_disc_track_rows(
        Rc::new(slint::VecModel::from(Vec::<
            slint::ModelRc<slint::SharedString>,
        >::new()))
        .into(),
    );
    window.set_conversion_cd_status(message.into());
    if !window.get_conversion_busy() {
        window.set_conversion_progress(0.0);
        window.set_conversion_progress_label("".into());
    }
}

/// The scan's own text, with the disc's names in place of its numbers.
fn named_status(scan: &str, candidate: &DiscCandidate) -> String {
    let mut lines = Vec::new();
    if let Some(first) = scan.lines().next() {
        lines.push(first.to_owned());
    }
    let date = candidate
        .date
        .as_deref()
        .map(|date| format!(" ({date})"))
        .unwrap_or_default();
    lines.push(format!("{} - {}{date}", candidate.artist, candidate.title));
    for track in &candidate.tracks {
        let duration = track
            .length_ms
            .map(|ms| format!("  {}:{:02}", ms / 60_000, ms / 1000 % 60))
            .unwrap_or_default();
        lines.push(format!("{}. {}{duration}", track.position, track.title));
    }
    lines.push("Names from MusicBrainz. Only the disc identifier is sent.".into());
    lines.join("\n")
}

#[cfg(windows)]
fn import_cd(
    drive: char,
    destination: PathBuf,
    settings: EncoderSettings,
    add: bool,
    names: Option<DiscCandidate>,
    stop: Arc<AtomicBool>,
    sender: mpsc::Sender<Update>,
) {
    use eternal_core::cdda::{write_track_wav, CddaReader};
    let mut names = names;
    if let Some(candidate) = names.as_mut() {
        if candidate.release_group_id.is_none() {
            candidate.release_group_id = lookup_release_group(&candidate.release_id);
        }
    }
    let mut outputs = Vec::new();
    let mut existing = 0usize;
    let mut skipped = 0usize;
    let mut ledger = load_ledger(&destination);
    let mut current_track: Option<u8> = None;
    let result = (|| -> anyhow::Result<()> {
        let mut reader = eternal_windows::CdromDevice::open(drive)?;
        let toc = reader.toc()?;
        let tracks: Vec<_> = toc.audio_tracks().collect();
        anyhow::ensure!(!tracks.is_empty(), "No audio tracks on this disc");
        let converter = Converter::discover()?;
        let scratch = std::env::temp_dir().join(format!(
            "eternal-cd-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&scratch)?;
        // This guard owns a newly created directory only; it never owns source music.
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Scratch(scratch);
        // The disc carries no picture, so the archive's is written into every
        // track it names. Always attempt the lookup: the release-level flag is
        // only a hint and a physical pressing without its own image can still
        // inherit the release group's front cover. A miss keeps numbered art
        // rather than blocking the rip.
        let cover = names
            .as_ref()
            .filter(|candidate| !candidate.release_id.is_empty())
            .and_then(|candidate| {
                fetch_cover(
                    &candidate.release_id,
                    &candidate.artist,
                    &candidate.title,
                    &scratch.0,
                )
            });
        let count = tracks.len();
        let extension = settings.encoder.extension();
        let disc_id = toc.musicbrainz_disc_id();
        let imported_at = eternal_core::xml_timestamp(std::time::SystemTime::now());
        let mut completed = 0usize;
        for track in tracks {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            current_track = Some(track.number);
            let _ = sender.send(Update::Progress {
                completed,
                total: count,
                label: format!("Importing track {} of {count}", track.number),
            });
            if let Some(path) = already_imported(&ledger, &disc_id, track.number, extension) {
                skipped += 1;
                completed += 1;
                let _ = sender.send(Update::Progress {
                    completed,
                    total: count,
                    label: format!(
                        "Skipping track {} of {count} - already imported",
                        track.number
                    ),
                });
                let _ = sender.send(Update::Status(format!(
                    "Skipping track {} — already imported",
                    track.number
                )));
                crate::diagnostics::log(
                    "conversion",
                    &format!(
                        "skipped G: track {} because {} is already recorded",
                        track.number,
                        path.display()
                    ),
                );
                if add {
                    // A previous interrupted rip may have written the file and
                    // ledger entry without reaching the final library import.
                    let _ = sender.send(Update::TrackImported(path));
                }
                let _ = sender.send(Update::TrackStatus {
                    track: track.number,
                    failed: false,
                });
                current_track = None;
                continue;
            }
            anyhow::ensure!(reader.toc()? == toc, "The disc changed during import");
            let _ = sender.send(Update::Status(format!(
                "Importing track {} of {count}…",
                track.number
            )));
            let named = names.as_ref().and_then(|candidate| {
                candidate
                    .tracks
                    .iter()
                    .find(|named| named.position == u32::from(track.number))
            });
            // The file is named after the track when the disc is known, so a rip
            // lands in the folder the way the reference's does rather than as
            // "Track 03". Without a name the number is the best that can be said.
            let stem = match named {
                Some(named) => file_stem(&named.title, track.number),
                None => format!("Track {:02}", track.number),
            };
            let wav = scratch.0.join(format!("{stem}.wav"));
            write_track_wav(&mut reader, track, &wav)?;
            let mut tags = match (named, names.as_ref()) {
                (Some(named), Some(candidate)) => Tags {
                    artwork: cover.clone(),
                    title: Some(named.title.clone()),
                    artist: Some(if named.artist.is_empty() {
                        candidate.artist.clone()
                    } else {
                        named.artist.clone()
                    }),
                    album: Some(candidate.title.clone()),
                    album_artist: Some(candidate.artist.clone()),
                    track_number: Some(u32::from(track.number)),
                    track_total: Some(u32::try_from(count).unwrap_or_default()),
                    disc_number: candidate
                        .disc_total
                        .filter(|total| *total > 1)
                        .and(candidate.disc_number),
                    disc_total: candidate.disc_total.filter(|total| *total > 1),
                    year: candidate
                        .date
                        .as_deref()
                        .and_then(|date| date.get(..4))
                        .and_then(|year| year.parse().ok()),
                    ..Default::default()
                },
                _ => Tags {
                    title: Some(format!("Track {:02}", track.number)),
                    track_number: Some(u32::from(track.number)),
                    track_total: Some(u32::try_from(count).unwrap_or_default()),
                    ..Default::default()
                },
            };
            tags.extra = cd_provenance(&disc_id, &imported_at, names.as_ref(), named);
            tags.comment = Some(format!(
                "Eternal {} CD import; discid={disc_id}",
                env!("CARGO_PKG_VERSION")
            ));
            let converted = converter.convert(&wav, &destination, &settings, &tags)?;
            // The converter numbers a copy when the name is taken. Saying so is
            // better than letting a second import of the same disc look like it
            // replaced the first one.
            let expected = destination.join(format!("{stem}.{extension}"));
            if converted.path != expected {
                existing += 1;
            }
            ledger.imports.push(ImportRecord {
                disc_id: disc_id.clone(),
                release_id: names.as_ref().map(|names| names.release_id.clone()),
                track_number: track.number,
                format: extension.to_owned(),
                path: converted.path.to_string_lossy().into_owned(),
                eternal_version: env!("CARGO_PKG_VERSION").to_owned(),
                imported_at: imported_at.clone(),
            });
            ledger.version = 1;
            if let Err(error) = save_ledger(&destination, &ledger) {
                crate::diagnostics::log(
                    "conversion",
                    &format!("could not record the import ledger: {error:#}"),
                );
            }
            if add {
                let _ = sender.send(Update::TrackImported(converted.path.clone()));
            }
            outputs.push(converted.path);
            std::fs::remove_file(wav)?;
            completed += 1;
            let _ = sender.send(Update::Progress {
                completed,
                total: count,
                label: format!("Imported track {} of {count}", track.number),
            });
            let _ = sender.send(Update::TrackStatus {
                track: track.number,
                failed: false,
            });
            current_track = None;
        }
        Ok(())
    })();
    if result.is_err() {
        if let Some(track) = current_track {
            let _ = sender.send(Update::TrackStatus {
                track,
                failed: true,
            });
        }
    }
    let state = if let Err(error) = result {
        format!("Import stopped: {error:#}")
    } else if stop.load(Ordering::Relaxed) {
        "Stopped after current track".into()
    } else {
        "CD import finished".into()
    };
    let summary = format!(
        "{state}. {} track(s) saved{}{}.{}{}",
        outputs.len(),
        if existing == 0 {
            String::new()
        } else {
            format!("; {existing} already existed in that folder and were saved as new copies")
        },
        if skipped == 0 {
            String::new()
        } else {
            format!("; {skipped} skipped as already imported")
        },
        if outputs.is_empty() { "" } else { "\n" },
        outputs
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    );
    let saved = outputs.len();
    let _ = sender.send(Update::Finished {
        outputs,
        add,
        incremental: add,
        summary,
    });
    crate::diagnostics::log(
        "conversion",
        &format!(
            "audio CD import: {state}; {saved} track(s) saved, {existing} already existed, {skipped} skipped as already imported"
        ),
    );
}

#[cfg(not(windows))]
fn import_cd(
    _: char,
    _: PathBuf,
    _: EncoderSettings,
    _: bool,
    _: Option<DiscCandidate>,
    _: Arc<AtomicBool>,
    sender: mpsc::Sender<Update>,
) {
    let _ = sender.send(Update::Finished {
        outputs: vec![],
        add: false,
        incremental: false,
        summary: "CD import is not implemented on this platform yet.".into(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offered_presets_are_valid_and_reject_unknown_choices() {
        for index in 0..6 {
            // The defaults for that encoder: its own bit rate and Auto rates.
            let choice = choices(index);
            settings(
                index,
                choice.bit_rate_default,
                choice.sample_rate_default,
                0,
            )
            .unwrap()
            .validate()
            .unwrap();
        }
        assert!(settings(-1, 0, 0, 0).is_err());
        assert!(settings(6, 0, 0, 0).is_err());
    }

    #[test]
    fn a_lossless_encoder_offers_no_bit_rate_and_the_panel_hides_it() {
        for index in [1, 3, 4, 5] {
            let choice = choices(index);
            assert!(choice.bit_rates.is_empty(), "format {index}");
        }
        // Apple Lossless and FLAC have no rate list in the retained evidence, so
        // Auto is the only choice; the PCM formats do have one.
        assert_eq!(choices(1).sample_rates.len(), 1);
        assert_eq!(choices(5).sample_rates.len(), 1);
        assert_eq!(choices(3).sample_rates.len(), 11, "Auto plus ten rates");
        assert_eq!(choices(4).sample_rates.len(), 11);
        assert_eq!(choices(2).bit_rates, EncoderSettings::MP3_BITRATES.to_vec());
        assert_eq!(choices(2).sample_rates.len(), 10, "Auto plus nine rates");
        assert_eq!(choices(0).sample_rates.len(), 1, "AAC keeps Auto");
    }

    #[test]
    fn a_chosen_channel_count_reaches_the_settings() {
        use eternal_core::encode::Channels;
        let mono = settings(5, 0, 0, 1).unwrap();
        assert_eq!(mono.channels, Channels::Mono);
        let stereo = settings(5, 0, 0, 2).unwrap();
        assert_eq!(stereo.channels, Channels::Stereo);
        assert_eq!(settings(5, 0, 0, 0).unwrap().channels, Channels::Automatic);
    }

    #[test]
    fn a_chosen_bit_rate_reaches_the_settings() {
        let index = EncoderSettings::MP3_BITRATES
            .iter()
            .position(|rate| *rate == 320)
            .unwrap();
        let chosen = settings(2, index, 0, 0).unwrap();
        assert_eq!(chosen.bitrate_kbps, Some(320));
    }

    #[test]
    fn the_ledger_skips_only_the_same_disc_track_and_format() {
        let dir = std::env::temp_dir().join(format!(
            "eternal-ledger-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Black Cherry.flac");
        std::fs::write(&file, b"flac").unwrap();
        let ledger = ImportLedger {
            version: 1,
            imports: vec![ImportRecord {
                disc_id: "disc".into(),
                release_id: Some("release".into()),
                track_number: 3,
                format: "flac".into(),
                path: file.to_string_lossy().into_owned(),
                eternal_version: "0.1.31".into(),
                imported_at: "2026-11-04T00:00:00Z".into(),
            }],
        };
        save_ledger(&dir, &ledger).unwrap();
        let loaded = load_ledger(&dir);
        assert_eq!(
            already_imported(&loaded, "disc", 3, "flac"),
            Some(file.clone())
        );
        assert!(already_imported(&loaded, "disc", 3, "mp3").is_none());
        assert!(already_imported(&loaded, "other", 3, "flac").is_none());
        assert!(already_imported(&loaded, "disc", 4, "flac").is_none());
        std::fs::remove_file(&file).unwrap();
        assert!(already_imported(&loaded, "disc", 3, "flac").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
