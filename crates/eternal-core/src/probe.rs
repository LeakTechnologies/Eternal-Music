//! Media probing and decoding, behind a swappable backend trait.
//!
//! # Why a trait
//!
//! `eternal-core` must compile for Android as well as Windows. libAV is not available
//! on Android, and a native `ffmpeg-next` link additionally requires an MSVC toolchain
//! that the Windows host does not currently have. Driving the FFmpeg binaries we
//! already ship therefore keeps the core portable: the Windows build shells out,
//! and a future Android build swaps in a platform decoder behind the same traits.
//!
//! The FFmpeg CLI is a first-class FFmpeg build, so codec coverage is identical to
//! libAV -- we lose in-process latency, not format support.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;

// ---------------------------------------------------------------------------
// Trait surface
// ---------------------------------------------------------------------------

/// Decoded audio format. Bit-perfect work needs the real sample format, so this
/// carries depth and channel layout rather than assuming `f32`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AudioFormat {
    pub sample_rate_hz: u32,
    pub channels: u16,
    /// `None` means the format has no notion of sample depth (e.g. compressed).
    pub bit_depth: Option<u16>,
}

impl AudioFormat {
    pub fn bytes_per_frame(&self) -> usize {
        let depth = self.bit_depth.unwrap_or(16) as usize;
        (depth / 8) * self.channels as usize
    }
}

/// Tags and technical properties read from a media file.
#[derive(Debug, Clone, Default)]
pub struct ProbedAudio {
    pub duration_ms: u64,
    pub bit_rate_kbps: u32,
    pub format: Option<AudioFormat>,
    pub codec: Option<String>,
    pub container: Option<String>,

    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub composer: Option<String>,
    pub comment: Option<String>,
    pub grouping: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    /// Trusted embedded release date, normalized to ISO full/partial precision.
    pub release_date: Option<String>,
    pub has_embedded_artwork: bool,
}

impl ProbedAudio {
    /// Merge probed data over folder-scan defaults: probes win, because tags on the
    /// file are more authoritative than a directory name.
    pub fn merge_onto(self, track: &mut crate::model::Track) {
        if self.duration_ms > 0 {
            track.duration_ms = Some(self.duration_ms);
        }
        if self.bit_rate_kbps > 0 {
            track.bit_rate_kbps = Some(self.bit_rate_kbps);
        }
        let f = self.format.unwrap_or_default();
        if f.sample_rate_hz > 0 {
            track.sample_rate_hz = Some(f.sample_rate_hz);
        }
        if let Some(d) = f.bit_depth {
            track.bit_depth = Some(d);
        }
        if f.channels > 0 {
            track.channels = Some(f.channels);
        }
        if let Some(c) = &self.codec {
            // iTunes names files by container, not codec, for uncompressed audio:
            // a 32-bit float WAV is "WAV audio file", never "PCM_F32LE audio file".
            let container = self
                .container
                .as_deref()
                .and_then(|c| c.split(',').next())
                .map(|c| c.trim().to_ascii_lowercase());
            track.kind = Some(match c.as_str() {
                "flac" => "FLAC audio file".into(),
                "mp3" | "mp3float" => "MPEG audio file".into(),
                "opus" => "Opus audio file".into(),
                "vorbis" => "Ogg Vorbis audio file".into(),
                "aac" => "AAC audio file".into(),
                "alac" => "Apple Lossless audio file".into(),
                other => match container.as_deref() {
                    Some("wav") | Some("wave") => "WAV audio file".into(),
                    Some("aiff") | Some("aif") => "AIFF audio file".into(),
                    Some("caf") => "Core Audio audio file".into(),
                    _ => format!("{} audio file", other.to_ascii_uppercase()),
                },
            });
        }
        if let Some(v) = self.title {
            track.name = Some(v);
        }
        if let Some(v) = self.artist {
            track.artist = Some(v);
        }
        if let Some(v) = self.album {
            track.album = Some(v);
        }
        if let Some(v) = self.album_artist {
            track.album_artist = Some(v);
        }
        if let Some(v) = self.genre {
            track.genre = Some(v);
        }
        if let Some(v) = self.composer {
            track.composer = Some(v);
        }
        if let Some(v) = self.comment {
            track.comment = Some(v);
        }
        if let Some(v) = self.grouping {
            track.grouping = Some(v);
        }
        if let Some(v) = self.track_number {
            track.track_number = Some(v);
        }
        if let Some(v) = self.disc_number {
            track.disc_number = Some(v);
        }
        if let Some(v) = self.year {
            track.year = Some(v as i32);
        }
        if let Some(v) = self.release_date {
            if track
                .release_date
                .as_deref()
                .is_none_or(|current| current.len() < v.len())
            {
                track.release_date = Some(v);
            }
        }
        if self.has_embedded_artwork {
            track.artwork_count = Some(track.artwork_count.unwrap_or(0).max(1));
        }
    }
}

