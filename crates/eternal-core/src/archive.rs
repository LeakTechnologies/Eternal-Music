//! Reading a media archive, without unpacking anything the operator did not ask
//! for.
//!
//! An archive from a music blog is usually a folder of tracks plus a cover
//! picture, and sometimes a text file and a web page. Only what the library can
//! use is written out: audio, and pictures that can serve as artwork. Everything
//! else is counted and dropped.
//!
//! Three rules, because an archive is untrusted input:
//!
//! * An entry that would escape the destination - an absolute path, a drive
//!   letter, or `..` - is refused. The zip reader's own `enclosed_name` decides
//!   that; nothing here re-parses a path by hand.
//! * The total written is bounded, so an archive that expands to fill the disk is
//!   stopped rather than obeyed.
//! * Two entries with the same name are both kept, the second under a numbered
//!   name, because silently overwriting one track with another would lose a file
//!   the operator paid for.

use std::{
    fs::File,
    io::{Read, Seek},
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};

use crate::scan::AUDIO_EXTENSIONS;

/// Picture formats an archive's cover is accepted in.
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif"];

/// The most an archive may write out, in bytes.
///
/// A discography zip is a few gigabytes; anything beyond this is far more likely
/// to be a decompression bomb than a box set.
pub const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// The most entries that will be considered.
pub const MAX_ENTRIES: usize = 20_000;

/// What an archive held that the library can use.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Extracted {
    /// Audio files, in the archive's own order.
    pub audio: Vec<PathBuf>,
    /// Pictures, best cover candidate first.
    pub artwork: Vec<PathBuf>,
    /// Entries that were neither audio nor a picture, so were not written.
    pub skipped: usize,
}

impl Extracted {
    pub fn is_empty(&self) -> bool {
        self.audio.is_empty()
    }
}

