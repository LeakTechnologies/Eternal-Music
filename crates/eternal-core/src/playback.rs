//! Playback: queue, transport state, and the audio sink.
//!
//! The player core is platform-agnostic. It drives a [`Decoder`] into an
//! [`AudioOutput`] on a dedicated thread and publishes state through a snapshot
//! the UI can poll, so rendering never blocks on decode or the device.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use anyhow::{anyhow, Result};

use crate::cdda::{CddaReader, CddaTrack};
use crate::decode::{open_decoder, CddaDecoder, Decoder};
use crate::model::TrackId;
use crate::probe::AudioFormat;

/// One entry in the play queue. Paths are resolved by the library layer, so the
/// player never needs to know about the library model.
#[derive(Debug, Clone)]
pub struct QueueItem {
    pub track_id: Option<TrackId>,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The file to decode. Empty for a direct CD-DA track.
    pub path: PathBuf,
    pub duration_seconds: Option<f64>,
    /// A live CD track. When set, `path` is ignored.
    pub cdda: Option<CddaTrack>,
}

/// Opens a drive for direct CD-DA playback.
pub type CddaOpener = dyn Fn(char) -> Result<Box<dyn CddaReader + Send>> + Send + Sync;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    One,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayState {
    Stopped,
    Playing,
    Paused,
}

/// A destination for PCM. Implementations own the device.
pub trait AudioOutput: Send {
    /// Open (or reopen) the device for this stream format.
    fn open(&mut self, format: AudioFormat) -> Result<()>;
    /// Write interleaved f32 frames, blocking until the device accepts them.
    fn write(&mut self, samples: &[f32]) -> Result<usize>;
    /// Frames the device has consumed, for position reporting.
    fn played_frames(&self) -> u64;
    /// Frames accepted by the sink but not yet handed to the device.
    ///
    /// These are still in flight, so the audible position trails
    /// [`AudioOutput::played_frames`] by this amount. Sinks that report the
    /// device position directly may leave this at zero.
    fn queued_frames(&self) -> u64 {
        0
    }
    fn close(&mut self);
}

/// A track the player left before it reached its end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeftEarly {
    pub track: TrackId,
    /// How far the track had played when it was left, in seconds.
    pub at_seconds: f64,
}

/// How far a track has to have played before advancing past it stops being a
/// skip.
///
/// The original writes a skip - one more skip count and a skip date - only when
/// a track is advanced past inside a short window at its start, and an advance
/// after that window but before the track's end writes nothing at all. Against
/// 11.0.0.163 the original stamped skips at 2.9 to 18.1 seconds of playback,
/// read from its own skip date, and stamped nothing once the advance took
/// effect at about 21 seconds: on a 144 second track and again on a 404 second
/// track, which rules out a share of the track's length. The boundary lies in
/// that bracket, and 20 seconds is the round value inside it. See
/// `evidence/itunes11-skip-movements.json`.
pub const SKIP_WINDOW_SECONDS: f64 = 20.0;

/// Snapshot the UI reads without touching the audio thread.
#[derive(Debug, Clone)]
pub struct PlayerStatus {
    pub state: PlayState,
    pub queue_position: usize,
    pub queue_len: usize,
    /// The track the player is on, by identity rather than by position.
    ///
    /// The playback order is the player's own, and differs from the queue the
    /// caller supplied when shuffle is on, so the player is the only place
    /// that can answer which track is playing.
    pub current_track: Option<TrackId>,
    /// The live CD track the player is on, when it is not playing a file.
    pub current_cdda: Option<CddaTrack>,
    /// How many tracks have reached their end since the player was created.
    ///
    /// The original counts a play when a track finishes rather than when it
    /// starts, so a host needs to hear that a track ended to count it.
    pub completed_plays: u64,
    /// How many tracks have been left before they reached their end.
    ///
    /// The original counts an advance past a track as a skip only inside the
    /// track's first seconds, so a host reads this counter to hear that a track
    /// was left and [`PlayerStatus::last_left_early`] to learn which one and
    /// how far it had played. A track that reached its end moves
    /// [`PlayerStatus::completed_plays`] instead.
    pub left_early: u64,
    /// The track most recently left before its end, and how far it had played.
    pub last_left_early: Option<LeftEarly>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub position_seconds: f64,
    pub duration_seconds: Option<f64>,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    /// Last failure, retained until another queue or transport attempt.
    pub last_error: Option<String>,
}

impl Default for PlayerStatus {
    fn default() -> Self {
        Self {
            state: PlayState::Stopped,
            queue_position: 0,
            queue_len: 0,
            current_track: None,
            current_cdda: None,
            completed_plays: 0,
            left_early: 0,
            last_left_early: None,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            position_seconds: 0.0,
            duration_seconds: None,
            volume: 1.0,
            shuffle: false,
            repeat: RepeatMode::Off,
            last_error: None,
        }
    }
}

enum Command {
    Play,
    Pause,
    Resume,
    Stop,
    Step(i64),
    Seek(f64),
    Volume(f32),
    Shuffle(bool),
    Repeat(RepeatMode),
    Queue(Vec<QueueItem>, usize),
    QueueNext(Vec<QueueItem>),
    QueueAppend(Vec<QueueItem>),
    BeginFileEdit {
        path: PathBuf,
        token: u64,
        reply: mpsc::Sender<bool>,
    },
    FinishFileEdit(u64),
    Shutdown,
}

struct Shared {
    status: Mutex<PlayerStatus>,
    /// Bumped on every state change so the UI can skip redundant repaints.
    generation: AtomicU64,
    /// Set by `seek`, consumed by the audio thread at the next block boundary.
    seek_to: Mutex<Option<f64>>,
}

impl Shared {
    fn update(&self, f: impl FnOnce(&mut PlayerStatus)) {
        if let Ok(mut s) = self.status.lock() {
            f(&mut s);
        }
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
}

/// Handle used by the UI to drive playback.
pub struct Player {
    tx: mpsc::Sender<Command>,
    shared: Arc<Shared>,
    edit_token: AtomicU64,
}

impl Player {
    /// Spawn the audio thread against `output`.
    pub fn spawn<O: AudioOutput + 'static>(output: O) -> Self {
        Self::spawn_with_cdda(output, None)
    }

    /// Spawn the audio thread with an optional direct CD-DA opener.
    pub fn spawn_with_cdda<O: AudioOutput + 'static>(
        output: O,
        cdda: Option<Arc<CddaOpener>>,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<Command>();
        let shared = Arc::new(Shared {
            status: Mutex::new(PlayerStatus::default()),
            generation: AtomicU64::new(0),
            seek_to: Mutex::new(None),
        });

