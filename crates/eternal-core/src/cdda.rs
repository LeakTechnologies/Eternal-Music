//! Audio CD table of contents and extraction, without any platform calls.
//!
//! Windows supplies the TOC as the `CDROM_TOC` structure: a big-endian length
//! that excludes its own two bytes, the first and last track numbers, then
//! eight-byte descriptors whose four-byte address is reserved/minute/second/frame
//! in binary (not BCD). That structure is
//! parsed here so the platform layer only moves bytes; the rules that decide
//! which tracks are audio, where they begin, and how long they are stay in the
//! shared core and are covered by tests without a drive.
//!
//! The reader contract supplies 2352-byte sectors of little-endian stereo PCM,
//! as observed from Windows IOCTL_CDROM_RAW_READ. Extraction writes those bytes
//! unchanged to a canonical 44.1 kHz/16-bit/stereo WAV. A real sample matched the
//! owner's independent iTunes AAC import at correlation 0.99976 when interpreted
//! little-endian; byte-swapping destroyed that agreement. Error correction and
//! secure ripping are not claimed.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};

/// Bytes in one raw CD-DA sector.
pub const RAW_SECTOR_BYTES: usize = 2352;
/// Stereo frames in one raw sector (2352 / 4).
pub const FRAMES_PER_SECTOR: u32 = 588;
/// CD frames (sectors) per second.
pub const FRAMES_PER_SECOND: u32 = 75;
/// A CD-Extra data track begins this many frames after the audio session ends.
/// This gap belongs to the data session, not to the preceding audio track.
pub const AUDIO_SESSION_END_PADDING: u32 = 11_400;
pub const SAMPLE_RATE: u32 = 44_100;
pub const CHANNELS: u16 = 2;
pub const BITS_PER_SAMPLE: u16 = 16;

/// A decoded minute/second/frame address. Windows basic TOCs use binary values;
/// `from_bcd` is for explicitly BCD-encoded sources only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Msf {
    pub minute: u8,
    pub second: u8,
    pub frame: u8,
}

impl Msf {
    pub fn from_binary(bytes: [u8; 3]) -> Result<Self> {
        let [minute, second, frame] = bytes;
        anyhow::ensure!(
            second < 60 && frame < 75,
            "invalid binary MSF {minute}:{second}:{frame}"
        );
        Ok(Self {
            minute,
            second,
            frame,
        })
    }

    pub fn from_bcd(bytes: [u8; 3]) -> Result<Self> {
        let minute = bcd(bytes[0]).ok_or_else(|| anyhow!("TOC minute 0x{:02X}", bytes[0]))?;
        let second = bcd(bytes[1]).ok_or_else(|| anyhow!("TOC second 0x{:02X}", bytes[1]))?;
        let frame = bcd(bytes[2]).ok_or_else(|| anyhow!("TOC frame 0x{:02X}", bytes[2]))?;
        if second > 59 {
            bail!("TOC second {second} is out of range");
        }
        if frame > 74 {
            bail!("TOC frame {frame} is out of range");
        }
        Ok(Self {
            minute,
            second,
            frame,
        })
    }

    /// Absolute MSF frame address, including the 150-frame lead-in offset.
    pub fn to_absolute_frame(self) -> u32 {
        (u32::from(self.minute) * 60 + u32::from(self.second)) * FRAMES_PER_SECOND
            + u32::from(self.frame)
    }

    /// Logical sector zero is absolute MSF 00:02:00.
    pub fn to_lba(self) -> Result<u32> {
        self.to_absolute_frame()
            .checked_sub(150)
            .ok_or_else(|| anyhow!("track address precedes sector zero"))
    }

    pub fn seconds(self) -> f64 {
        f64::from(self.to_absolute_frame()) / f64::from(FRAMES_PER_SECOND)
    }
}

fn bcd(byte: u8) -> Option<u8> {
    let high = byte >> 4;
    let low = byte & 0x0F;
    if high > 9 || low > 9 {
        return None;
    }
    Some(high * 10 + low)
}

/// One entry in the disc's table of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdTrack {
    pub number: u8,
    /// False for a data track. The control nibble's bit 2 marks data, so audio
    /// is the absence of that bit.
    pub audio: bool,
    pub start_lba: u32,
    /// Length in frames, excluding the next track's start.
    pub length_lba: u32,
}

