//! The Get Info artwork editor's working copy of a track's pictures.
//!
//! Edits live here until **OK**, so Cancel and Escape discard them without the
//! file ever being touched. Nothing is written until `commit`, which is the one
//! call that changes anything on disk.
//!
//! The list is the whole truth about the track's artwork: an entry is either a
//! picture the file already carries, named by its stream, or a picture the
//! operator chose. Reading the file back is deliberately *not* part of drawing
//! the panel - the two only meet at commit - so a cancel cannot half-apply.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{atomic::AtomicBool, Arc};

use anyhow::{Context, Result};
use eternal_core::artwork::ArtworkEditor;
use eternal_core::artwork_compare::{compare, Assessment, Fingerprint};

/// One picture as the editor holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A picture the file already carries, by its stream index.
    Existing { stream: u64 },
    /// A picture the operator chose or pasted, by path.
    Chosen { path: PathBuf },
}

/// A picture ready to be drawn.
pub struct Item {
    pub path: PathBuf,
    pub caption: String,
}

/// Authorization is bound to one editor session and one exact pending list.
#[derive(Clone)]
pub struct Confirmation {
    directory: PathBuf,
    entries: Vec<Entry>,
}

struct ScratchDirectory(PathBuf);
impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone)]
pub struct Session {
    _scratch_owner: Arc<ScratchDirectory>,
    editor: ArtworkEditor,
    source: PathBuf,
    directory: PathBuf,
    entries: Vec<Entry>,
    initial: Vec<Entry>,
    fingerprints: HashMap<PathBuf, Fingerprint>,
    assessment_note: String,
    source_stamp: (u64, Option<std::time::SystemTime>),
    automatic_replacement: bool,
}

impl Session {
    /// Open the editor on a file. Reads the file's picture inventory; writes
    /// nothing.
    #[cfg(test)]
    pub fn open(source: &Path) -> Result<Self> {
        Self::open_cancellable(source, None)
    }
    pub fn open_cancellable(source: &Path, cancel: Option<Arc<AtomicBool>>) -> Result<Self> {
        let mut editor = ArtworkEditor::discover()?;
        editor.set_cancellation(cancel);
        let directory = scratch_directory();
        std::fs::create_dir_all(&directory)
            .with_context(|| format!("creating {}", directory.display()))?;
        let scratch_owner = Arc::new(ScratchDirectory(directory.clone()));
        let metadata = source
            .metadata()
            .context("Reading the artwork source identity")?;
        let source_stamp = (metadata.len(), metadata.modified().ok());
        let entries: Vec<Entry> = editor
            .pictures(source)?
            .into_iter()
            .map(|picture| Entry::Existing {
                stream: picture.stream,
            })
            .collect();
        Ok(Self {
            _scratch_owner: scratch_owner,
            editor,
            source: source.to_path_buf(),
            directory,
            initial: entries.clone(),
            entries,
            fingerprints: HashMap::new(),
            assessment_note: String::new(),
            source_stamp,
            automatic_replacement: false,
        })
    }

    pub fn set_cancellation(&mut self, cancel: Option<Arc<AtomicBool>>) {
        self.editor.set_cancellation(cancel);
    }
    pub fn check_cancelled(&self) -> Result<()> {
        self.editor.check_cancelled()
    }

    /// The directory this session owns, where a pasted picture is written.
    pub fn scratch(&self) -> PathBuf {
        self.directory.clone()
    }