        let thread_shared = Arc::clone(&shared);

        std::thread::spawn(move || run_audio_thread(output, rx, thread_shared, cdda));

        Self {
            tx,
            shared,
            edit_token: AtomicU64::new(1),
        }
    }

    fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }

    pub fn set_queue(&self, items: Vec<QueueItem>) {
        self.send(Command::Queue(items, 0));
    }
    /// Replace the queue without discarding entries before the requested start.
    /// The index addresses the supplied queue, even when shuffle is enabled.
    pub fn set_queue_at(&self, items: Vec<QueueItem>, start: usize) -> Result<()> {
        anyhow::ensure!(start < items.len(), "Queue start is out of range");
        self.send(Command::Queue(items, start));
        Ok(())
    }
    /// Put items immediately after the current track in play order.
    pub fn queue_next(&self, items: Vec<QueueItem>) {
        self.send(Command::QueueNext(items));
    }
    /// Append items to the end of the queue.
    pub fn queue_append(&self, items: Vec<QueueItem>) {
        self.send(Command::QueueAppend(items));
    }
    pub fn play(&self) {
        self.send(Command::Play);
    }
    pub fn pause(&self) {
        self.send(Command::Pause);
    }
    pub fn resume(&self) {
        self.send(Command::Resume);
    }
    pub fn stop(&self) {
        self.send(Command::Stop);
    }
    pub fn next(&self) {
        self.send(Command::Step(1));
    }
    pub fn previous(&self) {
        self.send(Command::Step(-1));
    }
    pub fn seek(&self, seconds: f64) {
        self.send(Command::Seek(seconds));
    }
    pub fn set_volume(&self, v: f32) {
        self.send(Command::Volume(v));
    }
    pub fn set_shuffle(&self, on: bool) {
        self.send(Command::Shuffle(on));
    }
    pub fn set_repeat(&self, r: RepeatMode) {
        self.send(Command::Repeat(r));
    }

    /// Release a matching decoder while an atomic file replacement runs. Queue,
    /// audible position and play/skip counters survive; a paused song stays paused.
    pub fn with_file_released<T>(
        &self,
        path: &std::path::Path,
        edit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let token = self.edit_token.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = mpsc::channel();
        self.tx
            .send(Command::BeginFileEdit {
                path: path.to_owned(),
                token,
                reply,
            })
            .map_err(|_| anyhow::anyhow!("Audio thread is unavailable"))?;
        let held = match answer.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(held) => held,
            Err(_) => {
                self.send(Command::FinishFileEdit(token));
                return Err(anyhow::anyhow!(
                    "Could not release the playing file in time; retry the artwork save"
                ));
            }
        };
        struct Resume<'a> {
            player: &'a Player,
            token: Option<u64>,
        }
        impl Drop for Resume<'_> {
            fn drop(&mut self) {
                if let Some(token) = self.token {
                    self.player.send(Command::FinishFileEdit(token));
                }
            }
        }
        let _resume = Resume {
            player: self,
            token: held.then_some(token),
        };
        edit()
    }

    pub fn status(&self) -> PlayerStatus {
        self.shared
            .status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    /// The position the listener is hearing, without copying the rest of the
    /// status.
    ///
    /// The display needs the position far more often than it needs the title
    /// or the error, and `status` clones strings. This reads only the number.
    pub fn position_seconds(&self) -> f64 {
        self.shared
            .status
            .lock()
            .map(|s| s.position_seconds)
            .unwrap_or_default()
    }

    /// Whether the player is currently producing sound.
    pub fn is_playing(&self) -> bool {
        self.shared
            .status
            .lock()
            .map(|s| s.state == PlayState::Playing)
            .unwrap_or_default()
    }

    /// Monotonic counter bumped on every state change.
    pub fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Relaxed)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
    }
}

/// Position the listener is actually hearing.
///
/// The device reports frames it has pulled from the sink, but audio still held in
/// the sink's buffer has not been heard yet, so that must be subtracted.
fn audible_position(
    base_seconds: f64,
    frames_at_base: u64,
    played_frames: u64,
    queued_frames: u64,
    rate_hz: f64,
) -> f64 {
    let audible = played_frames.saturating_sub(queued_frames);
    base_seconds + audible.saturating_sub(frames_at_base) as f64 / rate_hz
}

/// Fisher-Yates using a deterministic xorshift. Reproducible for tests; this is
/// not a security boundary.
fn shuffle_order(len: usize, seed: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..len).collect();
    if len < 2 {
        return order;
    }
    let mut x = seed | 1;
    for i in (1..len).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        order.swap(i, (x % (i as u64 + 1)) as usize);
    }
    order
}

/// Record that the track the player is on was left before its end.
///
/// Nothing is recorded when the player was not on a track: a stopped player has
/// nothing to leave, and a track that reached its end has already been counted
/// by `completed_plays`. The track and its position are read together under one
/// lock so a host never sees a count that belongs to another position.
fn note_leave(shared: &Shared) {
    let left = {
        let Ok(status) = shared.status.lock() else {
            return;
        };
        if !matches!(status.state, PlayState::Playing | PlayState::Paused) {
            return;
        }
        status.current_track.map(|track| LeftEarly {
            track,
            at_seconds: status.position_seconds,
        })
    };
    if let Some(left) = left {
        shared.update(|s| {
            s.left_early = s.left_early.saturating_add(1);
            s.last_left_early = Some(left);
        });
    }
}

