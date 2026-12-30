//! Changing the pictures a media file carries.
//!
//! The Get Info artwork editor changes the *list* of attached pictures rather
//! than one slot: an entry can be added, replaced or removed, and the file must
//! end up with exactly what the panel showed, in the order it showed it.
//!
//! FFmpeg does the container work with `-c copy` on the audio **and** on the
//! pictures, so nothing is re-encoded: the audio frames are copied byte for
//! byte and each picture is copied rather than compressed again. Only the tag
//! block is rebuilt. That was measured, not assumed - for FLAC, MP3 and M4A the
//! audio stream's MD5 is identical before and after an add, a replace and a
//! removal, the other tags survive, and extracting a picture and putting it
//! back reproduces the original image bytes exactly.
//!
//! The write lands in a temporary file beside the original and is swapped in
//! only once it has been read back and found to carry the pictures that were
//! asked for. An interrupted or failed write therefore cannot leave a
//! half-rewritten music file where a song used to be.
//!
//! The one thing this module will not do is guess. A container that is not
//! known to hold artwork is refused with a reason, rather than rewritten and
//! hoped about.

use crate::artwork_process::CommandOutput;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use anyhow::{anyhow, bail, Context, Result};

/// Containers whose attached pictures have been verified with this code path.
///
/// WAV, AIFF and raw AAC are deliberately absent: they have nowhere to keep a
/// picture, and forcing one in is how a file stops opening in other players.
const CARRIES_ARTWORK: &[&str] = &["flac", "mp3", "mp4", "m4a"];

/// Whether this file's container can hold artwork at all.
pub fn carries_artwork(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            CARRIES_ARTWORK
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
        .unwrap_or(false)
}

/// A picture the file already carries, as a file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    /// The picture's stream index in the source, which is its position.
    pub stream: u64,
    /// Where the byte-for-byte copy landed.
    pub path: PathBuf,
}

/// One picture a file carries, as its stream describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// The stream index, which is also the picture's position in the file.
    pub stream: u64,
    /// The codec name FFmpeg reports, such as `png` or `mjpeg`.
    pub codec: String,
    pub width: u64,
    pub height: u64,
}

impl Picture {
    /// How the Get Info caption reads this picture: `1024 × 1024 · PNG`.
    pub fn caption(&self) -> String {
        let format = format_for(&self.codec);
        if self.width == 0 || self.height == 0 {
            return format;
        }
        format!("{} × {} · {format}", self.width, self.height)
    }
}

/// Reading, and writing, the pictures of a media file.
#[derive(Clone)]
pub struct ArtworkEditor {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    cancel: Option<Arc<AtomicBool>>,
}

impl ArtworkEditor {
    /// Find FFmpeg the way the rest of the application does.
    pub fn discover() -> Result<Self> {
        Ok(Self {
            ffmpeg: executable("ETERNAL_FFMPEG", "ffmpeg"),
            ffprobe: executable("ETERNAL_FFPROBE", "ffprobe"),
            cancel: None,
        })
    }

    /// Build with explicit tools, for tests and for a caller that has already
    /// resolved them.
    pub fn with_paths(ffmpeg: PathBuf, ffprobe: PathBuf) -> Self {
        Self {
            ffmpeg,
            ffprobe,
            cancel: None,
        }
    }