/// A source of media metadata. Implemented by the FFmpeg CLI backend and, later, by
/// a native or platform decoder.
pub trait Prober: Send + Sync {
    fn probe(&self, path: &Path) -> Result<ProbedAudio>;
    /// Name used for progress/logging.
    fn backend_name(&self) -> &'static str;
}

// ---------------------------------------------------------------------------
// ffprobe backend
// ---------------------------------------------------------------------------

fn locate_ffprobe() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ETERNAL_FFPROBE") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join("ffprobe.exe");
            if candidate.exists() {
                return Some(candidate);
            }
            let candidate = dir.join("ffprobe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    // An explicit override wins, so a machine can point at any build without a
    // code change. `FFMPEG_DIR` is what .cargo/config.toml already sets for the
    // build, so prefer it for symmetry.
    if let Ok(dir) = std::env::var("FFMPEG_DIR") {
        for leaf in ["bin/ffprobe.exe", "bin/ffprobe"] {
            let p = Path::new(&dir).join(leaf);
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

#[derive(Debug, Deserialize)]
struct ProbeRoot {
    #[serde(default)]
    streams: Vec<ProbeStream>,
    #[serde(default)]
    format: Option<ProbeFormat>,
}

#[derive(Debug, Deserialize)]
struct ProbeFormat {
    #[serde(default)]
    duration: Option<String>,
    #[serde(default)]
    bit_rate: Option<String>,
    #[serde(default)]
    format_name: Option<String>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct ProbeStream {
    #[serde(rename = "codec_type", default)]
    codec_type: String,
    #[serde(default)]
    codec_name: Option<String>,
    #[serde(default)]
    duration: Option<String>,
    #[serde(default)]
    sample_rate: Option<String>,
    #[serde(default)]
    channels: Option<u16>,
    #[serde(default)]
    bits_per_raw_sample: Option<String>,
    #[serde(default)]
    bits_per_sample: Option<u16>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

/// Probes media files by invoking `ffprobe` and parsing its JSON output.
pub struct FfprobeBackend {
    exe: PathBuf,
}

impl FfprobeBackend {
    pub fn discover() -> Result<Self> {
        let exe = locate_ffprobe()
            .ok_or_else(|| anyhow!("ffprobe not found; set ETERNAL_FFPROBE or add it to PATH"))?;
        Ok(Self { exe })
    }

    pub fn from_path(exe: PathBuf) -> Self {
        Self { exe }
    }

    fn run(&self, path: &Path) -> Result<ProbeRoot> {
        let mut command = Command::new(&self.exe);
        command
            .args([
                "-v",
                "quiet",
                "-print_format",
                "json",
                "-show_format",
                "-show_streams",
            ])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let out = command
            .output()
            .with_context(|| format!("running ffprobe on {}", path.display()))?;

        if !out.status.success() {
            return Err(anyhow!(
                "ffprobe failed on {}: {}",
                path.display(),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        serde_json::from_slice(&out.stdout)
            .with_context(|| format!("parsing ffprobe JSON for {}", path.display()))
    }
}

/// Normalise a tag value: trim, drop empties, and strip the null padding some
/// taggers emit.
fn tag(tags: &BTreeMap<String, String>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = tags.get(*k) {
            let v = v.trim().trim_matches('\0').trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn tag_u32(tags: &BTreeMap<String, String>, keys: &[&str]) -> Option<u32> {
    tag(tags, keys).and_then(|v| {
        // Tags like "3/12" carry a track total; take the leading number.
        v.split(['/', ' '])
            .next()
            .and_then(|n| n.trim().parse().ok())
    })
}

impl Prober for FfprobeBackend {
    fn backend_name(&self) -> &'static str {
        "ffprobe"
    }

    fn probe(&self, path: &Path) -> Result<ProbedAudio> {
        let root = self.run(path)?;
        let mut result = ProbedAudio::default();

        // Container-level tags carry album/genre/year more reliably than streams.
        let format = root.format.as_ref();
        let fmt_tags = format.map(|f| &f.tags).cloned().unwrap_or_default();

        // Pick the first audio stream.
        let audio = root.streams.iter().find(|s| s.codec_type == "audio");

        if let Some(s) = audio {
            result.codec = s.codec_name.clone();
            result.format = Some(AudioFormat {
                sample_rate_hz: s
                    .sample_rate
                    .as_deref()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0),
                channels: s.channels.unwrap_or(0),
                bit_depth: s
                    .bits_per_raw_sample
                    .as_deref()
                    .and_then(|v| v.parse::<u16>().ok())
                    .or(s.bits_per_sample)
                    // Lossless codecs commonly report 0 bits; treat it as unknown
                    // rather than recording a bogus depth.
                    .filter(|d| *d > 0),
            });
            if let Some(d) = s.duration.as_deref().and_then(|v| v.parse::<f64>().ok()) {
                result.duration_ms = (d * 1000.0).round() as u64;
            }
        }
        if result.duration_ms == 0 {
            if let Some(d) = format
                .and_then(|f| f.duration.as_deref())
                .and_then(|v| v.parse::<f64>().ok())
            {
                result.duration_ms = (d * 1000.0).round() as u64;
            }
        }
        if let Some(br) = format
            .and_then(|f| f.bit_rate.as_deref())
            .and_then(|v| v.parse::<f64>().ok())
        {
            result.bit_rate_kbps = (br / 1000.0).round() as u32;
        }
        result.container = format.and_then(|f| f.format_name.clone());

        // Stream tags take precedence; fall back to format tags.
        let stream_tags = audio.map(|s| s.tags.clone()).unwrap_or_default();
        let pick = |keys: &[&str]| -> Option<String> {
            tag(&stream_tags, keys).or_else(|| tag(&fmt_tags, keys))
        };

        result.title = pick(&["title", "TITLE", "track"]);
        result.artist = pick(&["artist", "ARTIST"]);
        result.album = pick(&["album", "ALBUM"]);
        result.album_artist = pick(&["album_artist", "ALBUMARTIST", "album artist"]);
        result.genre = pick(&["genre", "GENRE"]);
        result.composer = pick(&["composer", "COMPOSER"]);
        result.comment = pick(&["comment", "COMMENT", "description"]);
        result.grouping = pick(&["grouping", "GROUPING", "GROUPING1"]);
        result.track_number = tag_u32(&stream_tags, &["track", "TRACK"])
            .or_else(|| tag_u32(&fmt_tags, &["track", "TRACK"]));
        result.disc_number = tag_u32(&stream_tags, &["disc", "DISC"])
            .or_else(|| tag_u32(&fmt_tags, &["disc", "DISC"]));

        let date = pick(&["date", "DATE", "year", "YEAR"]);
        result.year = date.as_deref().and_then(|d| {
            let digits: String = d.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 4 {
                digits[..4].parse().ok()
            } else {
                None
            }
        });
        let release_date = pick(&["date", "DATE"])
            .and_then(|value| crate::freshness::normalize_release_date(&value));
        let original_date = pick(&["originaldate", "ORIGINALDATE", "original_date", "TDOR"])
            .and_then(|value| crate::freshness::normalize_release_date(&value));
        result.release_date = match (release_date, original_date) {
            (Some(date), Some(original))
                if !crate::freshness::is_full_release_date(&date)
                    && crate::freshness::is_full_release_date(&original) =>
            {
                Some(original)
            }
            (Some(date), _) => Some(date),
            (None, original) => original,
        };

        // Embedded cover art shows up as an attached-picture video stream.
        result.has_embedded_artwork = root.streams.iter().any(|s| {
            s.codec_type == "video"
                && s.codec_name
                    .as_deref()
                    .map(|c| {
                        c.eq_ignore_ascii_case("mjpeg")
                            || c.eq_ignore_ascii_case("png")
                            || c.eq_ignore_ascii_case("bmp")
                    })
                    .unwrap_or(false)
        });

        Ok(result)
    }
}

/// Probe many files with bounded parallelism. FFmpeg startup dominates each call,
/// so this is I/O- and process-bound rather than CPU-bound.
pub fn probe_all<P: Prober + ?Sized>(
    prober: &P,
    paths: &[PathBuf],
    threads: usize,
) -> Vec<(PathBuf, Result<ProbedAudio>)> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    let threads = threads.max(1);
    let cursor = AtomicUsize::new(0);
    let results: Mutex<Vec<(PathBuf, Result<ProbedAudio>)>> =
        Mutex::new(Vec::with_capacity(paths.len()));

    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let idx = cursor.fetch_add(1, Ordering::Relaxed);
                if idx >= paths.len() {
                    break;
                }
                let path = &paths[idx];
                let res = prober.probe(path);
                results.lock().unwrap().push((path.clone(), res));
            });
        }
    });

    let mut out = results.into_inner().unwrap();
    // Restore probe order so enrichment is deterministic.
    out.sort_by_key(|(p, _)| p.clone());
    out
}