/// Extract the usable files from `archive` into `destination`.
///
/// `destination` is created if it does not exist. The caller owns it afterwards.
pub fn extract(archive: &Path, destination: &Path) -> Result<Extracted> {
    let file = File::open(archive)
        .with_context(|| format!("opening the archive {}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| format!("reading the archive {}", archive.display()))?;

    std::fs::create_dir_all(destination)
        .with_context(|| format!("creating {}", destination.display()))?;

    let mut extracted = Extracted::default();
    let mut written = 0u64;
    let strip_root = repeats_its_name_in_one_folder(&zip, archive);
    let count = zip.len().min(MAX_ENTRIES);
    for index in 0..count {
        let mut entry = match zip.by_index(index) {
            Ok(entry) => entry,
            Err(error) => {
                bail!("entry {index} of the archive could not be read: {error}");
            }
        };
        if entry.is_dir() {
            continue;
        }
        // The reader's own containment check: a path that would leave the
        // destination has no enclosed name, so it is refused rather than cleaned.
        let Some(relative) = entry.enclosed_name() else {
            extracted.skipped += 1;
            continue;
        };
        let Some(extension) = relative
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
        else {
            extracted.skipped += 1;
            continue;
        };
        let is_audio = AUDIO_EXTENSIONS.contains(&extension.as_str());
        let is_image = IMAGE_EXTENSIONS.contains(&extension.as_str());
        if !is_audio && !is_image {
            extracted.skipped += 1;
            continue;
        }

        // An archive that repeats its own name as its only top folder does not
        // need it twice: the destination already carries that name. Any other
        // top folder is kept, because it is the album's own name.
        let relative = if strip_root {
            match relative.components().skip(1).collect::<PathBuf>() {
                stripped if stripped.as_os_str().is_empty() => relative,
                stripped => stripped,
            }
        } else {
            relative
        };

        let target = unique_target(destination, &relative);
        let mut output =
            File::create(&target).with_context(|| format!("writing {}", target.display()))?;
        let copied = std::io::copy(
            &mut entry.by_ref().take(budget(written, is_image)?),
            &mut output,
        )
        .with_context(|| format!("extracting {}", relative.display()))?;
        written += copied;
        if written > MAX_TOTAL_BYTES {
            let _ = std::fs::remove_file(&target);
            bail!(
                "the archive expands past the {} byte limit; it was not extracted",
                MAX_TOTAL_BYTES
            );
        }

        if is_audio {
            extracted.audio.push(target);
        } else {
            extracted.artwork.push(target);
        }
    }

    // A cover is the file whose name the library already recognises, then the
    // largest picture, so a stray logo does not win over the album art. The
    // ranking is the folder scan's own, so an archive and a folder choose a
    // cover the same way.
    extracted.artwork.sort_by_key(|path| {
        let size = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
        (crate::scan::artwork_rank(path), std::cmp::Reverse(size))
    });

    Ok(extracted)
}

/// Whether the archive's usable entries all sit under one folder that is named
/// after the archive itself.
///
/// `DLB - NATA.zip` holding `DLB - NATA/01 NATA.flac` is the common shape: the
/// archive repeats its own name as a folder. Unpacking it into a folder of that
/// name would produce the name twice. A top folder with any *other* name is the
/// album's, so it is kept.
fn repeats_its_name_in_one_folder<R: Read + Seek>(
    zip: &zip::ZipArchive<R>,
    archive: &Path,
) -> bool {
    let Some(stem) = archive
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return false;
    };
    let mut root: Option<String> = None;
    for name in zip.file_names() {
        // A name that cannot be decoded cannot be a usable entry either; it is
        // left out of the decision, which fails safe to "do not strip".
        let Ok(name) = name else { continue };
        if name.ends_with('/') {
            continue;
        }
        let usable = Path::new(name.as_ref())
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .is_some_and(|extension| {
                AUDIO_EXTENSIONS.contains(&extension.as_str())
                    || IMAGE_EXTENSIONS.contains(&extension.as_str())
            });
        if !usable {
            continue;
        }
        let mut components = name.split('/');
        let Some(first) = components.next() else {
            return false;
        };
        // An entry at the top level means there is no single folder to drop.
        if components.next().is_none() {
            return false;
        }
        let first = first.to_ascii_lowercase();
        match &root {
            None => root = Some(first),
            Some(known) if *known != first => return false,
            Some(_) => {}
        }
    }
    root.is_some_and(|root| root == stem)
}

/// How many more bytes this entry may contribute.
///
/// Audio is not capped per entry beyond the total; pictures are, because a
/// single enormous image is the cheap way to fill a disk.
fn budget(written: u64, is_image: bool) -> Result<u64> {
    let remaining = MAX_TOTAL_BYTES.saturating_sub(written);
    if remaining == 0 {
        bail!("the archive expands past the {MAX_TOTAL_BYTES} byte limit");
    }
    Ok(if is_image {
        remaining.min(64 * 1024 * 1024)
    } else {
        remaining
    })
}

/// A path under `directory` that is not already taken.
fn unique_target(directory: &Path, relative: &Path) -> PathBuf {
    let mut target = directory.join(relative);
    if !target.exists() {
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        return target;
    }
    let stem = target
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let extension = target
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parent = target.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut index = 1;
    loop {
        let name = if extension.is_empty() {
            format!("{stem} {index}")
        } else {
            format!("{stem} {index}.{extension}")
        };
        target = parent.join(name);
        if !target.exists() {
            return target;
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn work(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("eternal-archive-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn archive(directory: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = directory.join("release.zip");
        let file = File::create(&path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        for (name, bytes) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
        path
    }

    #[test]
    fn only_audio_and_pictures_are_extracted() {
        let directory = work("only-audio");
        let path = archive(
            &directory,
            &[
                ("album/01 - Track.flac", b"flac bytes"),
                ("album/02 - Track.mp3", b"mp3 bytes"),
                ("album/cover.jpg", b"jpeg bytes"),
                ("album/readme.txt", b"words"),
                ("album/index.html", b"<html></html>"),
            ],
        );
        let out = directory.join("out");
        let extracted = extract(&path, &out).expect("extracts");
        assert_eq!(extracted.audio.len(), 2);
        assert_eq!(extracted.artwork.len(), 1);
        assert_eq!(extracted.skipped, 2);
        assert!(extracted.audio[0].ends_with("01 - Track.flac"));
        assert_eq!(std::fs::read(&extracted.artwork[0]).unwrap(), b"jpeg bytes");
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn a_named_cover_comes_before_a_stray_picture() {
        let directory = work("cover-order");
        let path = archive(
            &directory,
            &[
                ("01.flac", b"a"),
                ("random-shot.png", b"1"),
                ("Folder.JPG", b"2"),
            ],
        );
        let extracted = extract(&path, &directory.join("out")).expect("extracts");
        assert!(extracted.artwork[0].ends_with("Folder.JPG"));
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn an_archive_named_after_its_only_folder_does_not_nest_it_twice() {
        let directory = work("repeat-name");
        // The fixture's archive is `release.zip`; its entries sit in `release/`.
        let path = archive(
            &directory,
            &[
                ("release/01 - Track.flac", b"audio"),
                ("release/cover.jpg", b"jpeg"),
            ],
        );
        let out = directory.join("out");
        let extracted = extract(&path, &out).expect("extracts");
        assert_eq!(extracted.audio, vec![out.join("01 - Track.flac")]);
        assert_eq!(extracted.artwork, vec![out.join("cover.jpg")]);
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn a_top_folder_with_another_name_is_kept() {
        let directory = work("keep-name");
        // The folder is the album's name, not the archive's, so it stays.
        let path = archive(
            &directory,
            &[("Kraftwerk - The Man-Machine/01.flac", b"audio")],
        );
        let out = directory.join("out");
        let extracted = extract(&path, &out).expect("extracts");
        assert_eq!(
            extracted.audio,
            vec![out.join("Kraftwerk - The Man-Machine").join("01.flac")]
        );
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn two_top_folders_are_both_kept() {
        let directory = work("two-roots");
        let path = archive(
            &directory,
            &[("release/Disc 1/01.flac", b"a"), ("other/02.flac", b"b")],
        );
        let out = directory.join("out");
        let extracted = extract(&path, &out).expect("extracts");
        assert_eq!(extracted.audio.len(), 2);
        assert!(extracted.audio[0].ends_with("01.flac"));
        assert!(extracted.audio[1].ends_with("02.flac"));
        assert!(extracted.audio[0].starts_with(out.join("release")));
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn an_entry_that_would_escape_the_destination_is_refused() {
        let directory = work("escape");
        let path = archive(
            &directory,
            &[("../../escaped.flac", b"should not be written")],
        );
        let extracted = extract(&path, &directory.join("out")).expect("extracts");
        assert!(extracted.audio.is_empty(), "nothing escaped");
        assert_eq!(extracted.skipped, 1);
        assert!(!directory.join("escaped.flac").exists());
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn two_entries_that_resolve_to_one_file_are_both_kept() {
        let directory = work("collision");
        // The reader drops `./` while checking containment, so these two entries
        // both want `out/01.flac` - the same path a real archive reaches when a
        // tool that does not check for repeats writes one. The writer here
        // refuses a repeated name outright, which is why the fixture spells the
        // second one out rather than storing the same name twice.
        let path = archive(
            &directory,
            &[("01.flac", b"first"), ("./01.flac", b"second")],
        );
        let extracted = extract(&path, &directory.join("out")).expect("extracts");
        assert_eq!(extracted.audio.len(), 2);
        assert_eq!(std::fs::read(&extracted.audio[0]).unwrap(), b"first");
        assert_eq!(std::fs::read(&extracted.audio[1]).unwrap(), b"second");
        std::fs::remove_dir_all(&directory).ok();
    }
}