fn run_audio_thread<O: AudioOutput + 'static>(
    mut output: O,
    rx: mpsc::Receiver<Command>,
    shared: Arc<Shared>,
    cdda: Option<Arc<CddaOpener>>,
) {
    let mut queue: Vec<QueueItem> = Vec::new();
    let mut order: Vec<usize> = Vec::new();
    let mut cursor: usize = 0;
    let mut decoder: Option<Box<dyn Decoder>> = None;
    let mut opened_format: Option<AudioFormat> = None;
    let mut paused = false;
    let mut stopped = true;
    let mut shuffle = false;
    let mut repeat = RepeatMode::Off;
    let mut failed_opens = 0usize;
    let mut file_edit: Option<(u64, bool, f64)> = None;
    let mut deferred = std::collections::VecDeque::new();

    // Position is rebased from the device rather than accumulated per decoded
    // block, so it tracks what is audible instead of how fast we can decode.
    // `base_seconds` is the position that corresponds to `frames_at_base`.
    let mut base_seconds = 0.0f64;
    let mut frames_at_base = 0u64;

    loop {
        let playing = !stopped && !paused;

        // When live, drain queued commands without blocking; otherwise block.
        let cmd = if file_edit.is_none() && !deferred.is_empty() {
            deferred.pop_front()
        } else if playing {
            match rx.try_recv() {
                Ok(c) => Some(c),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        };

        if let Some((token, _, _)) = file_edit {
            let allowed = matches!(cmd.as_ref(), Some(Command::Shutdown))
                || matches!(cmd.as_ref(), Some(Command::FinishFileEdit(ending)) if *ending == token);
            if !allowed {
                if let Some(command) = cmd {
                    deferred.push_back(command);
                }
                continue;
            }
        }
        match cmd {
            Some(Command::BeginFileEdit { path, token, reply }) => {
                let matches = order
                    .get(cursor)
                    .and_then(|index| queue.get(*index))
                    .is_some_and(|item| {
                        item.path
                            .canonicalize()
                            .unwrap_or_else(|_| item.path.clone())
                            == path.canonicalize().unwrap_or(path.clone())
                    });
                if matches && !stopped {
                    let position = shared
                        .status
                        .lock()
                        .map(|status| status.position_seconds)
                        .unwrap_or(0.0);
                    file_edit = Some((token, paused, position));
                    decoder = None;
                    opened_format = None;
                    output.close();
                    paused = true;
                    shared.update(|status| status.state = PlayState::Paused);
                    let _ = reply.send(true);
                } else {
                    let _ = reply.send(false);
                }
            }
            Some(Command::FinishFileEdit(token)) => {
                if let Some((held, was_paused, position)) = file_edit {
                    if held == token {
                        file_edit = None;
                        paused = was_paused;
                        if let Ok(mut seek) = shared.seek_to.lock() {
                            *seek = Some(position);
                        }
                        shared.update(|status| {
                            status.state = if paused {
                                PlayState::Paused
                            } else {
                                PlayState::Playing
                            };
                            status.position_seconds = position;
                        });
                    }
                }
            }
            Some(Command::Shutdown) => break,
            Some(Command::Queue(items, start)) => {
                failed_opens = 0;
                shared.update(|s| s.last_error = None);
                let was_playing = !stopped;
                // A queue that replaces one while it plays leaves the playing
                // track early, and the original counts that as a skip. A queue
                // that starts the same track again does not leave it: the
                // player restarts the track it is already on, so no track was
                // advanced past and nothing is recorded.
                let incoming = items.get(start).and_then(|item| item.track_id);
                let outgoing = shared
                    .status
                    .lock()
                    .ok()
                    .and_then(|status| status.current_track);
                if incoming != outgoing {
                    note_leave(&shared);
                }
                queue = items;
                order = if shuffle {
                    shuffle_order(queue.len(), queue.len() as u64 + 13)
                } else {
                    (0..queue.len()).collect()
                };
                cursor = order.iter().position(|&index| index == start).unwrap_or(0);
                if !was_playing {
                    stopped = true;
                }
                decoder = None;
                opened_format = None;
                let len = queue.len();
                shared.update(|s| {
                    s.queue_len = len;
                    s.queue_position = cursor;
                    s.current_track = current_track_id(&queue, &order, cursor);
                    s.current_cdda = current_cdda(&queue, &order, cursor);
                });
            }
            Some(command @ (Command::QueueNext(_) | Command::QueueAppend(_))) => {
                let (items, insert_next) = match command {
                    Command::QueueNext(items) => (items, true),
                    Command::QueueAppend(items) => (items, false),
                    _ => unreachable!(),
                };
                if items.is_empty() {
                    continue;
                }
                if queue.is_empty() {
                    queue = items;
                    order = if shuffle {
                        shuffle_order(queue.len(), queue.len() as u64 + 13)
                    } else {
                        (0..queue.len()).collect()
                    };
                    cursor = 0;
                    stopped = false;
                    paused = false;
                    decoder = None;
                    opened_format = None;
                    failed_opens = 0;
                    shared.update(|s| {
                        s.last_error = None;
                        s.state = PlayState::Playing;
                        s.queue_len = queue.len();
                        s.queue_position = cursor;
                        s.current_track = current_track_id(&queue, &order, cursor);
                        s.current_cdda = current_cdda(&queue, &order, cursor);
                    });
                } else {
                    let first_new = queue.len();
                    queue.extend(items);
                    let added: Vec<usize> = (first_new..queue.len()).collect();
                    if insert_next {
                        let at = (cursor + 1).min(order.len());
                        order.splice(at..at, added);
                    } else {
                        order.extend(added);
                    }
                    shared.update(|s| s.queue_len = queue.len());
                }
            }
            Some(Command::Play) => {
                failed_opens = 0;
                shared.update(|s| s.last_error = None);
                stopped = queue.is_empty();
                paused = false;
                shared.update(|s| {
                    s.state = if stopped {
                        PlayState::Stopped
                    } else {
                        PlayState::Playing
                    }
                });
            }
            Some(Command::Pause) => {
                if !stopped {
                    paused = true;
                    shared.update(|s| s.state = PlayState::Paused);
                }
            }
            Some(Command::Resume) => {
                paused = false;
                stopped = false;
                shared.update(|s| s.state = PlayState::Playing);
            }
            Some(Command::Stop) => {
                failed_opens = 0;
                shared.update(|s| s.last_error = None);
                paused = false;
                stopped = true;
                decoder = None;
                opened_format = None;
                output.close();
                shared.update(|s| {
                    s.state = PlayState::Stopped;
                    s.position_seconds = 0.0;
                    s.current_cdda = None;
                });
            }
            Some(Command::Step(delta)) => {
                failed_opens = 0;
                shared.update(|s| s.last_error = None);
                if queue.is_empty() {
                    continue;
                }
                if order.len() != queue.len() {
                    order = (0..queue.len()).collect();
                }
                // The transport moved past the track that was playing; the
                // player records how far it had played, before the position is
                // reset for the track that follows.
                note_leave(&shared);
                let len = order.len();
                cursor = (cursor as i64 + delta).rem_euclid(len as i64) as usize;
                decoder = None;
                opened_format = None;
                output.close();
                if let Ok(mut pending) = shared.seek_to.lock() {
                    *pending = None;
                }
                shared.update(|s| {
                    s.queue_position = cursor;
                    s.position_seconds = 0.0;
                    if let Some(item) = order.get(cursor).and_then(|&i| queue.get(i)) {
                        s.title = item.title.clone();
                        s.artist = item.artist.clone();
                        s.album = item.album.clone();
                        s.duration_seconds = item.duration_seconds;
                    }
                    s.current_track = current_track_id(&queue, &order, cursor);
                    s.current_cdda = current_cdda(&queue, &order, cursor);
                    s.state = if stopped {
                        PlayState::Stopped
                    } else if paused {
                        PlayState::Paused
                    } else {
                        PlayState::Playing
                    };
                });
            }
            Some(Command::Seek(secs)) => {
                if secs.is_finite() {
                    if let Ok(mut g) = shared.seek_to.lock() {
                        *g = Some(secs.max(0.0));
                    }
                }
            }
            Some(Command::Volume(v)) => {
                let v = if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    1.0
                };
                shared.update(|s| s.volume = v);
            }
            Some(Command::Shuffle(on)) => {
                shuffle = on;
                let current = order.get(cursor).copied();
                order = if shuffle {
                    shuffle_order(queue.len(), queue.len() as u64 + cursor as u64 + 13)
                } else {
                    (0..queue.len()).collect()
                };
                // Keep the current track playing when the order changes.
                cursor = current
                    .and_then(|c| order.iter().position(|&i| i == c))
                    .unwrap_or(0);
                shared.update(|s| {
                    s.shuffle = on;
                    s.queue_position = cursor;
                    s.current_track = current_track_id(&queue, &order, cursor);
                    s.current_cdda = current_cdda(&queue, &order, cursor);
                });
            }
            Some(Command::Repeat(r)) => {
                repeat = r;
                shared.update(|s| s.repeat = r);
            }
            None => {}
        }

        if file_edit.is_some() || stopped || paused || queue.is_empty() {
            continue;
        }

        // Open the current track if needed.
        if decoder.is_none() {
            let Some(&qindex) = order.get(cursor) else {
                continue;
            };
            let Some(item) = queue.get(qindex) else {
                continue;
            };
            match open_queue_item(item, cdda.as_deref()) {
                Ok(d) => {
                    let fmt = d.output_format();
                    if opened_format != Some(fmt) {
                        if let Err(error) = output.open(fmt) {
                            stopped = true;
                            output.close();
                            shared.update(|s| {
                                s.state = PlayState::Stopped;
                                s.last_error =
                                    Some(format!("Could not open audio output: {error:#}"));
                            });
                            continue;
                        }
                    }
                    failed_opens = 0;
                    opened_format = Some(fmt);
                    let dur = item.duration_seconds.or_else(|| d.duration_seconds());
                    let (title, artist, album) =
                        (item.title.clone(), item.artist.clone(), item.album.clone());
                    // A fresh decoder starts the stream at zero.
                    frames_at_base = output.played_frames() + output.queued_frames();
                    base_seconds = 0.0;
                    decoder = Some(d);
                    shared.update(|s| {
                        s.title = title;
                        s.artist = artist;
                        s.album = album;
                        s.duration_seconds = dur;
                        s.queue_position = cursor;
                        s.current_track = item.track_id;
                        s.current_cdda = item.cdda.clone();
                        s.state = PlayState::Playing;
                    });
                }
                Err(error) => {
                    failed_opens += 1;
                    shared.update(|s| {
                        s.last_error = Some(format!("Could not play {}: {error:#}", item.title));
                    });
                    // Skip unplayable files, but stop after one failed pass.
                    if failed_opens < order.len() {
                        cursor = (cursor + 1) % order.len();
                        let q = order.get(cursor).copied();
                        shared.update(|s| {
                            s.queue_position = q.map_or(0, |v| cursor_of(&order, v));
                            s.current_track = current_track_id(&queue, &order, cursor);
                            s.current_cdda = current_cdda(&queue, &order, cursor);
                        });
                        continue;
                    }
                    stopped = true;
                    output.close();
                    shared.update(|s| s.state = PlayState::Stopped);
                    continue;
                }
            }
        }

        // Honour a pending seek at a block boundary.
        let pending = shared.seek_to.lock().ok().and_then(|mut g| g.take());
        if let Some(secs) = pending {
            if let Some(d) = decoder.as_mut() {
                match d.seek(secs) {
                    Ok(()) => {
                        base_seconds = secs;
                        frames_at_base = output.played_frames() + output.queued_frames();
                    }
                    Err(error) => shared.update(|s| {
                        s.last_error = Some(format!("Could not seek: {error:#}"));
                    }),
                }
            }
        }

        let Some(dec) = decoder.as_mut() else {
            continue;
        };
        let rate = dec.output_format().sample_rate_hz.max(1) as f64;

        match dec.next_block() {
            Ok(Some(block)) => {
                let volume = shared.status.lock().map(|s| s.volume).unwrap_or(1.0);
                let scaled;
                let buf = if (volume - 1.0).abs() > f32::EPSILON {
                    scaled = block
                        .samples
                        .iter()
                        .map(|s| s * volume)
                        .collect::<Vec<f32>>();
                    scaled.as_slice()
                } else {
                    block.samples.as_slice()
                };
                // Blocks until the sink has room, so decoding is paced by the
                // device rather than free-running ahead of it.
                if let Err(error) = output.write(buf) {
                    stopped = true;
                    decoder = None;
                    opened_format = None;
                    output.close();
                    shared.update(|s| {
                        s.state = PlayState::Stopped;
                        s.last_error = Some(format!("Audio output failed: {error:#}"));
                    });
                    continue;
                }
                let pos = audible_position(
                    base_seconds,
                    frames_at_base,
                    output.played_frames(),
                    output.queued_frames(),
                    rate,
                );
                shared.update(|s| {
                    s.position_seconds = pos;
                    s.state = PlayState::Playing;
                });
            }
            Ok(None) => {
                // End of track.
                decoder = None;
                opened_format = None;
                // The original counts a play when a track reaches its end, so
                // the count of the track that just finished moves here.
                shared.update(|s| s.completed_plays = s.completed_plays.saturating_add(1));

                if repeat == RepeatMode::One && !queue.is_empty() {
                    shared.update(|s| s.position_seconds = 0.0);
                    continue;
                }

                let len = order.len();
                let wrap = repeat == RepeatMode::All;
                if len > 0 && (cursor + 1 < len || wrap) {
                    cursor = (cursor + 1) % len;
                    let q = order.get(cursor).copied();
                    shared.update(|s| {
                        s.queue_position = q.map_or(0, |_| cursor);
                        s.position_seconds = 0.0;
                        s.current_track = current_track_id(&queue, &order, cursor);
                        s.current_cdda = current_cdda(&queue, &order, cursor);
                    });
                } else {
                    stopped = true;
                    shared.update(|s| {
                        s.state = PlayState::Stopped;
                        s.position_seconds = 0.0;
                        s.current_cdda = None;
                    });
                }
            }
            Err(error) => {
                shared.update(|s| {
                    s.last_error = Some(format!("Could not decode {}: {error:#}", s.title));
                });
                decoder = None;
                opened_format = None;
                output.close();
                let len = order.len();
                if len > 1 && cursor + 1 < len {
                    cursor += 1;
                    shared.update(|s| {
                        s.current_track = current_track_id(&queue, &order, cursor);
                        s.current_cdda = current_cdda(&queue, &order, cursor);
                    });
                } else {
                    stopped = true;
                    shared.update(|s| {
                        s.state = PlayState::Stopped;
                        s.current_cdda = None;
                    });
                }
            }
        }
    }

    output.close();
}