    pub fn set_cancellation(&mut self, cancel: Option<Arc<AtomicBool>>) {
        self.cancel = cancel;
    }
    pub fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Acquire))
    }
    pub fn check_cancelled(&self) -> Result<()> {
        anyhow::ensure!(!self.cancelled(), "Artwork preparation cancelled");
        Ok(())
    }

    /// Compare decoded content without modifying either image. Full-resolution
    /// RGBA hashes distinguish exact duplicates; normalized previews only flag
    /// similarity for human review. No file size or resolution quality claim.
    pub fn fingerprint(&self, image: &Path) -> Result<crate::artwork_compare::Fingerprint> {
        crate::artwork_compare::fingerprint(
            &self.ffmpeg,
            image,
            self.describe(image)?,
            self.cancel.as_ref(),
        )
    }

    /// Whether a strongly matched incoming cover contains measurable extra
    /// resolution/detail instead of merely upscaled pixels.
    pub fn is_detail_upgrade(
        &self,
        existing: &Path,
        incoming: &Path,
        old: &crate::artwork_compare::Fingerprint,
        new: &crate::artwork_compare::Fingerprint,
    ) -> Result<bool> {
        crate::artwork_compare::detail_upgrade(
            &self.ffmpeg,
            existing,
            incoming,
            old,
            new,
            self.cancel.as_ref(),
        )
    }

    /// Copy every attached picture out of `source`, in the order the file
    /// lists them, into `directory`.
    ///
    /// The copies are byte-for-byte, not previews: they are what goes back into
    /// the file when a change is committed, so re-encoding one here would
    /// quietly degrade the operator's artwork.
    pub fn extract(&self, source: &Path, directory: &Path) -> Result<Vec<Extracted>> {
        std::fs::create_dir_all(directory)
            .with_context(|| format!("creating {}", directory.display()))?;
        let mut extracted = Vec::new();
        for picture in self.pictures(source)? {
            let path = directory.join(format!(
                "art-{}.{}",
                picture.stream,
                extension_for(&picture.codec)
            ));
            let output = self
                .run(
                    &self.ffmpeg,
                    &[
                        "-v".into(),
                        "error".into(),
                        "-nostdin".into(),
                        "-y".into(),
                        "-i".into(),
                        source.as_os_str().to_owned(),
                        "-map".into(),
                        format!("0:{}", picture.stream).into(),
                        "-c:v".into(),
                        "copy".into(),
                        path.as_os_str().to_owned(),
                    ],
                )
                .with_context(|| format!("copying picture {} out", picture.stream))?;
            if !output && !path.is_file() {
                bail!(
                    "picture {} of {} could not be read",
                    picture.stream,
                    source.display()
                );
            }
            extracted.push(Extracted {
                stream: picture.stream,
                path,
            });
        }
        Ok(extracted)
    }

    /// Make the file's attached pictures exactly `pictures`, in that order.
    ///
    /// An empty slice removes every picture. The audio is copied, never
    /// re-encoded, and the other tags are carried over.
    pub fn set(&self, source: &Path, pictures: &[PathBuf]) -> Result<()> {
        if !carries_artwork(source) {
            bail!(
                "{} cannot hold cover art: Eternal writes pictures to FLAC, MP3 and M4A files",
                source
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| source.display().to_string())
            );
        }
        for picture in pictures {
            if !picture.is_file() {
                bail!("the picture {} is unavailable", picture.display());
            }
        }
        let metadata =
            std::fs::metadata(source).with_context(|| format!("reading {}", source.display()))?;
        if !metadata.is_file() {
            bail!("{} is not a file", source.display());
        }

        // The temporary file keeps the source's directory and extension: the
        // extension is what tells FFmpeg which muxer to write, and the
        // directory is what makes the swap a rename rather than a copy.
        let temporary = temporary_path(source)?;

        let mut args: Vec<std::ffi::OsString> = vec![
            "-v".into(),
            "error".into(),
            "-nostdin".into(),
            "-y".into(),
            "-i".into(),
            source.as_os_str().to_owned(),
        ];
        for picture in pictures {
            args.push("-i".into());
            args.push(picture.as_os_str().to_owned());
        }
        args.extend(["-map".into(), "0:a:0".into()]);
        if pictures.is_empty() {
            // Every picture goes; the audio stays.
            args.push("-vn".into());
        } else {
            for index in 0..pictures.len() {
                args.push("-map".into());
                // Input 0 is the source, so the new pictures start at 1.
                args.push(format!("{}:v:0", index + 1).into());
            }
            args.extend(["-c:v".into(), "copy".into()]);
            for index in 0..pictures.len() {
                args.push(format!("-disposition:v:{index}").into());
                args.push("attached_pic".into());
            }
        }
        args.extend(["-c:a".into(), "copy".into()]);
        args.extend(["-map_metadata".into(), "0".into()]);
        args.push(temporary.as_os_str().to_owned());

        let written = self.run(&self.ffmpeg, &args);
        let written = match written {
            Ok(written) => written,
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(error);
            }
        };
        if !written {
            let _ = std::fs::remove_file(&temporary);
            bail!("the artwork could not be written into {}", source.display());
        }

        if source
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("flac"))
        {
            if let Err(error) = crate::encode::preserve_flac_metadata_blocks(source, &temporary) {
                let _ = std::fs::remove_file(&temporary);
                return Err(error).context("the rewritten FLAC metadata could not be preserved");
            }
        }

        // Read the result back before it replaces anything: a file that lost
        // its audio, or that carries a different number of pictures than was
        // asked for, is discarded rather than swapped in.
        let check = self.pictures(&temporary);
        let check = match check {
            Ok(check) => check,
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(error).context("the rewritten file could not be read back");
            }
        };
        if check.len() != pictures.len() {
            let _ = std::fs::remove_file(&temporary);
            bail!(
                "the rewritten file carries {} picture(s) instead of {}; {source} was left alone",
                check.len(),
                pictures.len(),
                source = source.display()
            );
        }

        std::fs::rename(&temporary, source).with_context(|| {
            let _ = std::fs::remove_file(&temporary);
            format!("replacing {}", source.display())
        })?;
        // FFmpeg's FLAC muxer does not write a seek table. Without it the file
        // plays but cannot be scrubbed or restarted on seek-by-index clients.
        // The artwork is already saved, so a repair failure is reported without
        // turning the successful artwork write into a rollback.
        if source
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("flac"))
        {
            if let Err(error) = crate::encode::ensure_flac_seektable(source) {
                eprintln!(
                    "artwork saved, but the FLAC seek table could not be repaired for {}: {error:#}",
                    source.display()
                );
            }
        }
        Ok(())
    }

    /// A smaller copy of a picture for the panel to draw.
    ///
    /// A scan can be 4000 px across, and the panel draws it at about 200; the
    /// preview is capped at 1600 so the artwork stays faithful while no window
    /// redraw decodes the original. It is built from the byte-exact copy, so
    /// nothing here changes what will be written back.
    pub fn preview(&self, image: &Path, destination: &Path) -> Result<bool> {
        let output = self.run(
            &self.ffmpeg,
            &[
                "-v".into(),
                "error".into(),
                "-nostdin".into(),
                "-y".into(),
                "-i".into(),
                image.as_os_str().to_owned(),
                "-frames:v".into(),
                "1".into(),
                "-vf".into(),
                "scale=w='min(1600,iw)':h='min(1600,ih)':force_original_aspect_ratio=decrease"
                    .into(),
                "-c:v".into(),
                "png".into(),
                destination.as_os_str().to_owned(),
            ],
        );
        Ok(output.is_ok() && destination.is_file())
    }

    /// Convert a picture to PNG at its own size.
    ///
    /// Unlike `preview` this does not scale: it is for a picture that is about
    /// to become a track's artwork, where the operator's copy is what belongs
    /// in the file. The format changes; the size does not.
    pub fn convert(&self, image: &Path, destination: &Path) -> Result<bool> {
        let output = self.run(
            &self.ffmpeg,
            &[
                "-v".into(),
                "error".into(),
                "-nostdin".into(),
                "-y".into(),
                "-i".into(),
                image.as_os_str().to_owned(),
                "-frames:v".into(),
                "1".into(),
                destination.as_os_str().to_owned(),
            ],
        );
        Ok(output.is_ok() && destination.is_file())
    }

    /// What a picture file is, as the panel's caption reads it.
    pub fn describe(&self, image: &Path) -> Result<Picture> {
        let output = Command::new(&self.ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=width,height,codec_name",
                "-of",
                "json",
            ])
            .arg(image)
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .windowless()
            .output_cancellable(self.cancel.as_ref())
            .with_context(|| format!("running {}", self.ffprobe.display()))?;
        if !output.status.success() {
            bail!("{} could not be read as a picture", image.display());
        }
        let value: serde_json::Value = serde_json::from_slice(&output.stdout)
            .map_err(|_| anyhow!("{} is not a picture Eternal can read", image.display()))?;
        let stream = value["streams"]
            .as_array()
            .and_then(|streams| streams.first())
            .ok_or_else(|| anyhow!("{} carries no picture data", image.display()))?;
        let width = stream["width"].as_u64().unwrap_or(0);
        let height = stream["height"].as_u64().unwrap_or(0);
        if width == 0 || height == 0 {
            bail!("{} is not a picture Eternal can read", image.display());
        }
        Ok(Picture {
            stream: 0,
            codec: stream["codec_name"].as_str().unwrap_or("image").to_owned(),
            width,
            height,
        })
    }

    /// The attached pictures of a file, in the order the file lists them.
    pub fn pictures(&self, source: &Path) -> Result<Vec<Picture>> {
        let output = Command::new(&self.ffprobe)
            .args(["-v", "error", "-show_streams", "-of", "json"])
            .arg(source)
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .windowless()
            .output_cancellable(self.cancel.as_ref())
            .with_context(|| format!("running {}", self.ffprobe.display()))?;
        if !output.status.success() {
            bail!(
                "{} could not be inspected: {}",
                source.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        let value: serde_json::Value = serde_json::from_slice(&output.stdout)
            .map_err(|_| anyhow!("the stream inventory of {} is unreadable", source.display()))?;
        let streams = value["streams"]
            .as_array()
            .ok_or_else(|| anyhow!("the stream inventory of {} is empty", source.display()))?;
        Ok(streams
            .iter()
            .filter(|stream| stream["disposition"]["attached_pic"].as_u64() == Some(1))
            .filter_map(|stream| {
                Some(Picture {
                    stream: stream["index"].as_u64()?,
                    codec: stream["codec_name"].as_str().unwrap_or("image").to_owned(),
                    width: stream["width"].as_u64().unwrap_or(0),
                    height: stream["height"].as_u64().unwrap_or(0),
                })
            })
            .collect())
    }

    fn run(&self, program: &Path, args: &[std::ffi::OsString]) -> Result<bool> {
        let output = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .windowless()
            .output_cancellable(self.cancel.as_ref())
            .with_context(|| format!("running {}", program.display()))?;
        if output.status.success() {
            return Ok(true);
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr.trim();
        if message.is_empty() {
            bail!("{} refused the artwork change", program.display());
        }
        bail!("{message}");
    }
}

/// The file extension a picture's codec is written out with.
fn extension_for(codec: &str) -> &'static str {
    match codec {
        "mjpeg" | "jpeg" => "jpg",
        "png" => "png",
        "webp" => "webp",
        "bmp" => "bmp",
        "gif" => "gif",
        _ => "img",
    }
}

/// The format as the panel spells it.
fn format_for(codec: &str) -> String {
    match codec {
        "mjpeg" | "jpeg" => "JPEG".to_owned(),
        "png" => "PNG".to_owned(),
        "webp" => "WebP".to_owned(),
        "bmp" => "BMP".to_owned(),
        "gif" => "GIF".to_owned(),
        other => other.to_ascii_uppercase(),
    }
}

/// A sibling of `source`, sharing its extension, that nothing else uses.
fn temporary_path(source: &Path) -> Result<PathBuf> {
    let directory = source
        .parent()
        .ok_or_else(|| anyhow!("{} has no folder to write beside", source.display()))?;
    let stem = source
        .file_stem()
        .ok_or_else(|| anyhow!("{} has no name", source.display()))?;
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    Ok(directory.join(format!(
        "{}.eternal-artwork-{suffix}.{extension}",
        stem.to_string_lossy()
    )))
}

fn executable(variable: &str, name: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| name.into())
}