    /// Add pictures.
    ///
    /// A newly added picture goes **first**. That is not a preference: the
    /// controlled audit of the original found that adding one put it before
    /// the pictures already there, both in the panel and in the file's own
    /// frame order, contradicting the older design draft's append rule.
    pub fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.assessment_note.clear();
        let existing = self
            .editor
            .extract(&self.source, &self.directory)
            .unwrap_or_default();
        for path in paths {
            if self.editor.cancelled() {
                break;
            }
            let snapshot = unique_paste_directory(&self.directory).and_then(|directory| {
                let destination = directory
                    .join("incoming")
                    .with_extension(path.extension().unwrap_or_default());
                std::fs::copy(&path, &destination).context("Keeping an immutable artwork copy")?;
                Ok(destination)
            });
            let path = match snapshot {
                Ok(path) => path,
                Err(error) => {
                    self.assessment_note = format!("Artwork was not added: {error:#}");
                    continue;
                }
            };
            let incoming = self.editor.fingerprint(&path);
            let mut duplicate = false;
            let mut higher_resolution = false;
            let mut uncertain = incoming.is_err();
            let mut similar = false;
            let mut improved_slot = None;
            if let Ok(incoming) = incoming {
                for (slot, entry) in self.entries.iter().enumerate() {
                    if self.editor.cancelled() {
                        break;
                    }
                    let carried = match entry {
                        Entry::Chosen { path } => Some(path.clone()),
                        Entry::Existing { stream } => existing
                            .iter()
                            .find(|p| p.stream == *stream)
                            .map(|p| p.path.clone()),
                    };
                    let Some(carried) = carried else {
                        uncertain = true;
                        continue;
                    };
                    if !self.fingerprints.contains_key(&carried) {
                        if let Ok(fingerprint) = self.editor.fingerprint(&carried) {
                            self.fingerprints.insert(carried.clone(), fingerprint);
                        }
                    }
                    if let Some(fingerprint) = self.fingerprints.get(&carried) {
                        match compare(fingerprint, &incoming) {
                            Assessment::ExactDuplicate => {
                                duplicate = true;
                                break;
                            }
                            Assessment::Similar {
                                incoming_more_pixels,
                                ..
                            } => {
                                similar = true;
                                higher_resolution |= incoming_more_pixels;
                                if incoming_more_pixels
                                    && self
                                        .editor
                                        .is_detail_upgrade(&carried, &path, fingerprint, &incoming)
                                        .unwrap_or(false)
                                {
                                    improved_slot.get_or_insert(slot);
                                }
                            }
                            Assessment::Different => {}
                        }
                    } else {
                        uncertain = true;
                    }
                }
            }
            if duplicate {
                self.assessment_note =
                    "Exact duplicate artwork ignored; the existing image was kept.".into();
                continue;
            }
            if let Some(slot) = improved_slot.filter(|_| !uncertain) {
                self.entries[slot] = Entry::Chosen { path };
                self.automatic_replacement = true;
                self.assessment_note = "Matching artwork upgraded with higher resolution and additional detail; its primary/secondary position was preserved. Press OK to save.".into();
                continue;
            }
            // Similarity and resolution alone do not establish a fidelity gain.
            // Keep the current image, rather than creating a review pile or
            // replacing it on a heuristic. Explicit Replace remains available.
            if similar {
                self.assessment_note = if higher_resolution {
                    "Similar artwork skipped: higher resolution alone does not confirm better quality. The existing image was kept."
                } else {
                    "Similar artwork skipped; the existing image was kept."
                }.into();
                continue;
            }
            if uncertain && !self.entries.is_empty() {
                self.assessment_note = "Artwork was not added because duplicate detection could not verify it. Existing artwork was kept; use Replace to choose explicitly.".into();
                continue;
            }
            self.entries.insert(0, Entry::Chosen { path });
        }
    }

    pub fn assessment_note(&self) -> &str {
        &self.assessment_note
    }

    pub fn is_dirty(&self) -> bool {
        self.entries != self.initial
    }

    /// Count embedded originals absent from the pending list. Adding a new
    /// image or removing an unsaved addition is not a destructive source edit.
    pub fn destructive_count(&self) -> usize {
        self.initial
            .iter()
            .filter(|entry| !self.entries.contains(entry))
            .count()
    }

    pub fn confirmation(&self) -> Confirmation {
        Confirmation {
            directory: self.directory.clone(),
            entries: self.entries.clone(),
        }
    }

    pub fn matches_confirmation(&self, confirmation: &Confirmation) -> bool {
        self.directory == confirmation.directory && self.entries == confirmation.entries
    }

    /// The caller must bind this source to the currently displayed track.
    pub fn source(&self) -> &Path {
        &self.source
    }

    /// Replace the picture at `index`, leaving the others where they are.
    pub fn replace(&mut self, index: usize, path: PathBuf) {
        self.assessment_note.clear();
        if index >= self.entries.len() {
            return;
        }
        match unique_paste_directory(&self.directory).and_then(|directory| {
            let destination = directory
                .join("replacement")
                .with_extension(path.extension().unwrap_or_default());
            std::fs::copy(&path, &destination)
                .context("Keeping an immutable artwork replacement")?;
            Ok(destination)
        }) {
            Ok(path) => self.entries[index] = Entry::Chosen { path },
            Err(error) => self.assessment_note = format!("Artwork was not replaced: {error:#}"),
        }
    }

    /// Remove the picture at `index`. Nothing on disk is deleted: the entry is
    /// a reference to a picture inside the music file, not a file of its own.
    pub fn remove(&mut self, index: usize) {
        self.assessment_note.clear();
        if index < self.entries.len() {
            self.entries.remove(index);
        }
    }

    /// Where each entry can be drawn from, and what it is.
    pub fn items(&self) -> Result<Vec<Item>> {
        let carried: HashMap<u64, String> = self
            .editor
            .pictures(&self.source)?
            .into_iter()
            .map(|picture| (picture.stream, picture.caption()))
            .collect();
        let extracted: HashMap<u64, PathBuf> = self
            .editor
            .extract(&self.source, &self.directory)?
            .into_iter()
            .map(|picture| (picture.stream, picture.path))
            .collect();
        // Every snapshot owns fresh preview paths: cancelled work must never
        // overwrite an image still displayed by the accepted session.
        let previews = unique_paste_directory(&self.directory)?;
        let mut items = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            self.editor.check_cancelled()?;
            match entry {
                Entry::Existing { stream } => {
                    if let Some(path) = extracted.get(stream) {
                        items.push(Item {
                            path: {
                                let preview = previews.join(format!("existing-{stream}.png"));
                                if self.editor.preview(path, &preview).unwrap_or(false) {
                                    preview
                                } else {
                                    PathBuf::new()
                                }
                            },
                            caption: carried.get(stream).cloned().unwrap_or_default(),
                        });
                    }
                }
                Entry::Chosen { path } => {
                    // A chosen picture can be any size, so the panel draws a
                    // capped copy while the original is what gets written.
                    let preview = previews.join(format!("chosen-{index}.png"));
                    let drawn = self.editor.preview(path, &preview).unwrap_or(false);
                    items.push(Item {
                        path: if drawn { preview } else { PathBuf::new() },
                        caption: self
                            .editor
                            .describe(path)
                            .map(|picture| picture.caption())
                            .unwrap_or_default(),
                    });
                }
            }
        }
        Ok(items)
    }

    /// Write the list into the file, and say how many pictures it now carries.
    /// The only call here that touches disk.
    pub fn commit_for(&self, displayed_source: &Path) -> Result<usize> {
        anyhow::ensure!(
            self.source == displayed_source,
            "The artwork editor does not belong to the displayed song"
        );
        self.commit()
    }

    pub fn commit(&self) -> Result<usize> {
        if !self.is_dirty() {
            return Ok(self.entries.len());
        }
        let metadata = self
            .source
            .metadata()
            .context("Checking the song before saving artwork")?;
        anyhow::ensure!((metadata.len(), metadata.modified().ok()) == self.source_stamp,
            "The song changed while Get Info was open. Cancel and reopen it before editing artwork.");
        let carried = self.editor.extract(&self.source, &self.directory)?;
        if self.automatic_replacement {
            // Keep byte-for-byte recovery copies before an automatic upgrade
            // can remove an original from the embedded list.
            let backups = crate::state::config_root()
                .context("Artwork recovery folder unavailable")?
                .join("Eternal")
                .join("artwork-recovery");
            std::fs::create_dir_all(&backups)?;
            let backup = unique_paste_directory(&backups)?;
            for picture in &carried {
                let name = picture
                    .path
                    .file_name()
                    .context("Artwork recovery filename unavailable")?;
                std::fs::copy(&picture.path, backup.join(name))
                    .context("Preserving artwork before automatic replacement")?;
            }
            let manifest = serde_json::json!({ "source": self.source, "reason": "automatic detail upgrade", "pictures": carried.iter().filter_map(|picture| picture.path.file_name().map(|name| name.to_string_lossy().into_owned())).collect::<Vec<_>>() });
            std::fs::write(
                backup.join("recovery.json"),
                serde_json::to_vec_pretty(&manifest)?,
            )
            .context("Recording artwork recovery information")?;
        }
        let mut pictures = Vec::new();
        for entry in &self.entries {
            match entry {
                Entry::Existing { stream } => {
                    let found = carried
                        .iter()
                        .find(|picture| picture.stream == *stream)
                        .context("a picture the file already carried could not be read back")?;
                    pictures.push(found.path.clone());
                }
                Entry::Chosen { path } => pictures.push(path.clone()),
            }
        }
        self.editor.set(&self.source, &pictures)?;
        Ok(pictures.len())
    }
}

