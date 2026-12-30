//! Optical drive access for Audio CD import.
//!
//! The TOC and the raw sectors are read through `DeviceIoControl` on the volume
//! handle, which works without elevation on this machine; SCSI pass-through was
//! tried first and returned access denied, so it is not used. The parsing and
//! the WAV writing live in `eternal_core::cdda`; this file only moves bytes.
//!
//! The offset rule is Microsoft's: `RAW_READ_INFO::DiskOffset` is the starting
//! sector multiplied by 2048, including for CD-DA reads, whose returned sector
//! is 2352 bytes. See `IOCTL_CDROM_RAW_READ` and `RAW_READ_INFO` in the Windows
//! driver reference.
//!
//! Observed on this machine: the TOC read succeeded on drive G:, which held a
//! DVD data disc (one data track, lead-out at 0:01:45). The raw-read request
//! returned Windows error 1 (invalid function) on that DVD, and SCSI
//! pass-through returned access denied, so audio CD extraction is not yet
//! observed: no audio CD was available. That limit is recorded rather than
//! passed over, and the extraction path stays unclaimed until a disc confirms
//! it.
//!
//! CD-DA reads are retried because an optical drive can report a CRC or device
//! error for one block and return the same sectors on a later pass. A batch that
//! still fails is split into single sectors; a sector that remains unreadable
//! fails the import instead of being replaced with invented audio.

use std::ffi::c_void;
use std::ptr;

use anyhow::{anyhow, bail, Context, Result};
use eternal_core::cdda::{CdToc, CddaReader, RAW_SECTOR_BYTES};

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_READ: u32 = 0x0000_0001;
const FILE_SHARE_WRITE: u32 = 0x0000_0002;
const OPEN_EXISTING: u32 = 3;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
const INVALID_HANDLE_VALUE: *mut c_void = -1isize as *mut c_void;

const IOCTL_CDROM_READ_TOC: u32 = 0x0002_4000;
const IOCTL_CDROM_RAW_READ: u32 = 0x0002_403E;
/// `TRACK_MODE_TYPE::CDDA`.
const TRACK_MODE_CDDA: u32 = 2;
/// `ERROR_CRC`: the drive rejected a block because its data did not verify.
const ERROR_CRC: u32 = 23;
/// `ERROR_IO_DEVICE`: the drive reported a transient device-level I/O error.
const ERROR_IO_DEVICE: u32 = 1117;
/// A fresh read, plus three retries, before a batch is split.
const READ_ATTEMPTS: u32 = 4;
const RETRY_DELAYS_MS: [u64; 3] = [25, 50, 100];
/// `sizeof(CDROM_TOC)`: four bytes of header plus 100 eight-byte descriptors.
const TOC_BUFFER_BYTES: usize = 804;
/// `DRIVE_CDROM` from `GetDriveTypeW`.
const DRIVE_CDROM: u32 = 5;

#[repr(C)]
struct RawReadInfo {
    /// Starting sector multiplied by 2048, per the documented contract.
    disk_offset: i64,
    sector_count: u32,
    track_mode: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *mut c_void,
        creation: u32,
        flags: u32,
        template: *mut c_void,
    ) -> *mut c_void;
    fn DeviceIoControl(
        handle: *mut c_void,
        code: u32,
        in_buffer: *mut c_void,
        in_size: u32,
        out_buffer: *mut c_void,
        out_size: u32,
        returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetLastError() -> u32;
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
}

/// An open optical drive.
pub struct CdromDevice {
    handle: *mut c_void,
    letter: char,
}

// SAFETY: the handle is only used by the playback thread that owns this device,
// and access is serialized through `&mut self` on the reader methods. The handle
// value is not dereferenced; it is passed back to the Windows API.
unsafe impl Send for CdromDevice {}