impl CdTrack {
    pub fn duration_seconds(&self) -> f64 {
        f64::from(self.length_lba) / f64::from(FRAMES_PER_SECOND)
    }

    pub fn end_lba(&self) -> u32 {
        self.start_lba + self.length_lba
    }
}

/// The whole disc, as the drive reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdToc {
    pub first_track: u8,
    pub last_track: u8,
    pub leadout_lba: u32,
    pub tracks: Vec<CdTrack>,
}

impl CdToc {
    /// Parses the `CDROM_TOC` buffer the platform layer returns.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 4 {
            bail!("TOC is {} bytes, shorter than its header", bytes.len());
        }
        // The Windows structure's `Length` counts the data after itself, not
        // including its own two bytes: the documented contract, corroborated by
        // a drive that reported 18 for a first/last pair and two descriptors.
        let declared = usize::from(u16::from_be_bytes([bytes[0], bytes[1]]));
        if declared < 2 {
            bail!("TOC declares {declared} bytes");
        }
        let total = declared + 2;
        if total > bytes.len() {
            bail!(
                "TOC declares {declared} bytes but only {} were returned",
                bytes.len()
            );
        }
        if (declared - 2) % 8 != 0 {
            bail!("TOC declares {declared} bytes, which is not two bytes plus whole descriptors");
        }
        let first_track = bytes[2];
        let last_track = bytes[3];

        let mut tracks: Vec<CdTrack> = Vec::new();
        let mut leadout: Option<u32> = None;
        let mut offset = 4;
        while offset + 8 <= total {
            let descriptor = &bytes[offset..offset + 8];
            offset += 8;
            let control = descriptor[1] & 0x0F;
            let number = descriptor[2];
            if number == 0 || (0xA0..=0xA2).contains(&number) {
                continue;
            }
            let address = Msf::from_binary([descriptor[5], descriptor[6], descriptor[7]])
                .with_context(|| format!("TOC descriptor for track {number:#04X}"))?
                .to_lba()?;
            match number {
                // Padding in the fixed-size Windows structure.
                0 => continue,
                // Optional disc-level entries (first track, last track, media
                // catalogue number) that the basic TOC does not carry. They are
                // not tracks and must not be mistaken for one.
                0xA0..=0xA2 => continue,
                0xAA => leadout = Some(address),
                _ => {
                    if !(1..=99).contains(&number) {
                        bail!("TOC carries track number {number}");
                    }
                    tracks.push(CdTrack {
                        number,
                        audio: control & 0x04 == 0,
                        start_lba: address,
                        length_lba: 0,
                    });
                }
            }
        }

        let leadout_lba = leadout.ok_or_else(|| anyhow!("TOC has no lead-out entry"))?;
        if tracks.is_empty() {
            bail!("TOC has no tracks");
        }
        tracks.sort_by_key(|track| track.number);
        for pair in tracks.windows(2) {
            if pair[0].number == pair[1].number {
                bail!("TOC repeats track {}", pair[0].number);
            }
        }
        for index in 0..tracks.len() {
            let start = tracks[index].start_lba;
            let end = match tracks.get(index + 1) {
                // A CD-Extra data track is preceded by the data session's
                // lead-out. That gap is not part of the last audio track, so
                // do not ask the drive for it as CD-DA.
                Some(next) if tracks[index].audio && !next.audio => {
                    next.start_lba.saturating_sub(AUDIO_SESSION_END_PADDING)
                }
                Some(next) => next.start_lba,
                None => leadout_lba,
            };
            if end <= start {
                bail!(
                    "TOC track {} starts at {start} but ends at {end}",
                    tracks[index].number
                );
            }
            tracks[index].length_lba = end - start;
        }
        if first_track != 0 && first_track != tracks[0].number {
            bail!(
                "TOC first track is {first_track} but descriptors begin at {}",
                tracks[0].number
            );
        }
        let last = tracks.last().map(|track| track.number).unwrap_or(0);
        if last_track != 0 && last_track != last {
            bail!("TOC last track is {last_track} but descriptors end at {last}");
        }

        Ok(Self {
            first_track,
            last_track,
            leadout_lba,
            tracks,
        })
    }

    pub fn total_seconds(&self) -> f64 {
        f64::from(self.leadout_lba) / f64::from(FRAMES_PER_SECOND)
    }

    pub fn audio_tracks(&self) -> impl Iterator<Item = &CdTrack> {
        self.tracks.iter().filter(|track| track.audio)
    }

    pub fn track(&self, number: u8) -> Option<&CdTrack> {
        self.tracks.iter().find(|track| track.number == number)
    }

    /// The MusicBrainz disc identifier.
    ///
    /// SHA-1 over a textual TOC: the first and last track numbers as two hex
    /// digits each, then one hundred eight-digit offsets - slot 0 holding the
    /// lead-out, slots 1.. holding each track's start with the 150-frame lead-in
    /// added, and the unused slots zero. The twenty-byte digest is base64 with
    /// MusicBrainz's own alphabet, where `.`, `_` and `-` stand in for `+`, `/`
    /// and `=`.
    ///
    /// A disc marketed as CD-Extra carries a data track after the audio; the
    /// audio session ends 11,400 frames before that track starts, and the lead-out
    /// used for the identifier is that adjusted point rather than the track's
    /// address. This follows the published algorithm; it is not an observation of
    /// the reference product, which resolves names through Gracenote.
    pub fn musicbrainz_disc_id(&self) -> String {
        let audio: Vec<&CdTrack> = self.audio_tracks().collect();
        let (Some(first), Some(last)) = (audio.first(), audio.last()) else {
            return String::new();
        };
        // The first track that is data, if any, ends the audio session early.
        let data_after = self
            .tracks
            .iter()
            .filter(|track| !track.audio && track.number > last.number)
            .map(|track| track.start_lba)
            .min();
        let leadout = match data_after {
            Some(start) => start.saturating_sub(AUDIO_SESSION_END_PADDING) + 150,
            None => self.leadout_lba + 150,
        };

        let mut offsets = [0u32; 100];
        offsets[0] = leadout;
        for track in &audio {
            if let Some(slot) = offsets.get_mut(usize::from(track.number)) {
                *slot = track.start_lba + 150;
            }
        }

        let mut text = String::with_capacity(814);
        text.push_str(&format!("{:02X}{:02X}", first.number, last.number));
        for offset in offsets {
            text.push_str(&format!("{offset:08X}"));
        }
        let digest = sha1(text.as_bytes());
        musicbrainz_base64(&digest)
    }

    /// The FreeDB/CDDB disc identifier, so a future metadata lookup can name
    /// the disc. This is an identifier, not an observed iTunes behaviour: the
    /// reference resolves names through Gracenote, which Eternal does not ship
    /// or call.
    pub fn cddb_id(&self) -> u32 {
        let mut sum: u32 = 0;
        for track in &self.tracks {
            let seconds = (track.start_lba + 150) / FRAMES_PER_SECOND;
            sum += digit_sum(seconds);
        }
        let start = self
            .tracks
            .first()
            .map(|t| t.start_lba / FRAMES_PER_SECOND)
            .unwrap_or(0);
        let seconds = self.leadout_lba / FRAMES_PER_SECOND - start;
        ((sum % 0xFF) << 24) | (seconds << 8) | self.tracks.len() as u32
    }
}

