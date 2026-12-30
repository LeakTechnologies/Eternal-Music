//! Audio conversion through FFmpeg. The five reference encoders are retained;
//! FLAC is an owner-requested Eternal extension, not iTunes parity.
//!
//! The reference, installed iTunes 11.0.0.163, names five encoders in its own
//! shipped localisation table (`iTunes.Resources/en.lproj/Localizable.strings`,
//! SHA-256 `F29FE3F96BA3CC03F7BD8F8EF1B2F37CCC48AEDF1462DCFE48327634A8841369`):
//! AAC, Apple Lossless, MP3, AIFF and WAV. The same table names the bit rates,
//! sample rates and channel choices each encoder exposes. Those values are the
//! source of the validation below; anything the table does not support is
//! rejected with a reason rather than approximated.
//!
//! Encoding is a child process rather than the libavcodec API used by the
//! decoder. FFmpeg is already a runtime dependency of the library (probing and
//! decoding), the development environment stages its tools beside the
//! executable, and the command line keeps the muxer, resampler and tag writer
//! out of our address space. It is an implementation decision, not an
//! observed property of the original: the original encodes in-process. A future
//! single-file build can move the same settings onto libavcodec without changing
//! this module's public contract.
//!
//! What is deliberately not implemented yet: variable bit rate (the reference
//! has it for AAC and MP3), error correction for CD reads, and metadata that the
//! container cannot carry. Each is named in `docs/conversion-and-cd-import.md`
//! rather than guessed at here.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use anyhow::{anyhow, bail, Context, Result};

use crate::probe::{ProbedAudio, Prober};

/// The encoders the reference build offers. The display names and the "kind"
/// labels come from the reference's localisation table, so the library can
/// describe a converted file the way the original describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    Aac,
    AppleLossless,
    Mp3,
    Aiff,
    Wav,
    /// Eternal extension: lossless FLAC, beyond the reference encoder set.
    Flac,
}

impl Encoder {
    pub fn display_name(self) -> &'static str {
        match self {
            Encoder::Aac => "AAC",
            Encoder::AppleLossless => "Apple Lossless",
            Encoder::Mp3 => "MP3",
            Encoder::Aiff => "AIFF",
            Encoder::Wav => "WAV",
            Encoder::Flac => "FLAC",
        }
    }

    /// The library's "Kind" description for the produced file, taken from the
    /// reference build's own strings (`3301.012`, `3301.020`, `3301.032`,
    /// `3301.034`, `3301.035`).
    pub fn kind_label(self) -> &'static str {
        match self {
            Encoder::Aac => "AAC audio file",
            Encoder::AppleLossless => "Apple Lossless audio file",
            Encoder::Mp3 => "MPEG audio file",
            Encoder::Aiff => "AIFF audio file",
            Encoder::Wav => "WAV audio file",
            Encoder::Flac => "FLAC audio file",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Encoder::Aac | Encoder::AppleLossless => "m4a",
            Encoder::Mp3 => "mp3",
            Encoder::Aiff => "aiff",
            Encoder::Wav => "wav",
            Encoder::Flac => "flac",
        }
    }

    /// Whether the encoder takes a target bit rate. Lossless and PCM encoders
    /// do not.
    pub fn is_lossy(self) -> bool {
        matches!(self, Encoder::Aac | Encoder::Mp3)
    }

    /// Whether the container carries an embedded cover picture.
    ///
    /// MP4/M4A, MP3 and FLAC store an attached picture as a video stream, and
    /// copying that stream is what keeps a converted file's artwork instead of
    /// dropping it. WAV and AIFF are left alone: neither is a container the
    /// reference puts artwork in, and forcing an ID3 picture into them produces
    /// files other players do not read the same way.
    pub fn carries_artwork(self) -> bool {
        matches!(
            self,
            Encoder::Aac | Encoder::AppleLossless | Encoder::Mp3 | Encoder::Flac
        )
    }
}

/// The channel choice the reference exposes for every encoder: automatic (leave
/// the source's layout), mono, or stereo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channels {
    Automatic,
    Mono,
    Stereo,
}

impl Channels {
    fn as_count(self) -> Option<u16> {
        match self {
            Channels::Automatic => None,
            Channels::Mono => Some(1),
            Channels::Stereo => Some(2),
        }
    }
}

/// One encoder configuration.
///
/// `sample_bits` applies to the PCM encoders only. The reference's PCM settings
/// offer Auto, 8-bit and 16-bit (`185.001` to `185.003`); Auto is not
/// implemented, so the PCM encoders require an explicit 8 or 16.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderSettings {
    pub encoder: Encoder,
    /// Required for AAC and MP3, rejected for the others.
    pub bitrate_kbps: Option<u32>,
    /// `None` leaves the source's rate alone, which is the reference's "Auto".
    pub sample_rate_hz: Option<u32>,
    pub channels: Channels,
    pub sample_bits: u16,
    /// libmp3lame's joint-stereo switch. The reference exposes Normal and Joint
    /// Stereo for MP3 (`189.001`, `189.002`); the default here is joint stereo,
    /// which is what the encoder does when the switch is not passed.
    pub joint_stereo: bool,
}

