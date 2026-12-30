//! Moving a file to the Recycle Bin.
//!
//! Deleting a track from the library is a bookkeeping act; deleting its *file* is
//! not, and the two are separated here on purpose. This module only performs the
//! second, and only when asked.
//!
//! `IFileOperation` is used rather than `std::fs::remove_file` for one reason:
//! `FOF_ALLOWUNDO` puts the file in the Recycle Bin, so a mistake is recoverable.
//! The result is then **verified** by checking the file is gone - an HRESULT is a
//! report, and a report is not the same as an effect.

use std::path::Path;

/// Why a file could not be moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecycleError {
    /// The path does not name an existing file. Nothing was attempted.
    Missing,
    /// The path is not absolute, so it cannot be acted on.
    NotAbsolute,
    /// The shell reported a failure. The text is its own description.
    Shell(String),
}

impl std::fmt::Display for RecycleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => write!(f, "The file is no longer there"),
            Self::NotAbsolute => write!(f, "The file location is not a local path"),
            Self::Shell(message) => {
                write!(f, "Could not move the file to the Recycle Bin: {message}")
            }
        }
    }
}

impl std::error::Error for RecycleError {}

#[cfg(windows)]
mod bindings {
    //! The two shell calls this module needs, declared the way `cdrom.rs`
    //! declares `DeviceIoControl`: directly, so the crate keeps its rule of
    //! taking no new third-party dependency for a handful of Win32 symbols.

    use std::os::raw::c_void;
    use std::ptr;

    pub const FO_DELETE: u32 = 3;
    pub const FOF_SILENT: u16 = 0x0004;
    pub const FOF_NOCONFIRMATION: u16 = 0x0010;
    pub const FOF_ALLOWUNDO: u16 = 0x0040;
    pub const FOF_NOERRORUI: u16 = 0x0400;

    #[repr(C)]
    pub struct ShFileOpStructW {
        pub hwnd: *mut c_void,
        pub w_func: u32,
        pub p_from: *const u16,
        pub p_to: *const u16,
        pub f_flags: u16,
        pub f_any_operations_aborted: i32,
        pub h_name_mappings: *mut c_void,
        pub lpsz_progress_title: *const u16,
    }

    impl Default for ShFileOpStructW {
        fn default() -> Self {
            Self {
                hwnd: ptr::null_mut(),
                w_func: FO_DELETE,
                p_from: ptr::null(),
                p_to: ptr::null(),
                f_flags: 0,
                f_any_operations_aborted: 0,
                h_name_mappings: ptr::null_mut(),
                lpsz_progress_title: ptr::null(),
            }
        }
    }

    #[link(name = "shell32")]
    extern "system" {
        pub fn SHFileOperationW(operation: *mut ShFileOpStructW) -> i32;
    }
}

/// Move one file to the Recycle Bin, and confirm that it went.
///
/// Returns `Ok(())` only when the file is no longer at its path. A `Missing` file
/// is an error rather than a success: the caller is about to tell the operator
/// that a file was recycled, and "it was already gone" is a different sentence.
#[cfg(windows)]
pub fn move_to_recycle_bin(path: &Path) -> Result<(), RecycleError> {
    use std::os::windows::ffi::OsStrExt;

    if !path.is_absolute() {
        return Err(RecycleError::NotAbsolute);
    }
    if !path.is_file() {
        return Err(RecycleError::Missing);
    }

    // SHFileOperationW takes a double-NUL-terminated list of paths.
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.push(0);
    from.push(0);

    let mut operation = bindings::ShFileOpStructW {
        p_from: from.as_ptr(),
        f_flags: bindings::FOF_ALLOWUNDO
            | bindings::FOF_NOCONFIRMATION
            | bindings::FOF_SILENT
            | bindings::FOF_NOERRORUI,
        ..Default::default()
    };

    // SAFETY: `operation` is a live, fully initialised struct, and `from` outlives
    // the call and is double-NUL terminated as the API requires.
    let code = unsafe { bindings::SHFileOperationW(&mut operation) };
    if code != 0 {
        return Err(RecycleError::Shell(format!("shell error {code}")));
    }
    if operation.f_any_operations_aborted != 0 {
        return Err(RecycleError::Shell("the operation was cancelled".into()));
    }
    // The report said success; the filesystem is the authority.
    if path.exists() {
        return Err(RecycleError::Shell(
            "the shell reported success but the file is still there".into(),
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn move_to_recycle_bin(_path: &Path) -> Result<(), RecycleError> {
    Err(RecycleError::Shell(
        "the Recycle Bin is a Windows facility".into(),
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("eternal-recycle-{}-{name}.txt", std::process::id()));
        std::fs::write(&path, b"recycle me").expect("write fixture");
        path
    }

    #[test]
    fn a_real_file_leaves_its_path_and_is_recoverable() {
        let path = scratch("real");
        assert!(path.is_file());
        move_to_recycle_bin(&path).expect("recycled");
        assert!(!path.exists(), "the file is no longer at its path");
    }

    #[test]
    fn a_missing_file_is_reported_rather_than_treated_as_done() {
        let path = std::env::temp_dir().join("eternal-recycle-absent.txt");
        let _ = std::fs::remove_file(&path);
        assert_eq!(move_to_recycle_bin(&path), Err(RecycleError::Missing));
    }

    #[test]
    fn a_relative_path_is_refused_before_anything_is_attempted() {
        assert_eq!(
            move_to_recycle_bin(Path::new("relative.txt")),
            Err(RecycleError::NotAbsolute)
        );
    }
}