fn digit_sum(mut value: u32) -> u32 {
    let mut sum = 0;
    while value > 0 {
        sum += value % 10;
        value /= 10;
    }
    sum
}

/// SHA-1, written out because the disc identifier is the only thing in the core
/// that needs a hash and a dependency for 80 lines is not worth the build time.
///
/// This is not used for anything secrecy-dependent: it is a disc fingerprint
/// defined by the MusicBrainz algorithm, published with test vectors, and the
/// unit tests below check one of them end to end.
fn sha1(message: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];

    let mut data = message.to_vec();
    let bit_len = (message.len() as u64).wrapping_mul(8);
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());

    for block in data.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (index, word) in block.chunks_exact(4).enumerate() {
            w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for index in 16..80 {
            w[index] = (w[index - 3] ^ w[index - 8] ^ w[index - 14] ^ w[index - 16]).rotate_left(1);
        }

        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (index, word) in w.iter().enumerate() {
            let (f, k) = match index {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut digest = [0u8; 20];
    for (index, word) in h.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// Base64 with MusicBrainz's substitutions: `.` for `+`, `_` for `/`, `-` for `=`.
fn musicbrainz_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789._";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let value = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(value >> 18) as usize & 0x3F] as char);
        out.push(ALPHABET[(value >> 12) as usize & 0x3F] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(value >> 6) as usize & 0x3F] as char
        } else {
            '-'
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[value as usize & 0x3F] as char
        } else {
            '-'
        });
    }
    out
}

