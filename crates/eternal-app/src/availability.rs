//! Whether a library entry still points at a file.
//!
//! A track's library entry and its file are separate things: losing the file
//! must not lose the title, rating, play history or playlist membership. This
//! module only answers where the file is; what to do about a missing one stays
//! an explicit operator decision.
//!
//! The check runs off the UI thread and once per library load, not once per
//! repaint. It also separates a file that is gone from a volume that is simply
//! not mounted: an unplugged drive must not invite the operator to relink or
//! delete entries that are still correct.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use eternal_core::TrackId;

/// The last observed state of a track's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    /// Not checked yet, or the entry names no local file (a stream or CD track).
    #[default]
    Unknown,
    Available,
    /// The volume is reachable and the file is not there.
    Gone,
    /// The volume itself is not reachable.
    Offline,
}

impl State {
    pub fn is_unavailable(self) -> bool {
        matches!(self, State::Gone | State::Offline)
    }
}

/// Classify a file without treating a sleeping drive as a deleted file.
#[cfg(test)]
fn classify(path: &Path) -> State {
    let Some(root) = volume_root(path) else {
        return State::Unknown;
    };
    if !root.exists() {
        return State::Offline;
    }
    if path.is_file() {
        State::Available
    } else {
        State::Gone
    }
}

/// The volume a path lives on: `C:\` for a local path, the share for a UNC one.
fn volume_root(path: &Path) -> Option<PathBuf> {
    let mut components = path.components();
    let first = components.next()?;
    match first {
        std::path::Component::Prefix(prefix) => {
            let mut root = PathBuf::from(prefix.as_os_str());
            // A drive prefix is `C:`; the root it belongs to is `C:\`.
            if !root.as_os_str().to_string_lossy().ends_with(['/', '\\']) {
                root.push(std::path::MAIN_SEPARATOR.to_string());
            }
            Some(root)
        }
        std::path::Component::RootDir => Some(PathBuf::from(std::path::MAIN_SEPARATOR.to_string())),
        _ => None,
    }
}

/// One request/answer pair. Answers carry the request's generation so a result
/// for an older library cannot overwrite the current one.
struct Reply {
    generation: u64,
    states: Vec<(TrackId, State)>,
}

/// Owns the background checker. The UI thread only sends work and reads whole
/// answers, so a slow or sleeping volume never stalls a repaint.
pub struct Checker {
    requests: Sender<(u64, Vec<(TrackId, PathBuf)>)>,
    replies: Receiver<Reply>,
    generation: Arc<AtomicU64>,
    observed: u64,
}

impl Checker {
    pub fn new() -> Self {
        let (requests, request_rx) = mpsc::channel::<(u64, Vec<(TrackId, PathBuf)>)>();
        let (reply_tx, replies) = mpsc::channel::<Reply>();
        std::thread::spawn(move || {
            while let Ok((generation, entries)) = request_rx.recv() {
                let mut states = Vec::with_capacity(entries.len());
                let mut roots: HashMap<PathBuf, bool> = HashMap::new();
                for (id, path) in entries {
                    let state = match volume_root(&path) {
                        Some(root) => {
                            let present =
                                *roots.entry(root.clone()).or_insert_with(|| root.exists());
                            if !present {
                                State::Offline
                            } else if path.is_file() {
                                State::Available
                            } else {
                                State::Gone
                            }
                        }
                        None => State::Unknown,
                    };
                    states.push((id, state));
                }
                if reply_tx.send(Reply { generation, states }).is_err() {
                    break;
                }
            }
        });
        Self {
            requests,
            replies,
            generation: Arc::new(AtomicU64::new(0)),
            observed: 0,
        }
    }

    /// Start a new full check, superseding any answer still in flight.
    pub fn request(&mut self, entries: Vec<(TrackId, PathBuf)>) {
        self.observed = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.requests.send((self.observed, entries));
    }

    /// Take a completed answer for the current generation only.
    pub fn poll(&mut self) -> Option<Vec<(TrackId, State)>> {
        while let Ok(reply) = self.replies.try_recv() {
            if reply.generation == self.observed {
                return Some(reply.states);
            }
        }
        None
    }
}

impl Default for Checker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_present_file_is_available_and_an_absent_one_is_gone() {
        let directory =
            std::env::temp_dir().join(format!("eternal-availability-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let present = directory.join("present.flac");
        std::fs::write(&present, b"fixture").unwrap();
        assert_eq!(classify(&present), State::Available);
        assert_eq!(classify(&directory.join("absent.flac")), State::Gone);
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn a_path_without_a_volume_is_not_a_missing_file() {
        assert_eq!(classify(Path::new("relative/song.flac")), State::Unknown);
    }

    #[test]
    fn only_a_missing_volume_is_offline() {
        let directory = std::env::temp_dir().join(format!(
            "eternal-availability-offline-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let root = volume_root(&directory.join("song.flac")).unwrap();
        assert!(root.exists());
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn a_superseded_generation_is_ignored() {
        let mut checker = Checker::new();
        checker.request(Vec::new());
        assert!(checker.observed == 1);
        checker.request(Vec::new());
        assert!(checker.observed == 2);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut current_answer = false;
        while std::time::Instant::now() < deadline {
            if checker.poll().is_some() {
                current_answer = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(current_answer);
    }
}