impl EncoderSettings {
    /// The AAC preset the reference labels "iTunes Plus" (`5003.002`), 256 kbps.
    /// The reference's default *selection* is not established by the retained
    /// evidence, so this is a starting point rather than a parity claim.
    pub fn aac_default() -> Self {
        Self {
            encoder: Encoder::Aac,
            bitrate_kbps: Some(256),
            sample_rate_hz: None,
            channels: Channels::Automatic,
            sample_bits: 16,
            joint_stereo: true,
        }
    }

    /// The MP3 preset the reference labels "Higher Quality (192 kbps)"
    /// (`3006.003`). As with AAC, the default selection is provisional.
    pub fn mp3_default() -> Self {
        Self {
            encoder: Encoder::Mp3,
            bitrate_kbps: Some(192),
            sample_rate_hz: None,
            channels: Channels::Automatic,
            sample_bits: 16,
            joint_stereo: true,
        }
    }

    pub fn lossless(encoder: Encoder) -> Self {
        Self {
            encoder,
            bitrate_kbps: None,
            sample_rate_hz: None,
            channels: Channels::Automatic,
            sample_bits: 16,
            joint_stereo: true,
        }
    }

    /// The MP3 bit rates named by the reference (`186.001` to `186.016`).
    pub const MP3_BITRATES: [u32; 16] = [
        16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];

    /// The MP3 sample rates named by the reference (`188.001` to `188.009`).
    pub const MP3_SAMPLE_RATES: [u32; 9] =
        [8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000];

    /// The PCM sample rates named by the reference (`3253.001` to `3253.010`).
    pub const PCM_SAMPLE_RATES: [u32; 10] = [
        8000, 11025, 11127, 16000, 22050, 22255, 24000, 32000, 44100, 48000,
    ];

    pub fn validate(&self) -> Result<()> {
        if self.encoder.is_lossy() {
            let bitrate = self
                .bitrate_kbps
                .ok_or_else(|| anyhow!("{} needs a bit rate", self.encoder.display_name()))?;
            if !(8..=320).contains(&bitrate) {
                bail!(
                    "{} bit rate {bitrate} kbps is outside the supported range",
                    self.encoder.display_name()
                );
            }
            if self.encoder == Encoder::Mp3 && !Self::MP3_BITRATES.contains(&bitrate) {
                bail!(
                    "MP3 bit rate {bitrate} kbps is not one the reference offers \
                     ({} values)",
                    Self::MP3_BITRATES.len()
                );
            }
        } else if self.bitrate_kbps.is_some() {
            bail!("{} has no bit-rate setting", self.encoder.display_name());
        }

        match self.encoder {
            // The reference's AAC and Apple Lossless settings expose "Auto" and
            // a rate list; the rate list itself is not in the retained strings,
            // so a non-Auto rate is refused rather than invented.
            Encoder::Aac | Encoder::AppleLossless | Encoder::Flac => {
                if self.sample_rate_hz.is_some() {
                    bail!(
                        "{} sample-rate selection is not implemented yet; leave it automatic",
                        self.encoder.display_name()
                    );
                }
            }
            Encoder::Mp3 => {
                if let Some(rate) = self.sample_rate_hz {
                    if !Self::MP3_SAMPLE_RATES.contains(&rate) {
                        bail!("MP3 sample rate {rate} Hz is not one the reference offers");
                    }
                }
            }
            Encoder::Aiff | Encoder::Wav => {
                if let Some(rate) = self.sample_rate_hz {
                    if !Self::PCM_SAMPLE_RATES.contains(&rate) {
                        bail!(
                            "{} sample rate {rate} Hz is not one the reference offers",
                            self.encoder.display_name()
                        );
                    }
                }
                if !matches!(self.sample_bits, 8 | 16) {
                    bail!(
                        "{} sample size {} is not one the reference offers (8 or 16 bit)",
                        self.encoder.display_name(),
                        self.sample_bits
                    );
                }
            }
        }
        Ok(())
    }