/// A CD track selected for direct playback. No file is created for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CddaTrack {
    pub drive: char,
    pub track: CdTrack,
}

/// A drive that can report its TOC and hand back raw CD-DA sectors.
pub trait CddaReader {
    fn toc(&self) -> Result<CdToc>;
    /// Reads `count` 2352-byte sectors of little-endian stereo PCM starting at
    /// logical sector `start_lba` into `out`. Adapters normalize byte order.
    /// Returns the number of sectors the drive actually delivered.
    fn read_sectors(&mut self, start_lba: u32, count: u32, out: &mut [u8]) -> Result<usize>;
}

/// What one extracted track produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedTrack {
    pub path: PathBuf,
    pub frames: u64,
    pub data_bytes: u64,
}

/// Extracts one track to a canonical WAV file.
///
/// The header is written before the audio because the TOC already states the
/// track's length; a short read is an error, so a truncated extract cannot be
/// mistaken for a complete one.
pub fn write_track_wav<R: CddaReader>(
    reader: &mut R,
    track: &CdTrack,
    path: &Path,
) -> Result<ExtractedTrack> {
    if !track.audio {
        bail!("track {} is a data track", track.number);
    }
    if track.length_lba == 0 {
        bail!("track {} has no length", track.number);
    }
    let data_bytes = u64::from(track.length_lba) * RAW_SECTOR_BYTES as u64;
    if data_bytes > u64::from(u32::MAX - 36) {
        bail!("track {} is too long for a WAV file", track.number);
    }
    let frames = u64::from(track.length_lba) * u64::from(FRAMES_PER_SECTOR);
    let header = wav_header(data_bytes as u32);

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("creating {}", path.display()))?;
    let result = (|| {
        file.write_all(&header)
            .with_context(|| format!("writing the header of {}", path.display()))?;

        const SECTORS_PER_READ: u32 = 16;
        let mut buffer = vec![0u8; SECTORS_PER_READ as usize * RAW_SECTOR_BYTES];
        let mut remaining = track.length_lba;
        let mut position = track.start_lba;
        while remaining > 0 {
            let count = remaining.min(SECTORS_PER_READ);
            let wanted = count as usize * RAW_SECTOR_BYTES;
            let got = reader
                .read_sectors(position, count, &mut buffer[..wanted])
                .with_context(|| format!("reading track {} at LBA {position}", track.number))?;
            if got != count as usize {
                bail!(
                    "track {} read {got} of {count} sectors at LBA {position}",
                    track.number
                );
            }
            file.write_all(&buffer[..wanted])
                .with_context(|| format!("writing {}", path.display()))?;
            position += count;
            remaining -= count;
        }
        file.flush()?;
        // The header was written from the TOC, but the file is what matters.
        let written = file.metadata()?.len();
        if written != 44 + data_bytes {
            bail!(
                "{} holds {written} bytes, expected {}",
                path.display(),
                44 + data_bytes
            );
        }
        Ok(ExtractedTrack {
            path: path.to_path_buf(),
            frames,
            data_bytes,
        })
    })();
    drop(file);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