/// Copy the original primary image, never the lossy display-cache preview.
pub fn copy_primary(source: &Path) -> Result<bool> {
    let directory = scratch_directory();
    std::fs::create_dir(&directory)?;
    let result = (|| {
        let pictures = ArtworkEditor::discover()?.extract(source, &directory)?;
        match pictures.first() {
            Some(picture) => {
                eternal_windows::clipboard::set_image(&picture.path)?;
                Ok(true)
            }
            None => Ok(false),
        }
    })();
    let _ = std::fs::remove_dir_all(&directory);
    result
}

/// Read a picture off the clipboard and write it out as a PNG.
///
/// Windows hands over a device-independent bitmap, which is a BMP file without
/// its fourteen-byte header. The header is rebuilt here and FFmpeg, which the
/// rest of the application already uses for pictures, does the decoding - the
/// same shape `clipboard::set_image` uses in reverse.
pub fn paste_dib_into(directory: &Path, dib: &[u8], cancel: Arc<AtomicBool>) -> Result<PathBuf> {
    if dib.len() < 40 {
        anyhow::bail!("the clipboard picture is not a bitmap");
    }
    let header = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
    let depth = u16::from_le_bytes([dib[14], dib[15]]);
    let colours = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]) as usize;
    let palette = if depth <= 8 {
        colours.max(1usize << depth)
    } else {
        colours
    } * 4;
    let offset = 14 + header + palette;
    let total = 14 + dib.len();

    let mut bmp = Vec::with_capacity(total);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(total as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&(offset as u32).to_le_bytes());
    bmp.extend_from_slice(dib);

    std::fs::create_dir_all(directory).ok();
    let paste_directory = unique_paste_directory(directory)?;
    let source = paste_directory.join("clipboard.bmp");
    std::fs::write(&source, &bmp).context("writing the clipboard picture")?;

    let png = paste_directory.join("clipboard.png");
    let mut editor = ArtworkEditor::discover()?;
    editor.set_cancellation(Some(cancel));
    // Converted, not previewed: what gets written into the track must be the
    // picture the operator copied, not a copy of it scaled for a panel.
    if !editor.convert(&source, &png)? {
        anyhow::bail!("the clipboard picture could not be decoded");
    }
    let _ = std::fs::remove_file(&source);
    Ok(png)
}