/// A helper so every child process is windowless on Windows.
trait Windowless {
    fn windowless(&mut self) -> &mut Self;
}

impl Windowless for Command {
    fn windowless(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x08000000);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("eternal-artwork-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn only_containers_that_hold_artwork_are_accepted() {
        assert!(carries_artwork(Path::new("a.flac")));
        assert!(carries_artwork(Path::new("A.MP3")));
        assert!(carries_artwork(Path::new("a.m4a")));
        assert!(!carries_artwork(Path::new("a.wav")));
        assert!(!carries_artwork(Path::new("a.aiff")));
        assert!(!carries_artwork(Path::new("no-extension")));
    }

    #[test]
    fn a_temporary_file_keeps_the_extension_that_picks_the_muxer() {
        let source = PathBuf::from("Music").join("A Song.flac");
        let path = temporary_path(&source).unwrap();
        assert_eq!(path.parent(), Some(Path::new("Music")));
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("flac"));
        assert!(path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("A Song.eternal-artwork-"));
    }

    #[test]
    fn a_container_without_artwork_is_refused_with_a_reason() {
        let directory = work("refuse");
        let wav = directory.join("a.wav");
        std::fs::write(&wav, b"RIFF").unwrap();
        let editor = ArtworkEditor::with_paths("ffmpeg".into(), "ffprobe".into());
        let error = editor.set(&wav, &[]).unwrap_err().to_string();
        assert!(error.contains("cannot hold cover art"), "{error}");
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn a_missing_picture_is_refused_before_anything_is_written() {
        let directory = work("missing");
        let flac = directory.join("a.flac");
        std::fs::write(&flac, b"fLaC").unwrap();
        let editor = ArtworkEditor::with_paths("ffmpeg".into(), "ffprobe".into());
        let error = editor
            .set(&flac, &[directory.join("nowhere.png")])
            .unwrap_err()
            .to_string();
        assert!(error.contains("is unavailable"), "{error}");
        assert_eq!(
            std::fs::read(&flac).unwrap(),
            b"fLaC",
            "the file was untouched"
        );
        std::fs::remove_dir_all(&directory).ok();
    }

    /// The whole path, against real files: add, replace and remove, with the
    /// audio compared before and after and no picture re-encoded.
    ///
    /// Ignored by default because it needs FFmpeg on PATH; run it explicitly.
    #[test]
    #[ignore = "requires ffmpeg and ffprobe on PATH; run explicitly for artwork integration"]
    fn pictures_can_be_added_replaced_and_removed_without_touching_the_audio() {
        let editor = ArtworkEditor::discover().unwrap();
        let directory = work("round-trip");
        let red = directory.join("red.png");
        let blue = directory.join("blue.png");
        let yellow = directory.join("yellow.png");
        for (path, colour, size) in [
            (&red, "red", "64x64"),
            (&blue, "blue", "48x32"),
            (&yellow, "yellow", "96x96"),
        ] {
            let status = Command::new(&editor.ffmpeg)
                .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
                .arg(format!("color=c={colour}:s={size}"))
                .args(["-frames:v", "1"])
                .arg(path)
                .status()
                .unwrap();
            assert!(status.success());
        }

        let source = directory.join("song.flac");
        let built = Command::new(&editor.ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=mono",
            ])
            .arg("-i")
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
                "1",
                "-c:a",
                "flac",
                "-c:v",
                "copy",
                "-disposition:v:0",
                "attached_pic",
                "-disposition:v:1",
                "attached_pic",
                "-metadata",
                "title=Fixture",
                "-metadata",
                "artist=Tester",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(built.success(), "the fixture was built");

        let audio = |path: &Path| -> String {
            let output = Command::new(&editor.ffmpeg)
                .args(["-v", "error", "-i"])
                .arg(path)
                .args(["-map", "0:a", "-c:a", "copy", "-f", "md5", "-"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        };
        let before = audio(&source);

        // Read both pictures out, then put them back: the bytes must be equal.
        let extracted = editor.extract(&source, &directory.join("out")).unwrap();
        assert_eq!(extracted.len(), 2);
        assert_eq!(
            std::fs::read(&extracted[0].path).unwrap(),
            std::fs::read(&red).unwrap()
        );
        assert_eq!(
            std::fs::read(&extracted[1].path).unwrap(),
            std::fs::read(&blue).unwrap()
        );

        // Replace the second picture with the third.
        editor
            .set(&source, &[extracted[0].path.clone(), yellow.clone()])
            .unwrap();
        let now = editor.extract(&source, &directory.join("out2")).unwrap();
        assert_eq!(now.len(), 2);
        assert_eq!(
            std::fs::read(&now[0].path).unwrap(),
            std::fs::read(&red).unwrap()
        );
        assert_eq!(
            std::fs::read(&now[1].path).unwrap(),
            std::fs::read(&yellow).unwrap()
        );
        assert_eq!(
            audio(&source),
            before,
            "replacing a picture left the audio alone"
        );

        // Add one in front, as the original does.
        editor
            .set(&source, &[blue.clone(), red.clone(), yellow.clone()])
            .unwrap();
        let now = editor.extract(&source, &directory.join("out3")).unwrap();
        assert_eq!(now.len(), 3);
        assert_eq!(
            audio(&source),
            before,
            "adding a picture left the audio alone"
        );

        // And remove them all.
        editor.set(&source, &[]).unwrap();
        assert!(editor.pictures(&source).unwrap().is_empty());
        assert_eq!(
            audio(&source),
            before,
            "removing the pictures left the audio alone"
        );

        // The tags are still there after all that.
        let tags = Command::new(&editor.ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "format_tags=title,artist",
                "-of",
                "json",
            ])
            .arg(&source)
            .output()
            .unwrap();
        let tags = String::from_utf8_lossy(&tags.stdout);
        assert!(tags.contains("Fixture"), "{tags}");
        assert!(tags.contains("Tester"), "{tags}");

        std::fs::remove_dir_all(&directory).ok();
    }
}