/// The canonical 44-byte WAV header for CD audio.
fn wav_header(data_bytes: u32) -> [u8; 44] {
    let mut header = [0u8; 44];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&(36 + data_bytes).to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&16u32.to_le_bytes());
    header[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    header[22..24].copy_from_slice(&CHANNELS.to_le_bytes());
    header[24..28].copy_from_slice(&SAMPLE_RATE.to_le_bytes());
    let block_align = u32::from(CHANNELS) * u32::from(BITS_PER_SAMPLE) / 8;
    header[28..32].copy_from_slice(&(SAMPLE_RATE * block_align).to_le_bytes());
    header[32..34].copy_from_slice(&(block_align as u16).to_le_bytes());
    header[34..36].copy_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    header
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a `CDROM_TOC` buffer. `(track, control, minute, second, frame)`
    /// with test literals in BCD, converted into the Windows binary address layout.
    fn toc_bytes(first: u8, last: u8, entries: &[(u8, u8, u8, u8, u8)]) -> Vec<u8> {
        let mut bytes = vec![0u8; 4 + entries.len() * 8];
        // `Length` excludes its own two bytes.
        let length = (bytes.len() - 2) as u16;
        bytes[0..2].copy_from_slice(&length.to_be_bytes());
        bytes[2] = first;
        bytes[3] = last;
        for (index, (track, control, minute, second, frame)) in entries.iter().enumerate() {
            let offset = 4 + index * 8;
            bytes[offset] = 0;
            bytes[offset + 1] = *control;
            bytes[offset + 2] = *track;
            bytes[offset + 3] = 0;
            bytes[offset + 4] = 0;
            bytes[offset + 5] = bcd(*minute).unwrap();
            bytes[offset + 6] = bcd(*second).unwrap();
            bytes[offset + 7] = bcd(*frame).unwrap();
        }
        bytes
    }

    const AUDIO: u8 = 0x10;

    #[test]
    fn windows_toc_uses_binary_address_bytes_and_excludes_the_leadin() {
        // Synthetic Windows layout, independent of the helper's BCD literals.
        let bytes = [
            0, 18, 1, 1, 0, 0x10, 1, 0, 0, 0, 2, 62, 0, 0x10, 0xAA, 0, 0, 1, 42, 62,
        ];
        let toc = CdToc::parse(&bytes).unwrap();
        assert_eq!(toc.tracks[0].start_lba, 62);
        assert_eq!(toc.leadout_lba, 7562);
        assert_eq!(toc.tracks[0].length_lba, 7500);
    }

    #[test]
    fn a_cd_extra_data_track_does_not_extend_the_last_audio_track() {
        let bytes = toc_bytes(
            1,
            2,
            &[
                (1, AUDIO, 0x00, 0x02, 0x00),
                (2, 0x14, 0x04, 0x28, 0x50),
                (0xAA, 0x14, 0x06, 0x42, 0x00),
            ],
        );
        let toc = CdToc::parse(&bytes).unwrap();
        assert_eq!(toc.audio_tracks().count(), 1);
        assert_eq!(toc.tracks[0].start_lba, 0);
        assert_eq!(toc.tracks[0].length_lba, 8_600);
        assert_eq!(toc.tracks[1].start_lba, 20_000);
        assert_eq!(toc.tracks[1].length_lba, 10_000);
    }

    #[test]
    fn bcd_msf_converts_to_a_frame_address() {
        let msf = Msf::from_bcd([0x00, 0x02, 0x11]).unwrap();
        assert_eq!(
            msf,
            Msf {
                minute: 0,
                second: 2,
                frame: 11
            }
        );
        assert_eq!(msf.to_lba().unwrap(), 11);
        assert_eq!(Msf::from_binary([0, 2, 33]).unwrap().to_lba().unwrap(), 33);
        assert_eq!(
            Msf::from_binary([0, 42, 62]).unwrap().to_lba().unwrap(),
            3062
        );
        assert!(Msf::from_binary([0, 60, 0]).is_err());
        assert!(Msf::from_bcd([0x00, 0x5A, 0x00]).is_err());
        assert!(Msf::from_bcd([0x00, 0x00, 0x7A]).is_err());
    }

    #[test]
    fn an_audio_disc_is_parsed_into_contiguous_tracks() {
        let bytes = toc_bytes(
            1,
            3,
            &[
                (1, AUDIO, 0x00, 0x02, 0x00),
                (2, AUDIO, 0x04, 0x10, 0x20),
                (3, AUDIO, 0x08, 0x20, 0x10),
                (0xAA, AUDIO, 0x12, 0x30, 0x00),
            ],
        );
        let toc = CdToc::parse(&bytes).unwrap();
        assert_eq!(toc.first_track, 1);
        assert_eq!(toc.last_track, 3);
        assert_eq!(toc.tracks.len(), 3);
        assert_eq!(toc.tracks[0].start_lba, 0);
        assert_eq!(toc.tracks[1].start_lba, (4 * 60 + 10) * 75 + 20 - 150);
        assert_eq!(toc.tracks[0].length_lba, toc.tracks[1].start_lba);
        assert_eq!(
            toc.tracks[2].length_lba,
            toc.leadout_lba - toc.tracks[2].start_lba
        );
        assert!(toc.tracks.iter().all(|track| track.audio));
        assert_eq!(toc.audio_tracks().count(), 3);
    }

    #[test]
    fn a_data_track_is_marked_and_excluded_from_audio_extraction() {
        // Control 0x14 is the same track with the data bit set.
        let bytes = toc_bytes(
            1,
            2,
            &[
                (1, 0x14, 0x00, 0x02, 0x00),
                (2, AUDIO, 0x10, 0x00, 0x00),
                (0xAA, AUDIO, 0x20, 0x00, 0x00),
            ],
        );
        let toc = CdToc::parse(&bytes).unwrap();
        assert!(!toc.tracks[0].audio);
        assert!(toc.tracks[1].audio);
        assert_eq!(toc.audio_tracks().count(), 1);
        let mut reader = FakeReader::new(toc.clone());
        let error = write_track_wav(
            &mut reader,
            &toc.tracks[0],
            &std::env::temp_dir().join("eternal-cdda-data.wav"),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("data track"));
    }

    #[test]
    fn disc_level_descriptors_are_not_tracks() {
        let bytes = toc_bytes(
            1,
            1,
            &[
                (0xA0, 0x00, 0x01, 0x00, 0x00),
                (0xA2, 0x00, 0x00, 0x00, 0x00),
                (1, AUDIO, 0x00, 0x02, 0x00),
                (0xAA, AUDIO, 0x05, 0x00, 0x00),
            ],
        );
        let toc = CdToc::parse(&bytes).unwrap();
        assert_eq!(toc.tracks.len(), 1);
        assert_eq!(toc.tracks[0].number, 1);
    }

    #[test]
    fn a_toc_without_a_leadout_is_rejected() {
        let bytes = toc_bytes(1, 1, &[(1, AUDIO, 0x00, 0x02, 0x00)]);
        let error = CdToc::parse(&bytes).unwrap_err().to_string();
        assert!(error.contains("lead-out"));
    }

    #[test]
    fn a_truncated_toc_is_rejected_rather_than_repaired() {
        let bytes = toc_bytes(
            1,
            2,
            &[
                (1, AUDIO, 0x00, 0x02, 0x00),
                (2, AUDIO, 0x01, 0x00, 0x00),
                (0xAA, AUDIO, 0x02, 0x00, 0x00),
            ],
        );
        assert!(CdToc::parse(&bytes[..20]).is_err());
    }

    #[test]
    fn sha1_matches_the_published_vectors() {
        let digest = sha1(b"abc");
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(hex, "a9993e364706816aba3e25717850c26c9cd0d89d");
        let empty: String = sha1(b"").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(empty, "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    }

    /// The published example from MusicBrainz's own description of the
    /// algorithm: six tracks, lead-out 95,312, giving `49HHV7Eb8UKF3aQiNmu1GR8vKTY-`.
    #[test]
    fn musicbrainz_disc_id_matches_the_published_example() {
        let starts = [0u32, 15_213, 32_164, 46_442, 63_264, 80_339];
        let tracks = starts
            .iter()
            .enumerate()
            .map(|(index, start)| CdTrack {
                number: index as u8 + 1,
                audio: true,
                start_lba: *start,
                length_lba: 0,
            })
            .collect();
        let toc = CdToc {
            first_track: 1,
            last_track: 6,
            leadout_lba: 95_312,
            tracks,
        };
        assert_eq!(toc.musicbrainz_disc_id(), "49HHV7Eb8UKF3aQiNmu1GR8vKTY-");
    }

    /// The same page's CD-Extra example: seven audio tracks and a data track
    /// whose start is 11,400 frames past the end of the audio session.
    #[test]
    fn musicbrainz_disc_id_ends_the_audio_session_before_a_data_track() {
        let starts = [0u32, 13_959, 33_436, 52_927, 65_631, 77_742, 99_024];
        let mut tracks: Vec<CdTrack> = starts
            .iter()
            .enumerate()
            .map(|(index, start)| CdTrack {
                number: index as u8 + 1,
                audio: true,
                start_lba: *start,
                length_lba: 0,
            })
            .collect();
        tracks.push(CdTrack {
            number: 8,
            audio: false,
            start_lba: 125_824,
            length_lba: 0,
        });
        let toc = CdToc {
            first_track: 1,
            last_track: 8,
            leadout_lba: 188_333,
            tracks,
        };
        assert_eq!(toc.musicbrainz_disc_id(), "BPnh1KU.hea1C.KMYWLGZkHJr0w-");
    }
    #[test]
    fn cddb_id_uses_the_seconds_of_each_start_and_the_disc_length() {
        // Track starts 150 (2s), 750 (10s) and 1500 (20s); lead-out 3000 (40s).
        let bytes = toc_bytes(
            1,
            2,
            &[
                (1, AUDIO, 0x00, 0x02, 0x00),
                (2, AUDIO, 0x00, 0x10, 0x00),
                (0xAA, AUDIO, 0x00, 0x40, 0x00),
            ],
        );
        let toc = CdToc::parse(&bytes).unwrap();
        // CDDB checksum 2 + 1; duration 38 seconds; two tracks.
        assert_eq!(toc.cddb_id(), 0x03002602);
    }

    #[test]
    fn a_toc_track_that_ends_before_it_starts_is_rejected() {
        let bytes = toc_bytes(
            1,
            2,
            &[
                (1, AUDIO, 0x01, 0x00, 0x00),
                (2, AUDIO, 0x00, 0x10, 0x00),
                (0xAA, AUDIO, 0x02, 0x00, 0x00),
            ],
        );
        assert!(CdToc::parse(&bytes).is_err());
    }

    #[test]
    fn the_wav_header_describes_cd_audio() {
        let header = wav_header(2352);
        assert_eq!(&header[0..4], b"RIFF");
        assert_eq!(&header[8..12], b"WAVE");
        assert_eq!(&header[12..16], b"fmt ");
        assert_eq!(u16::from_le_bytes([header[20], header[21]]), 1);
        assert_eq!(u16::from_le_bytes([header[22], header[23]]), 2);
        assert_eq!(
            u32::from_le_bytes([header[24], header[25], header[26], header[27]]),
            44_100
        );
        assert_eq!(
            u32::from_le_bytes([header[28], header[29], header[30], header[31]]),
            176_400
        );
        assert_eq!(u16::from_le_bytes([header[32], header[33]]), 4);
        assert_eq!(u16::from_le_bytes([header[34], header[35]]), 16);
        assert_eq!(
            u32::from_le_bytes([header[40], header[41], header[42], header[43]]),
            2352
        );
    }

    #[test]
    fn extraction_preserves_little_endian_samples_and_writes_every_sector() {
        let bytes = toc_bytes(
            1,
            1,
            &[
                (1, AUDIO, 0x00, 0x02, 0x00),
                (0xAA, AUDIO, 0x00, 0x03, 0x00),
            ],
        );
        let toc = CdToc::parse(&bytes).unwrap();
        let track = toc.tracks[0].clone();
        assert_eq!(track.length_lba, 75);
        let mut reader = FakeReader::new(toc);
        let dir = std::env::temp_dir().join(format!("eternal-cdda-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("track.wav");
        let extracted = write_track_wav(&mut reader, &track, &path).unwrap();
        assert_eq!(extracted.frames, 75 * 588);
        assert_eq!(extracted.data_bytes, 75 * 2352);
        let file = std::fs::read(&path).unwrap();
        assert_eq!(file.len() as u64, 44 + extracted.data_bytes);
        // Preserve the adapter's little-endian samples exactly.
        assert_eq!(&file[44..46], &[0x01, 0x02]);
        assert!(write_track_wav(&mut reader, &track, &path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), file);
        struct ShortReader;
        impl CddaReader for ShortReader {
            fn toc(&self) -> Result<CdToc> {
                unreachable!()
            }
            fn read_sectors(&mut self, _: u32, _: u32, _: &mut [u8]) -> Result<usize> {
                Ok(0)
            }
        }
        let partial = dir.join("short.wav");
        assert!(write_track_wav(&mut ShortReader, &track, &partial).is_err());
        assert!(!partial.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct FakeReader {
        toc: CdToc,
    }

    impl FakeReader {
        fn new(toc: CdToc) -> Self {
            Self { toc }
        }
    }

    impl CddaReader for FakeReader {
        fn toc(&self) -> Result<CdToc> {
            Ok(self.toc.clone())
        }

        fn read_sectors(&mut self, _start_lba: u32, count: u32, out: &mut [u8]) -> Result<usize> {
            let wanted = count as usize * RAW_SECTOR_BYTES;
            if out.len() < wanted {
                bail!("buffer too small");
            }
            for sector in out[..wanted].chunks_exact_mut(RAW_SECTOR_BYTES) {
                for pair in sector.chunks_exact_mut(2) {
                    pair[0] = 0x01;
                    pair[1] = 0x02;
                }
            }
            Ok(count as usize)
        }
    }
}