fn scratch_directory() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "eternal-artwork-edit-{}-{stamp}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Each paste owns a different directory: later clipboard writes cannot change
/// an earlier entry's bytes. create_dir reserves the name, even across retries.
fn unique_paste_directory(parent: &Path) -> Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let path = parent.join(format!("paste-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).context("Creating an immutable clipboard picture location"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_commit_does_not_open_or_rewrite_the_music_file() {
        let directory = scratch_directory();
        std::fs::create_dir_all(&directory).unwrap();
        let source = directory.join("untouched.flac");
        std::fs::write(&source, b"untouched").unwrap();
        let session = Session {
            _scratch_owner: Arc::new(ScratchDirectory(directory.clone())),
            editor: ArtworkEditor::with_paths("missing-ffmpeg".into(), "missing-ffprobe".into()),
            source: source.clone(),
            directory,
            entries: Vec::new(),
            initial: Vec::new(),
            fingerprints: HashMap::new(),
            assessment_note: String::new(),
            source_stamp: (9, None),
            automatic_replacement: false,
        };
        assert!(session
            .commit_for(Path::new("a-different-song.flac"))
            .is_err());
        assert!(!session.is_dirty());
        assert_eq!(session.commit().unwrap(), 0);
        assert_eq!(std::fs::read(source).unwrap(), b"untouched");
    }
    #[test]
    fn destructive_confirmation_tracks_originals_and_exact_pending_state() {
        let directory = scratch_directory();
        std::fs::create_dir(&directory).unwrap();
        let original = Entry::Existing { stream: 1 };
        let mut session = Session {
            _scratch_owner: Arc::new(ScratchDirectory(directory.clone())),
            editor: ArtworkEditor::with_paths("missing-ffmpeg".into(), "missing-ffprobe".into()),
            source: directory.join("unused.flac"),
            directory,
            entries: vec![original.clone()],
            initial: vec![original.clone()],
            fingerprints: HashMap::new(),
            assessment_note: String::new(),
            source_stamp: (0, None),
            automatic_replacement: false,
        };
        assert_eq!(session.destructive_count(), 0);
        session.entries.insert(
            0,
            Entry::Chosen {
                path: "addition.png".into(),
            },
        );
        assert_eq!(session.destructive_count(), 0);
        session.entries.remove(0);
        assert_eq!(session.destructive_count(), 0);
        session.entries.clear();
        assert_eq!(session.destructive_count(), 1);
        let confirmed = session.confirmation();
        assert!(session.matches_confirmation(&confirmed));
        session.entries.push(Entry::Chosen {
            path: "replacement.png".into(),
        });
        assert_eq!(session.destructive_count(), 1);
        assert!(
            !session.matches_confirmation(&confirmed),
            "later edits invalidate approval"
        );
        let replacement = session.confirmation();
        assert!(session.matches_confirmation(&replacement));
        let other_session = Confirmation {
            directory: session.directory.join("other"),
            entries: replacement.entries.clone(),
        };
        assert!(!session.matches_confirmation(&other_session));
        session.entries = vec![original];
        assert_eq!(session.destructive_count(), 0);
    }
    #[test]
    fn worker_snapshot_keeps_scratch_alive_and_pending_edits_isolated() {
        let directory = scratch_directory();
        std::fs::create_dir_all(&directory).unwrap();
        let pending = directory.join("pending.png");
        std::fs::write(&pending, b"pending picture").unwrap();
        let original = Session {
            _scratch_owner: Arc::new(ScratchDirectory(directory.clone())),
            editor: ArtworkEditor::with_paths("missing-ffmpeg".into(), "missing-ffprobe".into()),
            source: directory.join("unused.flac"),
            directory: directory.clone(),
            entries: vec![Entry::Chosen {
                path: pending.clone(),
            }],
            initial: Vec::new(),
            fingerprints: HashMap::new(),
            assessment_note: String::new(),
            source_stamp: (0, None),
            automatic_replacement: false,
        };
        let confirmation = original.confirmation();
        let mut snapshot = original.clone();
        snapshot.entries.clear();
        assert!(original.matches_confirmation(&confirmation));
        assert_eq!(original.entries.len(), 1);
        assert!(!snapshot.matches_confirmation(&confirmation));
        drop(original);
        assert_eq!(std::fs::read(&pending).unwrap(), b"pending picture");
        drop(snapshot);
        assert!(
            !directory.exists(),
            "scratch belongs to the last snapshot owner"
        );
    }
    #[test]
    fn repeated_pastes_cannot_overwrite_prior_picture_bytes() {
        let root = scratch_directory();
        std::fs::create_dir_all(&root).unwrap();
        let first = unique_paste_directory(&root).unwrap().join("clipboard.png");
        std::fs::write(&first, b"first image").unwrap();
        let second = unique_paste_directory(&root).unwrap().join("clipboard.png");
        std::fs::write(&second, b"second image").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first).unwrap(), b"first image");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn intake_skips_decoded_duplicates_and_snapshots_chosen_files() {
        use std::process::Command;
        if !Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return;
        }
        let root = scratch_directory();
        std::fs::create_dir_all(&root).unwrap();
        let song = root.join("source.wav");
        assert!(Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=stereo",
                "-t",
                "0.1"
            ])
            .arg(&song)
            .status()
            .unwrap()
            .success());
        let before = std::fs::read(&song).unwrap();
        let first = root.join("first.ppm");
        let second = root.join("second.ppm");
        std::fs::write(&first, b"P6\n2 2\n255\n\xff\0\0\xff\0\0\xff\0\0\xff\0\0").unwrap();
        std::fs::write(&second, b"P6\n2 2\n255\n\0\0\xff\0\0\xff\0\0\xff\0\0\xff").unwrap();
        let png = root.join("first.png");
        let blue = root.join("blue.png");
        let tool = ArtworkEditor::discover().unwrap();
        assert!(tool.convert(&first, &png).unwrap());
        assert!(tool.convert(&second, &blue).unwrap());
        let mut session = Session::open(&song).unwrap();
        session.add([png.clone(), png.clone()]);
        assert_eq!(session.entries.len(), 1);
        assert!(session.assessment_note().contains("duplicate"));
        let upscale = root.join("upscale.png");
        assert!(Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&png)
            .args(["-vf", "scale=32:32"])
            .arg(&upscale)
            .status()
            .unwrap()
            .success());
        session.add([upscale]);
        assert_eq!(
            session.entries.len(),
            1,
            "an upscale must not create a review pile"
        );
        assert!(session
            .assessment_note()
            .contains("Similar artwork skipped"));
        let Entry::Chosen { path: owned } = &session.entries[0] else {
            panic!("missing snapshot")
        };
        let snapshot = std::fs::read(owned).unwrap();
        std::fs::write(&png, b"external file changed").unwrap();
        assert_eq!(std::fs::read(owned).unwrap(), snapshot);
        session.add([blue]);
        assert_eq!(session.entries.len(), 2);
        assert!(session.is_dirty());
        session.remove(0);
        session.remove(0);
        assert!(!session.is_dirty());
        assert_eq!(session.commit_for(&song).unwrap(), 0);
        assert_eq!(std::fs::read(&song).unwrap(), before);
        drop(session);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn multiple_embedded_pictures_become_distinct_previews_and_clean_up() {
        use std::process::Command;
        if !Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
            || ArtworkEditor::discover().is_err()
        {
            return;
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("eternal-artwork-items-{nonce}"));
        std::fs::create_dir(&root).unwrap();
        let red = root.join("red.ppm");
        let blue = root.join("blue.ppm");
        std::fs::write(&red, b"P6\n2 1\n255\n\xff\x00\x00\xff\x00\x00").unwrap();
        std::fs::write(&blue, b"P6\n2 1\n255\n\x00\x00\xff\x00\x00\xff").unwrap();
        let source = root.join("two-images.mp3");
        let generated = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=mono",
                "-i",
            ])
            .arg(&red)
            .arg("-i")
            .arg(&blue)
            .args([
                "-map",
                "0:a",
                "-map",
                "1:v",
                "-map",
                "2:v",
                "-t",
                "0.1",
                "-c:a",
                "libmp3lame",
                "-c:v",
                "png",
                "-disposition:v",
                "attached_pic",
                "-metadata:s:v:0",
                "comment=Cover (front)",
                "-metadata:s:v:1",
                "comment=Cover (back)",
            ])
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            generated.status.success(),
            "{}",
            String::from_utf8_lossy(&generated.stderr)
        );
        let original = std::fs::read(&source).unwrap();
        let session = Session::open(&source).unwrap();
        let items = session.items().unwrap();
        assert_eq!(items.len(), 2);
        assert!(items
            .iter()
            .all(|item| item.path.is_file() && item.caption == "2 × 1 · PNG"));
        assert_ne!(
            std::fs::read(&items[0].path).unwrap(),
            std::fs::read(&items[1].path).unwrap()
        );
        assert_eq!(std::fs::read(&source).unwrap(), original);
        let scratch = session.scratch();
        drop(session);
        assert!(
            !scratch.exists(),
            "previews belong to the session and are removed with it"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn an_improved_duplicate_replaces_its_slot_and_preserves_primary_order() {
        use std::process::Command;
        if !Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return;
        }
        let root = scratch_directory();
        std::fs::create_dir(&root).unwrap();
        let song = root.join("source.flac");
        assert!(Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=stereo",
                "-t",
                "0.1"
            ])
            .arg(&song)
            .status()
            .unwrap()
            .success());
        let high = root.join("high.png");
        let low = root.join("low.png");
        let blue = root.join("blue.png");
        assert!(Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=512x512:rate=1",
                "-frames:v",
                "1"
            ])
            .arg(&high)
            .status()
            .unwrap()
            .success());
        assert!(Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&high)
            .args(["-vf", "scale=128:128:flags=area"])
            .arg(&low)
            .status()
            .unwrap()
            .success());
        assert!(Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=64x64",
                "-frames:v",
                "1"
            ])
            .arg(&blue)
            .status()
            .unwrap()
            .success());
        let tool = ArtworkEditor::discover().unwrap();
        tool.set(&song, &[low.clone(), blue.clone()]).unwrap();
        let source_before = std::fs::read(&song).unwrap();
        let mut session = Session::open(&song).unwrap();
        let secondary = session.entries[1].clone();
        session.add([high.clone()]);
        assert_eq!(session.entries.len(), 2);
        assert_eq!(session.entries[1], secondary);
        assert!(matches!(session.entries[0], Entry::Chosen { .. }));
        assert!(session.automatic_replacement);
        assert!(session.assessment_note().contains("upgraded"));
        assert_eq!(std::fs::read(&song).unwrap(), source_before);
        // Lower-quality re-import cannot undo the pending upgrade.
        let upgraded = session.entries[0].clone();
        session.add([low.clone()]);
        assert_eq!(session.entries[0], upgraded);
        assert_eq!(session.entries.len(), 2);
        drop(session);
        // Matching a secondary image must not promote it above a different primary.
        tool.set(&song, &[blue, low]).unwrap();
        let mut session = Session::open(&song).unwrap();
        let primary = session.entries[0].clone();
        session.add([high]);
        assert_eq!(session.entries.len(), 2);
        assert_eq!(session.entries[0], primary);
        assert!(matches!(session.entries[1], Entry::Chosen { .. }));
        drop(session);
        std::fs::remove_dir_all(root).unwrap();
    }
}