fn open_queue_item(item: &QueueItem, cdda: Option<&CddaOpener>) -> Result<Box<dyn Decoder>> {
    let Some(track) = &item.cdda else {
        return open_decoder(&item.path);
    };
    let opener = cdda.ok_or_else(|| anyhow!("CD playback is not available in this build"))?;
    let reader = opener(track.drive)?;
    Ok(Box::new(CddaDecoder::new(reader, track.track.clone())?))
}

fn cursor_of(order: &[usize], queue_index: usize) -> usize {
    order.iter().position(|&i| i == queue_index).unwrap_or(0)
}

/// The track the cursor is on, in the order the player is using.
///
/// The order is the playback order, which is not the queue the caller supplied
/// when shuffle is on, so the player is the only place that can answer it.
fn current_track_id(queue: &[QueueItem], order: &[usize], cursor: usize) -> Option<TrackId> {
    order
        .get(cursor)
        .and_then(|&index| queue.get(index))
        .and_then(|item| item.track_id)
}

fn current_cdda(queue: &[QueueItem], order: &[usize], cursor: usize) -> Option<CddaTrack> {
    order
        .get(cursor)
        .and_then(|&index| queue.get(index))
        .and_then(|item| item.cdda.clone())
}

/// Decode a file end to end with no device. Used by tests and tooling.
pub fn decode_fully(path: &std::path::Path) -> Result<(AudioFormat, usize, u64)> {
    let mut d = open_decoder(path)?;
    let fmt = d.output_format();
    let mut frames = 0usize;
    let mut samples = 0u64;
    while let Some(b) = d.next_block()? {
        frames += b.frames;
        samples += b.samples.len() as u64;
    }
    Ok((fmt, frames, samples))
}