impl CdromDevice {
    pub fn open(letter: char) -> Result<Self> {
        if !letter.is_ascii_alphabetic() {
            bail!("{letter:?} is not a drive letter");
        }
        let letter = letter.to_ascii_uppercase();
        let path: Vec<u16> = format!("\\\\.\\{letter}:")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: the path is a NUL-terminated UTF-16 string that outlives the
        // call, and the remaining arguments are the documented values for
        // opening an existing device for reading. The handle is owned by this
        // struct and closed in Drop.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null_mut(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(last_error(format!("opening drive {letter}:")));
        }
        Ok(Self { handle, letter })
    }

    pub fn letter(&self) -> char {
        self.letter
    }

    /// Reads one raw CD-DA sector as `mode`, for diagnosing the read path on a
    /// data disc. CD-DA extraction uses `read_sectors`.
    pub fn read_raw(&mut self, start_lba: u32, count: u32, mode: u32) -> Result<Vec<u8>> {
        if count == 0 {
            bail!("a raw read needs at least one sector");
        }
        let wanted = count as usize * RAW_SECTOR_BYTES;
        let mut buffer = vec![0u8; wanted];
        let offset = i64::from(start_lba) * 2048;
        let mut info = RawReadInfo {
            disk_offset: offset,
            sector_count: count,
            track_mode: mode,
        };
        let mut returned: u32 = 0;
        // SAFETY: `info` is a live, correctly laid out RAW_READ_INFO and
        // `buffer` is writable for its full length, which covers the driver's
        // requested `SectorCount * RAW_SECTOR_SIZE`.
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_CDROM_RAW_READ,
                &mut info as *mut RawReadInfo as *mut c_void,
                std::mem::size_of::<RawReadInfo>() as u32,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(last_error(format!(
                "reading {count} sectors at LBA {start_lba} from drive {}:",
                self.letter
            )));
        }
        buffer.truncate(returned as usize);
        Ok(buffer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadCause {
    Windows(u32),
    Short { expected: u32, returned: u32 },
}

impl ReadCause {
    fn retryable(self) -> bool {
        match self {
            Self::Windows(code) => code == ERROR_CRC || code == ERROR_IO_DEVICE,
            // A success with too few bytes is still worth another pass.
            Self::Short { .. } => true,
        }
    }
}

impl std::fmt::Display for ReadCause {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Windows(code) => write!(formatter, "Windows error {code}"),
            Self::Short { expected, returned } => {
                write!(
                    formatter,
                    "CD-DA read returned {returned} bytes, expected {expected}"
                )
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReadFailure {
    lba: u32,
    count: u32,
    cause: ReadCause,
}

/// Retry a range while the failure is transient, without hiding a permanent
/// one. `read` returns the bytes it read; the caller owns the output slice.
fn read_with_retries<F>(
    start_lba: u32,
    count: u32,
    out: &mut [u8],
    mut read: F,
) -> std::result::Result<(), ReadFailure>
where
    F: FnMut(u32, u32, &mut [u8]) -> std::result::Result<(), ReadCause>,
{
    let mut last = None;
    for attempt in 0..READ_ATTEMPTS {
        match read(start_lba, count, out) {
            Ok(()) => return Ok(()),
            Err(cause) => {
                if !cause.retryable() {
                    return Err(ReadFailure {
                        lba: start_lba,
                        count,
                        cause,
                    });
                }
                last = Some(ReadFailure {
                    lba: start_lba,
                    count,
                    cause,
                });
                if attempt + 1 < READ_ATTEMPTS {
                    std::thread::sleep(std::time::Duration::from_millis(
                        RETRY_DELAYS_MS[attempt as usize],
                    ));
                }
            }
        }
    }
    Err(last.expect("a read has at least one attempt"))
}

/// Read a batch, retrying transient optical failures.
///
/// Some drives report a CRC or device error for one block and then return the
/// same sectors on a later pass. Retrying the whole batch keeps the normal path
/// fast; if it still fails, the batch is read one sector at a time so a single
/// bad sector does not make the rest of the batch unusable. A sector that still
/// fails is returned to the caller with its own address; no audio is invented.
fn read_with_recovery<F>(
    start_lba: u32,
    count: u32,
    out: &mut [u8],
    mut read: F,
) -> std::result::Result<usize, ReadFailure>
where
    F: FnMut(u32, u32, &mut [u8]) -> std::result::Result<(), ReadCause>,
{
    if let Err(failure) = read_with_retries(start_lba, count, out, &mut read) {
        if count == 1 || !failure.cause.retryable() {
            return Err(failure);
        }
        for index in 0..count {
            let offset = index as usize * RAW_SECTOR_BYTES;
            let sector = &mut out[offset..offset + RAW_SECTOR_BYTES];
            read_with_retries(start_lba + index, 1, sector, &mut read)?;
        }
    }
    Ok(count as usize)
}

impl CdromDevice {
    fn read_once(
        &mut self,
        start_lba: u32,
        count: u32,
        out: &mut [u8],
    ) -> std::result::Result<(), ReadCause> {
        let wanted = count as usize * RAW_SECTOR_BYTES;
        let mut info = RawReadInfo {
            disk_offset: i64::from(start_lba) * 2048,
            sector_count: count,
            track_mode: TRACK_MODE_CDDA,
        };
        let mut returned: u32 = 0;
        // SAFETY: `info` is a live, correctly laid out RAW_READ_INFO and the
        // output slice is writable for `wanted` bytes, which covers the
        // driver's requested transfer.
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_CDROM_RAW_READ,
                &mut info as *mut RawReadInfo as *mut c_void,
                std::mem::size_of::<RawReadInfo>() as u32,
                out.as_mut_ptr() as *mut c_void,
                wanted as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            // SAFETY: GetLastError has no arguments and no preconditions.
            return Err(ReadCause::Windows(unsafe { GetLastError() }));
        }
        if returned as usize != wanted {
            return Err(ReadCause::Short {
                expected: wanted as u32,
                returned,
            });
        }
        Ok(())
    }
}

impl CddaReader for CdromDevice {
    fn toc(&self) -> Result<CdToc> {
        let mut buffer = vec![0u8; TOC_BUFFER_BYTES];
        let mut returned: u32 = 0;
        // SAFETY: the output buffer is writable for its full length and the
        // call has no input buffer, which is what IOCTL_CDROM_READ_TOC takes.
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_CDROM_READ_TOC,
                ptr::null_mut(),
                0,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(last_error(format!(
                "reading the TOC of drive {}:",
                self.letter
            )));
        }
        if returned < 4 {
            bail!(
                "drive {} returned {returned} bytes for the TOC",
                self.letter
            );
        }
        let available = (returned as usize).min(buffer.len());
        CdToc::parse(&buffer[..available])
            .with_context(|| format!("parsing the TOC of drive {}", self.letter))
    }

    fn read_sectors(&mut self, start_lba: u32, count: u32, out: &mut [u8]) -> Result<usize> {
        let wanted = count as usize * RAW_SECTOR_BYTES;
        if out.len() < wanted {
            bail!(
                "the output buffer holds {} bytes, {wanted} are needed",
                out.len()
            );
        }
        let letter = self.letter;
        read_with_recovery(
            start_lba,
            count,
            &mut out[..wanted],
            |lba, count, buffer| self.read_once(lba, count, buffer),
        )
        .map_err(|failure| {
            let unit = if failure.count == 1 {
                "sector"
            } else {
                "sectors"
            };
            anyhow!(
                "reading {} CD-DA {unit} at LBA {} from drive {letter}: {}",
                failure.count,
                failure.lba,
                failure.cause
            )
        })
    }
}

impl Drop for CdromDevice {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateFileW and is closed exactly once,
        // here, when the owner is dropped.
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

fn last_error(context: String) -> anyhow::Error {
    // SAFETY: GetLastError has no arguments and no preconditions.
    let code = unsafe { GetLastError() };
    anyhow!("{context} Windows error {code}")
}

/// The optical drives with a letter, for a future Devices section.
pub fn cdrom_drives() -> Vec<char> {
    // SAFETY: GetLogicalDrives has no arguments; it returns a bitmask.
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    for index in 0..26u32 {
        if mask & (1 << index) == 0 {
            continue;
        }
        let letter = (b'A' + index as u8) as char;
        let root: Vec<u16> = format!("{letter}:\\")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: the root path is a NUL-terminated UTF-16 string.
        if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_CDROM {
            drives.push(letter);
        }
    }
    drives
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_raw_read_structure_is_the_documented_size() {
        assert_eq!(std::mem::size_of::<RawReadInfo>(), 16);
    }

    #[test]
    fn a_transient_crc_is_retried() {
        let mut attempts = 0;
        let mut out = vec![0u8; 2 * RAW_SECTOR_BYTES];
        let result = read_with_recovery(100, 2, &mut out, |_, _, buffer| {
            attempts += 1;
            if attempts < 3 {
                Err(ReadCause::Windows(ERROR_CRC))
            } else {
                buffer.fill(0x5a);
                Ok(())
            }
        });
        assert_eq!(result.expect("the third attempt succeeds"), 2);
        assert_eq!(attempts, 3);
        assert!(out.iter().all(|byte| *byte == 0x5a));
    }

    #[test]
    fn a_persistent_batch_failure_falls_back_to_single_sectors() {
        let mut requests = Vec::new();
        let mut out = vec![0u8; 4 * RAW_SECTOR_BYTES];
        let result = read_with_recovery(100, 4, &mut out, |lba, count, buffer| {
            requests.push((lba, count));
            if count == 4 {
                Err(ReadCause::Windows(ERROR_CRC))
            } else {
                buffer.fill(0x7e);
                Ok(())
            }
        });
        assert_eq!(result.expect("single-sector reads succeed"), 4);
        assert_eq!(
            requests.iter().filter(|(_, count)| *count == 4).count(),
            READ_ATTEMPTS as usize
        );
        assert_eq!(
            requests
                .iter()
                .filter(|(_, count)| *count == 1)
                .map(|(lba, _)| *lba)
                .collect::<Vec<_>>(),
            vec![100, 101, 102, 103]
        );
    }

    #[test]
    fn a_persistently_unreadable_sector_names_its_own_lba() {
        let mut out = vec![0u8; 2 * RAW_SECTOR_BYTES];
        let error = read_with_recovery(100, 2, &mut out, |lba, count, _| {
            if count > 1 || lba == 101 {
                Err(ReadCause::Windows(ERROR_CRC))
            } else {
                Ok(())
            }
        })
        .expect_err("sector 101 remains unreadable");
        assert_eq!(error.lba, 101);
        assert_eq!(error.count, 1);
        assert_eq!(error.cause, ReadCause::Windows(ERROR_CRC));
    }

    #[test]
    fn a_non_retryable_error_is_not_retried() {
        let mut calls = 0;
        let mut out = vec![0u8; 2 * RAW_SECTOR_BYTES];
        let error = read_with_recovery(100, 2, &mut out, |_, _, _| {
            calls += 1;
            Err(ReadCause::Windows(87))
        })
        .expect_err("an invalid parameter is final");
        assert_eq!(calls, 1);
        assert_eq!(error.lba, 100);
        assert_eq!(error.count, 2);
        assert_eq!(error.cause, ReadCause::Windows(87));
    }

    /// Run explicitly with `ETERNAL_CD_DRIVE=G cargo test -p eternal-windows
    /// -- --ignored optical_drive` on a machine with a disc in the drive.
    /// Reads sector 16 in the drive, which on a UDF or ISO disc is a volume
    /// descriptor. This exercises the raw-read path; it does not establish that
    /// CD-DA reads work, which needs an audio disc. A drive that refuses the
    /// request is reported, not failed: the observation is the point.
    #[test]
    #[ignore]
    fn optical_drive_raw_read_diagnostic() {
        let Some(letter) = std::env::var("ETERNAL_CD_DRIVE")
            .ok()
            .and_then(|s| s.chars().next())
        else {
            return;
        };
        let mut drive = CdromDevice::open(letter).expect("opening the drive");
        match drive.read_raw(16, 1, 0) {
            Ok(raw) => {
                assert_eq!(raw.len(), RAW_SECTOR_BYTES);
                eprintln!(
                    "sector 16 begins {:?}",
                    String::from_utf8_lossy(&raw[16..48])
                );
            }
            Err(error) => eprintln!("raw read unavailable on this media: {error}"),
        }
    }

    #[test]
    #[ignore = "requires an audio CD and ETERNAL_CD_SAMPLE output path"]
    fn optical_drive_reads_audio_sample() {
        use std::io::Write;
        let letter = std::env::var("ETERNAL_CD_DRIVE")
            .unwrap()
            .chars()
            .next()
            .unwrap();
        let path = std::env::var_os("ETERNAL_CD_SAMPLE").expect("set an unused sample output path");
        let mut drive = CdromDevice::open(letter).unwrap();
        let toc = drive.toc().unwrap();
        let first = toc.audio_tracks().next().unwrap();
        assert!(first.length_lba > 30 * 75 + 80);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        let mut buffer = vec![0; 16 * RAW_SECTOR_BYTES];
        for batch in 0..5 {
            assert_eq!(
                drive
                    .read_sectors(first.start_lba + 30 * 75 + batch * 16, 16, &mut buffer)
                    .unwrap(),
                16
            );
            file.write_all(&buffer).unwrap();
        }
        eprintln!("Read 80 CD-DA sectors at track-relative 30 seconds; byte order still needs independent comparison");
    }

    #[test]
    #[ignore = "requires an audio CD and ETERNAL_CD_DRIVE"]
    fn optical_drive_reads_the_first_audio_track() {
        let letter = std::env::var("ETERNAL_CD_DRIVE")
            .expect("set ETERNAL_CD_DRIVE")
            .chars()
            .next()
            .unwrap();
        let mut drive = CdromDevice::open(letter).expect("opening the drive");
        let toc = drive.toc().expect("reading the TOC");
        let first = toc.audio_tracks().next().expect("a first audio track");
        let mut buffer = vec![0u8; 16 * RAW_SECTOR_BYTES];
        let mut position = first.start_lba;
        let mut remaining = first.length_lba;
        let mut batches = 0;
        while remaining > 0 {
            let count = remaining.min(16);
            drive
                .read_sectors(
                    position,
                    count,
                    &mut buffer[..count as usize * RAW_SECTOR_BYTES],
                )
                .unwrap_or_else(|error| panic!("reading first track at LBA {position}: {error:#}"));
            position += count;
            remaining -= count;
            batches += 1;
        }
        eprintln!(
            "read track {} ({} sectors, {:.1}s) in {batches} batches",
            first.number,
            first.length_lba,
            first.duration_seconds()
        );
    }

    #[test]
    #[ignore = "requires an inserted audio CD; compares independent Windows CDA stubs"]
    fn optical_drive_matches_cda_stubs() {
        let letter = std::env::var("ETERNAL_CD_DRIVE")
            .expect("set ETERNAL_CD_DRIVE")
            .chars()
            .next()
            .unwrap();
        let drive = CdromDevice::open(letter).unwrap();
        let toc = drive.toc().expect("read an audio CD TOC");
        assert!(toc.audio_tracks().count() > 0);
        for track in toc.audio_tracks() {
            let stub = std::fs::read(format!("{letter}:\\Track{:02}.cda", track.number)).unwrap();
            assert_eq!(&stub[..4], b"RIFF");
            assert_eq!(&stub[8..12], b"CDDA");
            let start = u32::from_le_bytes(stub[28..32].try_into().unwrap());
            let length = u32::from_le_bytes(stub[32..36].try_into().unwrap());
            assert_eq!(track.start_lba, start);
            assert_eq!(track.length_lba, length);
            eprintln!(
                "track {}: start {}, length {} sectors ({:.3}s), matches CDA",
                track.number,
                start,
                length,
                track.duration_seconds()
            );
        }
    }

    #[test]
    #[ignore]
    fn optical_drive_reports_a_toc() {
        let Some(letter) = std::env::var("ETERNAL_CD_DRIVE")
            .ok()
            .and_then(|s| s.chars().next())
        else {
            return;
        };
        let drive = CdromDevice::open(letter).expect("opening the drive");
        match drive.toc() {
            Ok(toc) => eprintln!(
                "drive {letter}: {} tracks ({} audio), {:.1}s",
                toc.tracks.len(),
                toc.audio_tracks().count(),
                toc.total_seconds()
            ),
            // A DVD reports a TOC whose lead-out is not a valid MSF address.
            // The observation is what matters here; the parser refuses the
            // value instead of inventing a disc length.
            Err(error) => eprintln!("drive {letter}: no usable audio TOC: {error:#}"),
        }
    }
}
