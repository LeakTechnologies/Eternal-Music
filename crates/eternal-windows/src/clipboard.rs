//! The Windows clipboard, for the two things Eternal puts on it: a song's
//! details as text, and its cover as a picture.
//!
//! Hand-declared like the rest of this crate's Win32 calls.
//!
//! A cover is put on the clipboard as a DIB, which is the format every image
//! editor and office application pastes. FFmpeg already decodes pictures for the
//! rest of the application, so it converts the cover to a BMP and the DIB is
//! that file without its fourteen-byte file header - no image decoder is written
//! here and no new dependency is taken.

use std::path::Path;

#[cfg(windows)]
use anyhow::Context;
use anyhow::{bail, Result};

#[cfg(windows)]
mod bindings {
    use std::ffi::c_void;

    pub const CF_DIB: u32 = 8;
    pub const CF_UNICODETEXT: u32 = 13;
    pub const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    extern "system" {
        pub fn OpenClipboard(owner: *mut c_void) -> i32;
        pub fn CloseClipboard() -> i32;
        pub fn EmptyClipboard() -> i32;
        pub fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
        pub fn GetClipboardData(format: u32) -> *mut c_void;
        pub fn IsClipboardFormatAvailable(format: u32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        pub fn GlobalLock(memory: *mut c_void) -> *mut c_void;
        pub fn GlobalUnlock(memory: *mut c_void) -> i32;
        pub fn GlobalFree(memory: *mut c_void) -> *mut c_void;
        pub fn GlobalSize(memory: *mut c_void) -> usize;
    }
}

/// Put `text` on the clipboard as Unicode text.
#[cfg(windows)]
pub fn set_text(text: &str) -> Result<()> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let bytes: Vec<u8> = wide.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    set_block(bindings::CF_UNICODETEXT, &bytes)
}

/// Put the picture at `path` on the clipboard as a device-independent bitmap.
#[cfg(windows)]
pub fn set_image(path: &Path) -> Result<()> {
    if !path.is_file() {
        bail!("there is no picture at {}", path.display());
    }
    let ffmpeg = eternal_core::Converter::discover()
        .map(|converter| converter.ffmpeg().to_path_buf())
        .unwrap_or_else(|_| std::path::PathBuf::from("ffmpeg"));
    let temporary = std::env::temp_dir().join(format!(
        "eternal-clipboard-{}-{}.bmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis())
            .unwrap_or_default()
    ));
    let mut command = std::process::Command::new(&ffmpeg);
    command
        .args(["-v", "error", "-y", "-i"])
        .arg(path)
        .args(["-frames:v", "1"])
        .arg(&temporary)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let status = command
        .status()
        .with_context(|| format!("running {}", ffmpeg.display()))?;
    if !status.success() {
        let _ = std::fs::remove_file(&temporary);
        bail!("the cover could not be decoded into a bitmap");
    }
    let bytes = std::fs::read(&temporary).context("reading the converted cover")?;
    let _ = std::fs::remove_file(&temporary);
    // The DIB is the BMP without its file header: signature, file size and the
    // pixel-data offset, which is exactly fourteen bytes.
    if bytes.len() <= 14 {
        bail!("the converted cover is not a bitmap");
    }
    set_block(bindings::CF_DIB, &bytes[14..])
}

/// Read the picture on the clipboard as a device-independent bitmap.
///
/// The block comes back exactly as Windows holds it. Nothing decodes it here:
/// a DIB is a BMP with its fourteen-byte file header missing, so the caller
/// wraps it and converts it with the FFmpeg it already has - the same shape
/// `set_image` uses, in reverse. That is what lets a cover copied out of
/// Eternal, a browser or a paint program be pasted straight back in.
#[cfg(windows)]
pub fn get_dib() -> Result<Vec<u8>> {
    use bindings::*;

    // SAFETY: the clipboard is opened before any handle is read and closed on
    // every path by the guard below; the borrowed block is copied out before
    // the handle is unlocked; the handle belongs to the clipboard and is never
    // freed here.
    unsafe {
        if IsClipboardFormatAvailable(CF_DIB) == 0 {
            bail!("there is no picture on the clipboard");
        }
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            bail!("the clipboard is in use by another application");
        }
        struct Close;
        impl Drop for Close {
            fn drop(&mut self) {
                unsafe {
                    CloseClipboard();
                }
            }
        }
        let _close = Close;

        let handle = GetClipboardData(CF_DIB);
        if handle.is_null() {
            bail!("the clipboard picture could not be read");
        }
        let size = GlobalSize(handle);
        if size == 0 {
            bail!("the clipboard picture is empty");
        }
        let source = GlobalLock(handle);
        if source.is_null() {
            bail!("the clipboard picture could not be locked");
        }
        let bytes = std::slice::from_raw_parts(source as *const u8, size).to_vec();
        GlobalUnlock(handle);
        Ok(bytes)
    }
}

#[cfg(not(windows))]
pub fn get_dib() -> Result<Vec<u8>> {
    bail!("Reading a picture from the clipboard is not implemented on this platform yet")
}

#[cfg(windows)]
fn set_block(format: u32, bytes: &[u8]) -> Result<()> {
    use bindings::*;

    // SAFETY: every pointer is checked before use, the allocation is sized from
    // the block it receives, and the clipboard is closed on every path after it
    // was opened.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            bail!("the clipboard is in use by another application");
        }
        struct Close;
        impl Drop for Close {
            fn drop(&mut self) {
                unsafe {
                    CloseClipboard();
                }
            }
        }
        let _close = Close;

        if EmptyClipboard() == 0 {
            bail!("the clipboard could not be emptied");
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if memory.is_null() {
            bail!("there is not enough memory for the clipboard");
        }
        let target = GlobalLock(memory);
        if target.is_null() {
            GlobalFree(memory);
            bail!("the clipboard memory could not be written");
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
        GlobalUnlock(memory);
        if SetClipboardData(format, memory).is_null() {
            GlobalFree(memory);
            bail!("the clipboard refused the content");
        }
        // The clipboard now owns the memory; it must not be freed here.
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_text(_text: &str) -> Result<()> {
    bail!("the clipboard is a Windows facility")
}

#[cfg(not(windows))]
pub fn set_image(_path: &Path) -> Result<()> {
    bail!("the clipboard is a Windows facility")
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn text_can_be_placed_on_the_clipboard() {
        // A real clipboard write; the previous contents are not preserved, which
        // is what any application copying text does.
        set_text("Eternal clipboard test").expect("the clipboard accepts text");
    }

    #[test]
    fn a_picture_can_be_placed_on_the_clipboard() {
        let Ok(converter) = eternal_core::Converter::discover() else {
            return;
        };
        let directory = std::env::temp_dir().join(format!("eternal-clip-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let cover = directory.join("cover.png");
        let drawn = std::process::Command::new(converter.ffmpeg())
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=32x32:d=1",
                "-frames:v",
                "1",
            ])
            .arg(&cover)
            .status()
            .unwrap();
        if !drawn.success() {
            let _ = std::fs::remove_dir_all(&directory);
            return;
        }
        set_image(&cover).expect("the clipboard accepts a picture");
        std::fs::remove_dir_all(&directory).ok();
    }
}