#[cfg(all(test, feature = "native-ffmpeg"))]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::{Duration, Instant};

    /// Write a mono 16-bit PCM WAV holding a sine tone, so tests need no fixture.
    fn write_test_wav(path: &Path, seconds: f64, rate: u32) {
        let frames = (seconds * rate as f64) as u32;
        let data_len = frames * 2;
        let mut bytes: Vec<u8> = Vec::with_capacity(44 + data_len as usize);

        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..frames {
            let v = ((i as f64 / rate as f64) * 440.0 * std::f64::consts::TAU).sin();
            bytes.extend_from_slice(&((v * 20_000.0) as i16).to_le_bytes());
        }
        std::fs::write(path, bytes).expect("write wav");
    }

    /// A sink that consumes instantly, so tests run at decode speed.
    struct NullOutput {
        format: Option<AudioFormat>,
        played: u64,
        /// Artificial per-block delay. Without it a track finishes in
        /// milliseconds and transport state is unobservable by polling.
        delay: Duration,
    }
    impl NullOutput {
        fn new() -> Self {
            Self {
                format: None,
                played: 0,
                delay: Duration::ZERO,
            }
        }
        fn paced(delay: Duration) -> Self {
            Self {
                format: None,
                played: 0,
                delay,
            }
        }
    }
    impl AudioOutput for NullOutput {
        fn open(&mut self, format: AudioFormat) -> Result<()> {
            self.format = Some(format);
            Ok(())
        }
        fn write(&mut self, samples: &[f32]) -> Result<usize> {
            if !self.delay.is_zero() {
                std::thread::sleep(self.delay);
            }
            let frames = samples.len() / 2; // test tones are mono -> but we emit interleaved
            self.played += frames as u64;
            Ok(samples.len())
        }
        fn played_frames(&self) -> u64 {
            self.played
        }
        fn close(&mut self) {}
    }

    fn temp_wav(tag: &str, seconds: f64) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("eternal-play-{tag}.wav"));
        write_test_wav(&p, seconds, 44_100);
        p
    }

    fn poll_with(
        p: &Player,
        timeout: Duration,
        mut pred: impl FnMut(&PlayerStatus) -> bool,
    ) -> PlayerStatus {
        let start = Instant::now();
        loop {
            let s = p.status();
            if pred(&s) {
                return s;
            }
            if start.elapsed() > timeout {
                panic!(
                    "timed out after {timeout:?}; state={:?} pos={:.2} title={:?}",
                    s.state, s.position_seconds, s.title
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn item(path: &Path, title: &str) -> QueueItem {
        QueueItem {
            track_id: None,
            title: title.into(),
            artist: "a".into(),
            album: "b".into(),
            path: path.to_path_buf(),
            duration_seconds: Some(0.5),
            cdda: None,
        }
    }

    /// A queue item that carries an identity, the way a library track does.
    fn track_item(path: &Path, title: &str, id: u64) -> QueueItem {
        let mut value = item(path, title);
        value.track_id = Some(TrackId(id));
        value
    }

    struct FakeCd;

    impl crate::cdda::CddaReader for FakeCd {
        fn toc(&self) -> Result<crate::cdda::CdToc> {
            unreachable!("the playback thread does not need a TOC")
        }

        fn read_sectors(&mut self, _: u32, count: u32, out: &mut [u8]) -> Result<usize> {
            assert_eq!(out.len(), count as usize * crate::cdda::RAW_SECTOR_BYTES);
            out.fill(0);
            Ok(count as usize)
        }
    }

    #[test]
    fn a_cdda_queue_plays_without_a_file_or_a_temporary_copy() {
        let track = crate::cdda::CdTrack {
            number: 1,
            audio: true,
            start_lba: 0,
            length_lba: 75,
        };
        let queue = QueueItem {
            track_id: None,
            title: "Disc track".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            path: PathBuf::new(),
            duration_seconds: Some(1.0),
            cdda: Some(CddaTrack {
                drive: 'G',
                track: track.clone(),
            }),
        };
        let opener: Arc<CddaOpener> = Arc::new(|_| Ok(Box::new(FakeCd)));
        let player =
            Player::spawn_with_cdda(NullOutput::paced(Duration::from_millis(1)), Some(opener));
        player.set_queue_at(vec![queue], 0).unwrap();
        player.play();
        let playing = poll_with(&player, Duration::from_secs(5), |s| {
            s.current_cdda
                .as_ref()
                .is_some_and(|track| track.drive == 'G')
                && s.position_seconds > 0.0
        });
        assert_eq!(playing.current_cdda.unwrap().track, track);
        assert_eq!(playing.duration_seconds, Some(1.0));
    }

    #[test]
    fn the_player_reports_the_current_track_and_the_finished_ones() {
        // The original counts a play when a track reaches its end, so a host
        // needs to hear which track is playing and when one has finished.
        let wav = temp_wav("current-track", 0.2);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(5)));
        player
            .set_queue_at(
                vec![
                    track_item(&wav, "first", 11),
                    track_item(&wav, "second", 22),
                ],
                0,
            )
            .unwrap();
        player.play();
        let playing = poll_with(&player, Duration::from_secs(5), |s| {
            s.current_track == Some(TrackId(11)) && s.position_seconds > 0.0
        });
        assert_eq!(playing.current_track, Some(TrackId(11)));
        assert_eq!(
            playing.completed_plays, 0,
            "nothing has finished while the first track is playing"
        );
        let finished = poll_with(&player, Duration::from_secs(10), |s| s.completed_plays > 0);
        assert_eq!(
            finished.completed_plays, 1,
            "the track that reached its end was counted once"
        );
        assert_eq!(
            finished.current_track,
            Some(TrackId(22)),
            "the player moved on to the next track"
        );
    }

    #[test]
    fn selected_start_keeps_previous_rows_and_paused_steps_stay_paused() {
        let wav = temp_wav("queue-start", 10.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(10)));
        player
            .set_queue_at(
                vec![
                    item(&wav, "first"),
                    item(&wav, "second"),
                    item(&wav, "third"),
                ],
                1,
            )
            .unwrap();
        player.play();
        let selected = poll_with(&player, Duration::from_secs(5), |s| {
            s.title == "second" && s.position_seconds > 0.05
        });
        assert_eq!((selected.queue_len, selected.queue_position), (3, 1));
        player.pause();
        poll_with(&player, Duration::from_secs(5), |s| {
            s.state == PlayState::Paused
        });
        player.previous();
        let previous = poll_with(&player, Duration::from_secs(5), |s| s.title == "first");
        assert_eq!(previous.state, PlayState::Paused);
        assert_eq!(previous.position_seconds, 0.0);
        assert_eq!(previous.queue_position, 0);
        player.next();
        let next = poll_with(&player, Duration::from_secs(5), |s| s.title == "second");
        assert_eq!(next.state, PlayState::Paused);
        assert_eq!(next.position_seconds, 0.0);
        player.resume();
        poll_with(&player, Duration::from_secs(5), |s| {
            s.state == PlayState::Playing && s.position_seconds > 0.05
        });
        player.stop();
        poll_with(&player, Duration::from_secs(5), |s| {
            s.state == PlayState::Stopped
        });
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn selected_start_validates_index_and_respects_supplied_track_with_shuffle() {
        let wav = temp_wav("queue-start-shuffle", 10.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(10)));
        player.set_shuffle(true);
        player
            .set_queue_at(
                vec![
                    item(&wav, "first"),
                    item(&wav, "selected"),
                    item(&wav, "third"),
                ],
                1,
            )
            .unwrap();
        assert!(player.set_queue_at(Vec::new(), 0).is_err());
        assert!(player.set_queue_at(vec![item(&wav, "invalid")], 1).is_err());
        player.play();
        let status = poll_with(&player, Duration::from_secs(5), |s| s.title == "selected");
        assert_eq!(status.queue_len, 3);
        assert!(status.shuffle);
        player.stop();
        poll_with(&player, Duration::from_secs(5), |s| {
            s.state == PlayState::Stopped
        });
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn queue_next_inserts_immediately_after_the_current_track() {
        let wav = temp_wav("queue-next", 3.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(20)));
        player
            .set_queue_at(
                vec![track_item(&wav, "first", 11), track_item(&wav, "third", 33)],
                0,
            )
            .unwrap();
        player.play();
        poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(11))
        });
        player.queue_next(vec![track_item(&wav, "second", 22)]);
        player.next();
        poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(22)) && s.queue_len == 3
        });
        player.next();
        let third = poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(33))
        });
        assert_eq!(third.queue_position, 2);
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn queue_append_adds_to_the_end() {
        let wav = temp_wav("queue-append", 3.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(20)));
        player
            .set_queue_at(vec![track_item(&wav, "first", 11)], 0)
            .unwrap();
        player.play();
        poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(11))
        });
        player.queue_append(vec![track_item(&wav, "second", 22)]);
        player.next();
        let second = poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(22))
        });
        assert_eq!(second.queue_len, 2);
        assert_eq!(second.queue_position, 1);
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn queue_append_starts_an_empty_player() {
        let wav = temp_wav("queue-empty", 3.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(20)));
        player.queue_append(vec![track_item(&wav, "first", 11)]);
        let first = poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(11))
        });
        assert_eq!(first.state, PlayState::Playing);
        assert_eq!(first.queue_len, 1);
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn unreadable_queue_stops_and_can_recover() {
        let directory =
            std::env::temp_dir().join(format!("eternal-unreadable-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let missing = directory.join("missing.mp3");
        let player = Player::spawn(NullOutput::new());
        player.set_repeat(RepeatMode::All);
        player.set_queue(vec![
            item(&missing, "missing one"),
            item(&missing, "missing two"),
        ]);
        player.play();
        let stopped = poll_with(&player, Duration::from_secs(5), |s| {
            s.state == PlayState::Stopped && s.last_error.is_some()
        });
        assert!(stopped.last_error.unwrap().contains("missing two"));
        assert_eq!(stopped.queue_position, 1);
        let generation = player.generation();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            player.generation(),
            generation,
            "failed queue must stay idle"
        );

        let wav = temp_wav("error-recovery", 0.1);
        player.set_repeat(RepeatMode::Off);
        player.set_queue(vec![item(&wav, "recovered")]);
        player.play();
        let recovered = poll_with(&player, Duration::from_secs(5), |s| {
            s.state == PlayState::Stopped && s.title == "recovered"
        });
        assert!(recovered.last_error.is_none());
        let _ = std::fs::remove_file(wav);
        let _ = std::fs::remove_dir(directory);
    }

    #[test]
    fn unreadable_entry_still_skips_to_playable_track() {
        let wav = temp_wav("skip-unreadable", 0.1);
        let player = Player::spawn(NullOutput::new());
        player.set_queue(vec![
            item(&wav.with_extension("absent"), "missing"),
            item(&wav, "good"),
        ]);
        player.play();
        let status = poll_with(&player, Duration::from_secs(5), |s| {
            s.state == PlayState::Stopped && s.title == "good"
        });
        assert_eq!(status.queue_position, 1);
        assert!(status.last_error.unwrap().contains("missing"));
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn advancing_past_a_playing_track_reports_the_track_and_how_far_it_had_played() {
        // The original counts an advance past a track as a skip only inside the
        // track's first seconds, so a host has to hear which track was left and
        // how far it had played. The player is the only place that knows both at
        // the moment the transport moves.
        let wav = temp_wav("left-early", 3.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(20)));
        player
            .set_queue_at(
                vec![
                    track_item(&wav, "first", 11),
                    track_item(&wav, "second", 22),
                ],
                0,
            )
            .unwrap();
        player.play();
        let playing = poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(11)) && s.position_seconds > 0.2
        });
        assert_eq!(
            playing.left_early, 0,
            "nothing has been left while the track plays"
        );
        player.next();
        let after = poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(22)) && s.left_early == 1
        });
        let left = after.last_left_early.expect("the leave is reported");
        assert_eq!(left.track, TrackId(11), "the track that was left");
        assert!(
            left.at_seconds > 0.2,
            "the leave carries the position it had reached: {left:?}"
        );
        assert_eq!(
            after.completed_plays, 0,
            "an advance past a track is not a completed play"
        );
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn a_replacing_queue_reports_the_track_it_interrupts() {
        // Starting another track is an advance too: the original counted it as
        // a skip of the track that was replaced.
        let wav = temp_wav("replaced", 3.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(20)));
        player
            .set_queue_at(vec![track_item(&wav, "first", 11)], 0)
            .unwrap();
        player.play();
        poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(11)) && s.position_seconds > 0.2
        });
        player
            .set_queue_at(vec![track_item(&wav, "other", 33)], 0)
            .unwrap();
        let after = poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(33)) && s.left_early == 1
        });
        assert_eq!(
            after.last_left_early.map(|left| left.track),
            Some(TrackId(11)),
            "the replaced track is the one that was left"
        );
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn a_queue_that_restarts_the_playing_track_reports_no_leave() {
        // Replacing the queue with one that starts the track already playing
        // restarts that track; no track is advanced past, so there is nothing
        // for the host to record as a skip.
        let wav = temp_wav("same-track-requeue", 3.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(20)));
        player
            .set_queue_at(vec![track_item(&wav, "first", 11)], 0)
            .unwrap();
        player.play();
        poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(11)) && s.position_seconds > 0.2
        });
        player
            .set_queue_at(vec![track_item(&wav, "first", 11)], 0)
            .unwrap();
        player.play();
        // The position restarts, which is the observable sign that the queue
        // arrived and the track began again.
        let restarted = poll_with(&player, Duration::from_secs(10), |s| {
            s.current_track == Some(TrackId(11)) && s.position_seconds < 0.2
        });
        assert_eq!(
            restarted.left_early, 0,
            "restarting the same track leaves nothing behind"
        );
        assert_eq!(restarted.last_left_early, None);
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn a_track_that_reaches_its_end_is_not_left_early() {
        // Reaching the end is a completed play, not a skip, so the two reports
        // never describe the same track movement.
        let wav = temp_wav("ended-not-left", 0.3);
        let player = Player::spawn(NullOutput::new());
        player.set_queue(vec![track_item(&wav, "only", 11)]);
        player.play();
        let s = poll_with(&player, Duration::from_secs(10), |s| {
            s.state == PlayState::Stopped && s.completed_plays == 1
        });
        assert_eq!(s.left_early, 0, "the end is a play, not a skip");
        assert_eq!(s.last_left_early, None);
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn advancing_while_stopped_reports_no_leave() {
        // A stopped player is not on a track, so moving the selection writes
        // nothing: the original would have had no track to skip.
        let wav = temp_wav("stopped-advance", 1.0);
        let player = Player::spawn(NullOutput::new());
        player.set_queue(vec![
            track_item(&wav, "one", 11),
            track_item(&wav, "two", 22),
        ]);
        poll_with(&player, Duration::from_secs(5), |s| {
            s.queue_len == 2 && s.state == PlayState::Stopped
        });
        player.next();
        let s = poll_with(&player, Duration::from_secs(5), |s| s.queue_position == 1);
        assert_eq!(s.left_early, 0, "a stopped player has no track to leave");
        let _ = std::fs::remove_file(wav);
    }

    struct FailingOutput {
        fail_open: bool,
    }
    impl AudioOutput for FailingOutput {
        fn open(&mut self, _: AudioFormat) -> Result<()> {
            anyhow::ensure!(!self.fail_open, "test device unavailable");
            Ok(())
        }
        fn write(&mut self, _: &[f32]) -> Result<usize> {
            anyhow::bail!("test device disconnected")
        }
        fn played_frames(&self) -> u64 {
            0
        }
        fn close(&mut self) {}
    }

    #[test]
    fn output_failures_publish_stopped_state_and_error() {
        let wav = temp_wav("output-failure", 0.1);
        for fail_open in [true, false] {
            let player = Player::spawn(FailingOutput { fail_open });
            player.set_queue(vec![item(&wav, "tone")]);
            player.play();
            let status = poll_with(&player, Duration::from_secs(5), |s| {
                s.state == PlayState::Stopped && s.last_error.is_some()
            });
            assert!(status.last_error.unwrap().contains(if fail_open {
                "test device unavailable"
            } else {
                "test device disconnected"
            }));
            player.stop();
            poll_with(&player, Duration::from_secs(5), |s| s.last_error.is_none());
        }
        let _ = std::fs::remove_file(wav);
    }

    #[test]
    fn plays_a_single_track_to_completion() {
        let wav = temp_wav("single", 0.5);
        let player = Player::spawn(NullOutput::new());
        player.set_queue(vec![item(&wav, "one")]);

        // The queue lands before playback; the initial state is Stopped, so wait
        // for the queue to arrive before waiting for it to finish again.
        poll_with(&player, Duration::from_secs(5), |s| s.queue_len == 1);
        player.play();
        // `title` is set when the decoder opens and retained afterwards, so this
        // cannot be satisfied by the initial Stopped state.
        let s = poll_with(&player, Duration::from_secs(10), |s| {
            s.state == PlayState::Stopped && s.title == "one"
        });
        assert_eq!(s.queue_len, 1);
        assert_eq!(s.title, "one");
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn advances_through_the_queue() {
        let a = temp_wav("qa", 0.4);
        let b = temp_wav("qb", 0.4);
        let player = Player::spawn(NullOutput::new());
        player.set_queue(vec![item(&a, "a"), item(&b, "b")]);
        poll_with(&player, Duration::from_secs(5), |s| s.queue_len == 2);
        player.play();

        let s = poll_with(&player, Duration::from_secs(10), |s| {
            s.state == PlayState::Stopped && s.title == "b"
        });
        assert_eq!(s.queue_len, 2);
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
    }

    #[test]
    fn pause_holds_position() {
        // A paced sink and a long track, so "playing" is a state the test can
        // actually observe rather than a state the track flies through.
        let wav = temp_wav("pause", 10.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(10)));
        player.set_queue(vec![item(&wav, "t")]);
        poll_with(&player, Duration::from_secs(5), |s| s.queue_len == 1);
        player.play();

        poll_with(&player, Duration::from_secs(5), |s| {
            s.position_seconds > 0.05
        });
        player.pause();
        let paused = poll_with(&player, Duration::from_secs(5), |s| {
            s.state == PlayState::Paused
        });
        let held = paused.position_seconds;
        std::thread::sleep(Duration::from_millis(250));
        let after = player.status();
        assert_eq!(after.state, PlayState::Paused);
        // One block may already be in flight; nothing beyond that.
        assert!(
            (after.position_seconds - held).abs() < 0.25,
            "position moved while paused: {held} -> {}",
            after.position_seconds
        );
        player.stop();
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn volume_is_clamped() {
        let player = Player::spawn(NullOutput::new());
        player.set_volume(5.0);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(player.status().volume, 1.0);
        player.set_volume(-2.0);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(player.status().volume, 0.0);
    }

    #[test]
    fn shuffle_order_is_a_permutation() {
        let o = shuffle_order(8, 21);
        assert_eq!(o.len(), 8);
        let mut sorted = o.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..8).collect::<Vec<_>>());
        // Deterministic for a fixed seed.
        assert_eq!(o, shuffle_order(8, 21));
        // And different for a different seed.
        assert_ne!(o, shuffle_order(8, 22));
    }

    #[test]
    fn seek_moves_the_playhead() {
        // Driven through the decoder rather than the player: `NullOutput`
        // consumes instantly, so a multi-second track finishes in milliseconds
        // and polling for an intermediate position would be a race.
        let wav = temp_wav("dseek", 3.0);
        let mut d = open_decoder(&wav).expect("open");
        for _ in 0..5 {
            assert!(d.next_block().expect("pre-seek block").is_some());
        }
        d.seek(2.0).expect("seek");
        let block = d
            .next_block()
            .expect("post-seek")
            .expect("block after seek");
        assert!(
            block.pts_seconds >= 1.9 && block.pts_seconds < 2.6,
            "expected pts near 2.0, got {}",
            block.pts_seconds
        );
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn seek_beyond_end_is_rejected_or_lands_at_end() {
        let wav = temp_wav("dseek2", 1.0);
        let mut d = open_decoder(&wav).expect("open");
        // A seek past the end may fail or return nothing; it must not hang or
        // panic, and the player must be able to treat it as end-of-stream.
        let _ = d.seek(999.0);
        let mut guard = 0;
        while let Ok(Some(_)) = d.next_block() {
            guard += 1;
            if guard > 10_000 {
                panic!("decoder did not terminate after overshooting seek");
            }
        }
        let _ = std::fs::remove_file(&wav);
    }
    #[test]
    fn artwork_edit_releases_the_file_without_recording_a_skip_or_play() {
        let wav = temp_wav("file-edit-hold", 5.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(20)));
        player
            .set_queue_at(vec![track_item(&wav, "editable", 77)], 0)
            .unwrap();
        player.play();
        poll_with(&player, Duration::from_secs(2), |status| {
            status.position_seconds > 0.02
        });
        player.pause();
        poll_with(&player, Duration::from_secs(2), |status| {
            status.state == PlayState::Paused
        });
        let before = player.status();
        let moved = wav.with_extension("moved.wav");
        player
            .with_file_released(&wav, || {
                std::fs::rename(&wav, &moved)?;
                std::fs::rename(&moved, &wav)?;
                Ok(())
            })
            .unwrap();
        std::thread::sleep(Duration::from_millis(40));
        let after = player.status();
        assert_eq!(after.state, PlayState::Paused);
        assert_eq!(after.current_track, before.current_track);
        assert_eq!(after.completed_plays, before.completed_plays);
        assert_eq!(after.left_early, before.left_early);
        assert_eq!(after.position_seconds, before.position_seconds);
        player.resume();
        poll_with(&player, Duration::from_secs(2), |status| {
            status.position_seconds > before.position_seconds
        });
        player.stop();
        drop(player);
    }
    #[test]
    fn failed_file_edit_restores_active_playback() {
        let wav = temp_wav("file-edit-failure", 5.0);
        let player = Player::spawn(NullOutput::paced(Duration::from_millis(20)));
        player
            .set_queue_at(vec![track_item(&wav, "editable", 78)], 0)
            .unwrap();
        player.play();
        poll_with(&player, Duration::from_secs(2), |status| {
            status.position_seconds > 0.02
        });
        let before = player.status();
        let result: Result<()> =
            player.with_file_released(&wav, || anyhow::bail!("simulated save failure"));
        assert!(result.is_err());
        poll_with(&player, Duration::from_secs(2), |status| {
            status.state == PlayState::Playing && status.position_seconds > before.position_seconds
        });
        let after = player.status();
        assert_eq!(after.current_track, before.current_track);
        assert_eq!(after.completed_plays, before.completed_plays);
        assert_eq!(after.left_early, before.left_early);
        player.stop();
    }
}