    /// The encoder-specific output options, without paths. Kept separate so the
    /// argument list is checkable without running FFmpeg.
    fn codec_args(&self) -> Result<Vec<OsString>> {
        let mut args: Vec<OsString> = Vec::new();
        match self.encoder {
            Encoder::Aac => {
                args.extend(["-c:a".into(), "aac".into()]);
                args.extend([
                    "-b:a".into(),
                    format!("{}k", self.bitrate_kbps.unwrap_or(256)).into(),
                ]);
                args.extend(["-movflags".into(), "+faststart".into()]);
            }
            Encoder::Flac => {
                // Leave sample format, rate and channels automatic: do not force 16-bit.
                args.extend(["-c:a".into(), "flac".into()]);
            }
            Encoder::AppleLossless => {
                args.extend(["-c:a".into(), "alac".into()]);
                args.extend(["-movflags".into(), "+faststart".into()]);
            }
            Encoder::Mp3 => {
                args.extend(["-c:a".into(), "libmp3lame".into()]);
                args.extend([
                    "-b:a".into(),
                    format!("{}k", self.bitrate_kbps.unwrap_or(192)).into(),
                ]);
                args.extend([
                    "-joint_stereo".into(),
                    if self.joint_stereo { "1" } else { "0" }.into(),
                ]);
            }
            Encoder::Aiff => {
                let codec = if self.sample_bits == 8 {
                    "pcm_s8"
                } else {
                    "pcm_s16be"
                };
                args.extend(["-c:a".into(), codec.into()]);
            }
            Encoder::Wav => {
                let codec = if self.sample_bits == 8 {
                    "pcm_u8"
                } else {
                    "pcm_s16le"
                };
                args.extend(["-c:a".into(), codec.into()]);
            }
        }
        if let Some(channels) = self.channels.as_count() {
            args.extend(["-ac".into(), channels.to_string().into()]);
        }
        if let Some(rate) = self.sample_rate_hz {
            args.extend(["-ar".into(), rate.to_string().into()]);
        }
        Ok(args)
    }
}

/// Tags written onto the converted file. The source's own tags are copied first
/// (`-map_metadata 0`), then these override the fields they name, which is what
/// the reference does when a converted file inherits the library's metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    /// A cover to embed, when the container can hold one. This is the *rip*
    /// path: a disc has no embedded picture, so the archive's image is written
    /// into the copy instead. A source that already carries one keeps its own
    /// unless a picture is named here.
    pub artwork: Option<PathBuf>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<i32>,
    pub track_number: Option<u32>,
    pub track_total: Option<u32>,
    pub disc_number: Option<u32>,
    pub disc_total: Option<u32>,
    /// Additional metadata pairs, such as MusicBrainz identities and Eternal
    /// import provenance. Keys are passed through to the container unchanged.
    pub extra: Vec<(String, String)>,
}

impl Tags {
    fn pairs(&self) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        let mut push = |key: &str, value: &Option<String>| {
            if let Some(value) = value {
                pairs.push((key.to_string(), value.clone()));
            }
        };
        push("title", &self.title);
        push("artist", &self.artist);
        push("album", &self.album);
        push("album_artist", &self.album_artist);
        push("genre", &self.genre);
        push("comment", &self.comment);
        if let Some(year) = self.year {
            pairs.push(("date".to_string(), year.to_string()));
        }
        if let Some(number) = self.track_number {
            pairs.push(("track".to_string(), numbered(number, self.track_total)));
        }
        if let Some(number) = self.disc_number {
            pairs.push(("disc".to_string(), numbered(number, self.disc_total)));
        }
        pairs.extend(
            self.extra
                .iter()
                .filter(|(key, value)| !key.trim().is_empty() && !value.trim().is_empty())
                .cloned(),
        );
        pairs
    }
}

fn numbered(number: u32, total: Option<u32>) -> String {
    match total {
        Some(total) if total > 0 => format!("{number}/{total}"),
        _ => number.to_string(),
    }
}

/// The result of one conversion. `audio` is present when a probe backend was
/// available, so a caller without FFprobe can still use the path.
#[derive(Debug, Clone)]
pub struct Converted {
    pub path: PathBuf,
    pub audio: Option<ProbedAudio>,
}

/// Locates `ffmpeg` the same way the prober locates `ffprobe`: an explicit
/// override, then PATH, then the directory the build already points at.
pub fn locate_ffmpeg() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("ETERNAL_FFMPEG") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(prober) = std::env::var("ETERNAL_FFPROBE") {
        let sibling = PathBuf::from(prober).with_file_name(exe_name("ffmpeg"));
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe_name("ffmpeg"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(dir) = std::env::var_os("FFMPEG_DIR") {
        for leaf in [format!("bin/{}", exe_name("ffmpeg")), exe_name("ffmpeg")] {
            let candidate = PathBuf::from(&dir).join(leaf);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn exe_name(stem: &str) -> String {
    if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem.to_string()
    }
}

/// Runs conversions and verifies their output.
pub struct Converter {
    ffmpeg: PathBuf,
    prober: Option<Box<dyn Prober>>,
}

impl Converter {
    pub fn discover() -> Result<Self> {
        let ffmpeg = locate_ffmpeg()
            .ok_or_else(|| anyhow!("ffmpeg not found; set ETERNAL_FFMPEG or add it to PATH"))?;
        Ok(Self {
            ffmpeg,
            prober: crate::probe::FfprobeBackend::discover()
                .ok()
                .map(|backend| Box::new(backend) as Box<dyn Prober>),
        })
    }

    /// A converter with an explicit FFmpeg and no probe verification. Tests and
    /// callers that already own a prober use the constructors below.
    pub fn with_paths(ffmpeg: PathBuf, prober: Option<Box<dyn Prober>>) -> Self {
        Self { ffmpeg, prober }
    }

    pub fn ffmpeg(&self) -> &Path {
        &self.ffmpeg
    }

    /// Converts `source` into `dest_dir` under the source's file stem.
    ///
    /// The output never replaces an existing file: the reference keeps the older
    /// file and adds a number (`Name 1.m4a`). The conversion is written to a
    /// temporary sibling first, so a failed run leaves neither a truncated file
    /// nor a library entry. With a prober available the result must probe, and
    /// its duration must agree with the source's within a small tolerance.
    pub fn convert(
        &self,
        source: &Path,
        dest_dir: &Path,
        settings: &EncoderSettings,
        tags: &Tags,
    ) -> Result<Converted> {
        settings.validate()?;
        let metadata =
            std::fs::metadata(source).with_context(|| format!("reading {}", source.display()))?;
        if !metadata.is_file() {
            bail!("{} is not a file", source.display());
        }
        std::fs::create_dir_all(dest_dir)
            .with_context(|| format!("creating {}", dest_dir.display()))?;

        let stem = source
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .filter(|stem| !stem.is_empty())
            .ok_or_else(|| anyhow!("{} has no file name", source.display()))?;
        let extension = settings.encoder.extension();
        let final_path = unique_output_path(dest_dir, &stem, extension);
        let temp_path = temp_output_path(dest_dir, &stem, extension);

        // A named cover is a second input, and it replaces whatever picture the
        // source carries: a disc has none, and a conversion asked to use the
        // archive's image should use that one. It has to be declared beside the
        // source, before any output option, or FFmpeg applies the mapping to the
        // wrong file.
        let named_cover = tags
            .artwork
            .as_deref()
            .filter(|_| settings.encoder.carries_artwork());
        let mut args: Vec<OsString> = vec![
            "-nostdin".into(),
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-y".into(),
            "-i".into(),
            source.as_os_str().to_owned(),
        ];
        if let Some(cover) = named_cover {
            args.push("-i".into());
            args.push(cover.as_os_str().to_owned());
        }
        args.extend(["-map".into(), "0:a:0".into()]);
        if settings.encoder.carries_artwork() {
            // The cover is a video stream with an `attached_pic` disposition.
            // `-c:v copy` keeps it byte for byte rather than re-encoding a
            // picture, and the `?` makes a source without one a no-op instead
            // of a failure. Stripping it with `-vn` is what used to make a
            // converted copy lose the artwork its source carried.
            let picture = if named_cover.is_some() {
                "1:v:0"
            } else {
                "0:v:0?"
            };
            args.extend([
                "-map".into(),
                picture.into(),
                "-c:v".into(),
                "copy".into(),
                "-disposition:v:0".into(),
                "attached_pic".into(),
            ]);
        } else {
            args.push("-vn".into());
        }
        args.extend(settings.codec_args()?);
        args.extend(["-map_metadata".into(), "0".into()]);
        for (key, value) in tags.pairs() {
            args.push("-metadata".into());
            args.push(format!("{key}={value}").into());
        }
        args.push(temp_path.as_os_str().to_owned());

        let output = command(&self.ffmpeg)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .with_context(|| format!("running {}", self.ffmpeg.display()))?;

        if !output.status.success() {
            let _ = std::fs::remove_file(&temp_path);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let message = stderr.trim();
            let message = if message.len() > 1600 {
                &message[message.len() - 1600..]
            } else {
                message
            };
            bail!(
                "converting {} failed ({}){}",
                source.display(),
                output.status,
                if message.is_empty() {
                    String::new()
                } else {
                    format!(": {message}")
                }
            );
        }

        let size = std::fs::metadata(&temp_path)
            .map(|meta| meta.len())
            .unwrap_or(0);
        if size == 0 {
            let _ = std::fs::remove_file(&temp_path);
            bail!("converting {} produced an empty file", source.display());
        }

        std::fs::rename(&temp_path, &final_path).with_context(|| {
            format!("moving {} to {}", temp_path.display(), final_path.display())
        })?;

        let audio = match &self.prober {
            Some(prober) => match prober.probe(&final_path) {
                Ok(audio) => {
                    if let Ok(source_audio) = prober.probe(source) {
                        if source_audio.duration_ms > 0 && audio.duration_ms > 0 {
                            let expected = source_audio.duration_ms;
                            let actual = audio.duration_ms;
                            let tolerance = (expected / 50).max(2000);
                            let difference = expected.abs_diff(actual);
                            if difference > tolerance {
                                let _ = std::fs::remove_file(&final_path);
                                bail!(
                                    "converted duration {actual} ms does not match the source's \
                                     {expected} ms"
                                );
                            }
                        }
                    }
                    Some(audio)
                }
                Err(error) => {
                    let _ = std::fs::remove_file(&final_path);
                    return Err(error)
                        .context(format!("verifying the converted {}", final_path.display()));
                }
            },
            None => None,
        };

        if settings.encoder == Encoder::Flac {
            if let Err(error) = ensure_flac_seektable(&final_path) {
                eprintln!(
                    "[encode] FLAC written without a seek table for {}: {error:#}",
                    final_path.display()
                );
            }
        }

        Ok(Converted {
            path: final_path,
            audio,
        })
    }
}

/// Locate ffprobe next to the converter or where the probe module expects it.
fn locate_ffprobe() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("ETERNAL_FFPROBE") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(explicit) = std::env::var("ETERNAL_FFMPEG") {
        let sibling = PathBuf::from(explicit).with_file_name(exe_name("ffprobe"));
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe_name("ffprobe"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(dir) = std::env::var_os("FFMPEG_DIR") {
        for leaf in [format!("bin/{}", exe_name("ffprobe")), exe_name("ffprobe")] {
            let candidate = PathBuf::from(&dir).join(leaf);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Add a FLAC seek table when FFmpeg omitted one.
///
/// The FLAC muxer writes STREAMINFO, comments and pictures but no SEEKTABLE.
/// ExoPlayer can play that stream but cannot seek it, so the mobile scrubber and
/// Previous restart silently do nothing. The table is derived from ffprobe's
/// frame positions; the audio bytes and every other metadata block are kept
/// unchanged.
fn flac_missing_seektable(path: &Path) -> Result<bool> {
    let bytes = std::fs::read(path)?;
    if bytes.get(..4) != Some(b"fLaC") {
        return Ok(false);
    }
    let Some((blocks, _)) = flac_blocks(&bytes) else {
        return Ok(false);
    };
    Ok(!blocks.iter().any(|(kind, _)| *kind == 3))
}

/// Serialize repairs across playback, streaming and import threads. The fast
/// path stays lock-free; only a file that actually needs a rebuild waits.
static SEEKTABLE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub fn ensure_flac_seektable(path: &Path) -> Result<bool> {
    if !flac_missing_seektable(path)? {
        return Ok(false);
    }
    let _guard = SEEKTABLE_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !flac_missing_seektable(path)? {
        return Ok(false);
    }
    let bytes = std::fs::read(path)?;
    let Some(ffprobe) = locate_ffprobe() else {
        return Ok(false);
    };
    let output = command(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=sample_rate:frame=pts_time,duration_time,pkt_pos",
            "-of",
            "json",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .with_context(|| format!("running {} for {}", ffprobe.display(), path.display()))?;
    if !output.status.success() {
        bail!(
            "ffprobe could not read {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let sample_rate = value
        .get("streams")
        .and_then(serde_json::Value::as_array)
        .and_then(|streams| streams.first())
        .and_then(|stream| stream.get("sample_rate"))
        .and_then(json_u64)
        .map(|rate| rate as u32)
        .or_else(|| flac_sample_rate(&bytes))
        .unwrap_or(44_100);
    let Some(frames) = value.get("frames").and_then(serde_json::Value::as_array) else {
        return Ok(false);
    };
    let Some(audio_start) = frames
        .first()
        .and_then(|frame| frame.get("pkt_pos"))
        .and_then(json_u64)
    else {
        return Ok(false);
    };
    let mut points = Vec::<(u64, u64, u16)>::new();
    let mut last_sample = 0u64;
    let interval = u64::from(sample_rate).saturating_mul(10);
    for frame in frames {
        let Some(sample_time) = frame.get("pts_time").and_then(json_f64) else {
            continue;
        };
        let Some(duration) = frame.get("duration_time").and_then(json_f64) else {
            continue;
        };
        let Some(position) = frame.get("pkt_pos").and_then(json_u64) else {
            continue;
        };
        if position < audio_start {
            continue;
        }
        let sample = (sample_time.max(0.0) * f64::from(sample_rate)).round() as u64;
        let frame_samples = (duration * f64::from(sample_rate))
            .round()
            .clamp(1.0, 65_535.0) as u16;
        if points.is_empty() || sample.saturating_sub(last_sample) >= interval {
            points.push((sample, position - audio_start, frame_samples));
            last_sample = sample;
        }
    }
    if points.is_empty() {
        return Ok(false);
    }

    let Some((blocks, original_audio_start)) = flac_blocks(&bytes) else {
        return Ok(false);
    };
    let mut with_seektable = Vec::<(u8, Vec<u8>)>::new();
    let seektable = points
        .iter()
        .flat_map(|(sample, offset, frame_samples)| {
            let mut point = [0u8; 18];
            point[..8].copy_from_slice(&sample.to_be_bytes());
            point[8..16].copy_from_slice(&offset.to_be_bytes());
            point[16..].copy_from_slice(&frame_samples.to_be_bytes());
            point
        })
        .collect::<Vec<_>>();
    for (kind, data) in blocks {
        if kind != 3 {
            with_seektable.push((kind, data));
        }
        if kind == 0 {
            with_seektable.push((3, seektable.clone()));
        }
    }
    if !with_seektable.iter().any(|(kind, _)| *kind == 3) {
        return Ok(false);
    }

    let mut rebuilt = Vec::with_capacity(bytes.len() + seektable.len() + 4);
    rebuilt.extend_from_slice(b"fLaC");
    for (index, (kind, data)) in with_seektable.iter().enumerate() {
        let last = index + 1 == with_seektable.len();
        rebuilt.push(kind | if last { 0x80 } else { 0 });
        rebuilt.extend_from_slice(&[
            ((data.len() >> 16) & 0xff) as u8,
            ((data.len() >> 8) & 0xff) as u8,
            (data.len() & 0xff) as u8,
        ]);
        rebuilt.extend_from_slice(data);
    }
    rebuilt.extend_from_slice(&bytes[original_audio_start..]);

    let temporary = path.with_file_name(format!(
        ".{}.eternal-seektable",
        path.file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_else(|| "track".into())
    ));
    std::fs::write(&temporary, rebuilt)?;
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error).with_context(|| format!("replacing {}", path.display()));
    }
    Ok(true)
}

/// Copy FLAC metadata blocks that FFmpeg's FLAC muxer does not write (such as
/// CUESHEET and APPLICATION) from the source into the rewritten temporary file.
///
/// The rewritten file is only replaced after this succeeds; STREAMINFO,
/// VORBIS_COMMENT and PICTURE come from the rewritten file so artwork edits and
/// tag updates stay authoritative. The audio bitstream is kept verbatim.
pub fn preserve_flac_metadata_blocks(source: &Path, rewritten: &Path) -> Result<bool> {
    let original = std::fs::read(source)?;
    let output = std::fs::read(rewritten)?;
    if original.get(..4) != Some(b"fLaC") || output.get(..4) != Some(b"fLaC") {
        return Ok(false);
    }
    let Some((source_blocks, _)) = flac_blocks(&original) else {
        return Ok(false);
    };
    let Some((output_blocks, audio_start)) = flac_blocks(&output) else {
        return Ok(false);
    };
    let Some(streaminfo) = output_blocks.iter().find(|(kind, _)| *kind == 0).cloned() else {
        return Ok(false);
    };

    let mut merged = Vec::new();
    merged.push(streaminfo);
    // APPLICATION, SEEKTABLE, unknown/application-specific blocks first.
    for (kind, data) in &source_blocks {
        if matches!(*kind, 2 | 3) || *kind >= 7 {
            merged.push((*kind, data.clone()));
        }
    }
    // Tags and pictures come from the rewritten file.
    for (kind, data) in &output_blocks {
        if *kind == 4 {
            merged.push((*kind, data.clone()));
        }
    }
    // CUESHEET sits after comments and before pictures.
    for (kind, data) in &source_blocks {
        if *kind == 5 {
            merged.push((*kind, data.clone()));
        }
    }
    for (kind, data) in &output_blocks {
        if *kind == 6 {
            merged.push((*kind, data.clone()));
        }
    }
    // Preserve padding last; use rewritten padding only when the source had none.
    for (kind, data) in &source_blocks {
        if *kind == 1 {
            merged.push((*kind, data.clone()));
        }
    }
    if !source_blocks.iter().any(|(kind, _)| *kind == 1) {
        for (kind, data) in &output_blocks {
            if *kind == 1 {
                merged.push((*kind, data.clone()));
            }
        }
    }

    let mut rebuilt = Vec::with_capacity(output.len());
    rebuilt.extend_from_slice(b"fLaC");
    for (index, (kind, data)) in merged.iter().enumerate() {
        let last = index + 1 == merged.len();
        rebuilt.push(kind | if last { 0x80 } else { 0 });
        rebuilt.extend_from_slice(&[
            ((data.len() >> 16) & 0xff) as u8,
            ((data.len() >> 8) & 0xff) as u8,
            (data.len() & 0xff) as u8,
        ]);
        rebuilt.extend_from_slice(data);
    }
    rebuilt.extend_from_slice(&output[audio_start..]);
    std::fs::write(rewritten, rebuilt)?;
    Ok(true)
}

fn json_u64(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
}

fn json_f64(value: &serde_json::Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
}

fn flac_sample_rate(bytes: &[u8]) -> Option<u32> {
    let (blocks, _) = flac_blocks(bytes)?;
    let streaminfo = blocks.iter().find(|(kind, _)| *kind == 0)?.1.as_slice();
    if streaminfo.len() < 13 {
        return None;
    }
    Some(
        (u32::from(streaminfo[10]) << 12)
            | (u32::from(streaminfo[11]) << 4)
            | (u32::from(streaminfo[12]) >> 4),
    )
}

fn flac_blocks(bytes: &[u8]) -> Option<(Vec<(u8, Vec<u8>)>, usize)> {
    if bytes.get(..4)? != b"fLaC" {
        return None;
    }
    let mut offset = 4;
    let mut blocks = Vec::new();
    loop {
        let header = *bytes.get(offset)?;
        let length = (usize::from(*bytes.get(offset + 1)?) << 16)
            | (usize::from(*bytes.get(offset + 2)?) << 8)
            | usize::from(*bytes.get(offset + 3)?);
        let start = offset + 4;
        let data = bytes.get(start..start + length)?.to_vec();
        blocks.push((header & 0x7f, data));
        offset = start + length;
        if header & 0x80 != 0 {
            break;
        }
    }
    Some((blocks, offset))
}

fn command(exe: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(exe);
    // A windowed application must not flash a console for each conversion.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The reference keeps an existing file and adds ` 1`, ` 2`, ... to the name.
/// This helper is exposed for tests and for callers that want to show the
/// destination before the conversion runs.
pub fn unique_output_path(dest_dir: &Path, stem: &str, extension: &str) -> PathBuf {
    let first = dest_dir.join(format!("{stem}.{extension}"));
    if !first.exists() {
        return first;
    }
    for number in 1..=9999 {
        let candidate = dest_dir.join(format!("{stem} {number}.{extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dest_dir.join(format!("{stem} 10000.{extension}"))
}

fn temp_output_path(dest_dir: &Path, stem: &str, extension: &str) -> PathBuf {
    dest_dir.join(format!(
        ".{stem}.{}.{}.part.{extension}",
        std::process::id(),
        monotonic_counter()
    ))
}

fn monotonic_counter() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_encoder_names_its_reference_extension_and_kind() {
        let cases = [
            (Encoder::Aac, "m4a", "AAC audio file"),
            (Encoder::AppleLossless, "m4a", "Apple Lossless audio file"),
            (Encoder::Mp3, "mp3", "MPEG audio file"),
            (Encoder::Aiff, "aiff", "AIFF audio file"),
            (Encoder::Wav, "wav", "WAV audio file"),
        ];
        for (encoder, extension, kind) in cases {
            assert_eq!(encoder.extension(), extension);
            assert_eq!(encoder.kind_label(), kind);
        }
    }

    #[test]
    fn mp3_bit_rates_are_the_reference_list() {
        assert_eq!(EncoderSettings::MP3_BITRATES[0], 16);
        assert_eq!(*EncoderSettings::MP3_BITRATES.last().unwrap(), 320);
        assert_eq!(EncoderSettings::MP3_BITRATES.len(), 16);
    }

    #[test]
    fn aac_requires_a_bit_rate_and_rejects_one_for_lossless() {
        let mut settings = EncoderSettings::aac_default();
        assert!(settings.validate().is_ok());
        settings.bitrate_kbps = None;
        assert!(settings.validate().is_err());
        assert!(EncoderSettings::lossless(Encoder::AppleLossless)
            .validate()
            .is_ok());
        let mut lossless = EncoderSettings::lossless(Encoder::AppleLossless);
        lossless.bitrate_kbps = Some(256);
        assert!(lossless.validate().is_err());
    }

    #[test]
    fn mp3_rejects_bit_rates_the_reference_does_not_list() {
        let mut settings = EncoderSettings::mp3_default();
        settings.bitrate_kbps = Some(100);
        assert!(settings.validate().is_err());
        settings.bitrate_kbps = Some(160);
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn pcm_accepts_only_eight_or_sixteen_bits() {
        let mut settings = EncoderSettings::lossless(Encoder::Wav);
        settings.sample_bits = 24;
        assert!(settings.validate().is_err());
        settings.sample_bits = 8;
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn non_automatic_aac_sample_rate_is_refused_with_a_reason() {
        let mut settings = EncoderSettings::aac_default();
        settings.sample_rate_hz = Some(44100);
        let error = settings.validate().unwrap_err().to_string();
        assert!(error.contains("not implemented"));
    }

    #[test]
    fn codec_arguments_name_the_encoder_and_its_settings() {
        let args = EncoderSettings::aac_default().codec_args().unwrap();
        let text: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(text.windows(2).any(|pair| pair == ["-c:a", "aac"]));
        assert!(text.windows(2).any(|pair| pair == ["-b:a", "256k"]));

        let mp3 = EncoderSettings::mp3_default().codec_args().unwrap();
        let text: Vec<String> = mp3
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(text.windows(2).any(|pair| pair == ["-c:a", "libmp3lame"]));
        assert!(text.windows(2).any(|pair| pair == ["-joint_stereo", "1"]));

        let wav = EncoderSettings::lossless(Encoder::Wav)
            .codec_args()
            .unwrap();
        let text: Vec<String> = wav
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(text.windows(2).any(|pair| pair == ["-c:a", "pcm_s16le"]));

        let aiff = EncoderSettings::lossless(Encoder::Aiff)
            .codec_args()
            .unwrap();
        let text: Vec<String> = aiff
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(text.windows(2).any(|pair| pair == ["-c:a", "pcm_s16be"]));
    }

    #[test]
    fn channel_choice_only_appears_when_it_is_not_automatic() {
        let mut settings = EncoderSettings::aac_default();
        assert!(!settings
            .codec_args()
            .unwrap()
            .iter()
            .any(|arg| arg == "-ac"));
        settings.channels = Channels::Mono;
        let args = settings.codec_args().unwrap();
        assert!(args.windows(2).any(|pair| pair == ["-ac", "1"]));
    }

    #[test]
    fn tags_become_numbered_pairs() {
        let tags = Tags {
            title: Some("Song".into()),
            year: Some(1999),
            track_number: Some(3),
            track_total: Some(12),
            disc_number: Some(1),
            disc_total: None,
            ..Tags::default()
        };
        let pairs = tags.pairs();
        assert!(pairs.contains(&("title".into(), "Song".into())));
        assert!(pairs.contains(&("date".into(), "1999".into())));
        assert!(pairs.contains(&("track".into(), "3/12".into())));
        assert!(pairs.contains(&("disc".into(), "1".into())));
    }

    #[test]
    fn import_identities_are_written_as_extra_pairs() {
        let tags = Tags {
            extra: vec![
                ("MUSICBRAINZ_TRACKID".into(), "recording".into()),
                ("ETERNAL_SOURCE".into(), "CD".into()),
                ("".into(), "ignored".into()),
                ("EMPTY".into(), " ".into()),
            ],
            ..Tags::default()
        };
        let pairs = tags.pairs();
        assert!(pairs.contains(&("MUSICBRAINZ_TRACKID".into(), "recording".into())));
        assert!(pairs.contains(&("ETERNAL_SOURCE".into(), "CD".into())));
        assert!(!pairs.iter().any(|(key, _)| key == "EMPTY"));
    }

    #[test]
    fn an_existing_file_is_never_replaced() {
        let dir = temp_dir("unique");
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique_output_path(&dir, "Song", "m4a");
        assert_eq!(first.file_name().unwrap(), "Song.m4a");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_output_path(&dir, "Song", "m4a");
        assert_eq!(second.file_name().unwrap(), "Song 1.m4a");
        std::fs::write(&second, b"x").unwrap();
        let third = unique_output_path(&dir, "Song", "m4a");
        assert_eq!(third.file_name().unwrap(), "Song 2.m4a");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn flac_bytes(blocks: &[(u8, Vec<u8>)], audio: &[u8]) -> Vec<u8> {
        let mut bytes = b"fLaC".to_vec();
        for (index, (kind, data)) in blocks.iter().enumerate() {
            let last = index + 1 == blocks.len();
            bytes.push(kind | if last { 0x80 } else { 0 });
            bytes.extend_from_slice(&[
                ((data.len() >> 16) & 0xff) as u8,
                ((data.len() >> 8) & 0xff) as u8,
                (data.len() & 0xff) as u8,
            ]);
            bytes.extend_from_slice(data);
        }
        bytes.extend_from_slice(audio);
        bytes
    }

    #[test]
    fn artwork_rewrite_keeps_cuesheet_application_seektable_and_padding() {
        let dir = temp_dir("flac-metadata");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.flac");
        let rewritten = dir.join("rewritten.flac");
        let original = flac_bytes(
            &[
                (0, vec![0; 34]),
                (2, b"application".to_vec()),
                (3, vec![7; 18]),
                (4, b"old-comment".to_vec()),
                (5, b"cuesheet".to_vec()),
                (6, b"old-picture".to_vec()),
                (1, vec![0; 4]),
            ],
            b"OLD-AUDIO",
        );
        let output = flac_bytes(
            &[
                (0, vec![0; 34]),
                (4, b"new-comment".to_vec()),
                (6, b"new-picture".to_vec()),
            ],
            b"NEW-AUDIO",
        );
        std::fs::write(&source, original).unwrap();
        std::fs::write(&rewritten, output).unwrap();
        assert!(preserve_flac_metadata_blocks(&source, &rewritten).unwrap());
        let bytes = std::fs::read(&rewritten).unwrap();
        let (blocks, audio_start) = flac_blocks(&bytes).unwrap();
        assert_eq!(
            blocks.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(),
            vec![0, 2, 3, 4, 5, 6, 1]
        );
        assert_eq!(blocks[1].1, b"application");
        assert_eq!(blocks[2].1, vec![7; 18]);
        assert_eq!(blocks[3].1, b"new-comment");
        assert_eq!(blocks[4].1, b"cuesheet");
        assert_eq!(blocks[5].1, b"new-picture");
        assert_eq!(blocks[6].1, vec![0; 4]);
        assert_eq!(&bytes[audio_start..], b"NEW-AUDIO");
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "eternal-encode-{name}-{}-{}",
            std::process::id(),
            monotonic_counter()
        ));
        dir
    }
}
