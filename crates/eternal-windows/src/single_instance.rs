//! One running instance per interactive session.
//!
//! A named mutex is the whole mechanism: the first process creates it, a second
//! process finds it already exists and leaves. The second process also asks the
//! existing window to come forward, which is what the original does instead of
//! opening a duplicate window.
//!
//! The mutex is in the `Local\` namespace, so two users signed in at the same
//! time each get one instance. The guard closes the handle in `Drop`; the object
//! disappears with the last handle, so a crash or a normal exit releases it.

use std::ffi::c_void;
use std::ptr;

use anyhow::{anyhow, Result};

const ERROR_ALREADY_EXISTS: u32 = 183;
/// `SW_RESTORE` from `winuser.h`.
const SW_RESTORE: i32 = 9;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attributes: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetLastError() -> u32;
    fn SetLastError(code: u32);
}

#[link(name = "user32")]
extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    fn ShowWindow(window: *mut c_void, command: i32) -> i32;
    fn IsIconic(window: *mut c_void) -> i32;
    fn SetForegroundWindow(window: *mut c_void) -> i32;
}

/// The outcome of asking for the single-instance lock.
pub enum SingleInstance {
    /// This process owns the lock and must keep the guard alive for its
    /// lifetime.
    Acquired(InstanceGuard),
    /// Another process owns it. The caller should leave.
    AlreadyRunning,
}

impl SingleInstance {
    /// Acquires the named mutex, creating it on the first launch.
    ///
    /// The name is used verbatim, including any namespace prefix such as
    /// `Local\`. It must be stable across versions: changing it would let an
    /// older build and a newer one run side by side.
    pub fn acquire(name: &str) -> Result<Self> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // CreateMutexW reports "already exists" through GetLastError, so the
        // value has to be cleared first: a stale error from the loader or the
        // C runtime would otherwise make the *first* launch believe another
        // instance is running. This was observed: the first launch exited and
        // the second opened the window.
        // SAFETY: SetLastError has no preconditions and only stores a value.
        unsafe { SetLastError(0) };
        // SAFETY: the name is a NUL-terminated UTF-16 string that outlives the
        // call. No security descriptor is passed, and the mutex is not taken
        // owned: the handle alone holds the lock for this process.
        let handle = unsafe { CreateMutexW(ptr::null_mut(), 0, wide.as_ptr()) };
        if handle.is_null() {
            // SAFETY: GetLastError has no preconditions.
            let code = unsafe { GetLastError() };
            return Err(anyhow!(
                "creating the instance mutex failed (Windows error {code})"
            ));
        }
        // SAFETY: GetLastError reports the value set by the successful call.
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already {
            // SAFETY: the handle was just returned by CreateMutexW and is not
            // used again after this close.
            unsafe {
                CloseHandle(handle);
            }
            Ok(Self::AlreadyRunning)
        } else {
            Ok(Self::Acquired(InstanceGuard { handle }))
        }
    }
}

/// Holds the mutex for as long as it is alive.
pub struct InstanceGuard {
    handle: *mut c_void,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateMutexW and is closed exactly once.
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

/// Brings an existing top-level window with this exact title to the front.
///
/// Returns whether a window was found. A missing window is not an error: the
/// other process may still be starting, or may have no window yet.
pub fn focus_existing_window(title: &str) -> bool {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the title is a NUL-terminated UTF-16 string and a null class name
    // means any top-level window class.
    let window = unsafe { FindWindowW(ptr::null(), wide.as_ptr()) };
    if window.is_null() {
        return false;
    }
    // SAFETY: the handle is a window found by FindWindowW. Restoring it only when minimised
    // covers a minimised window; SetForegroundWindow then raises it.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
    true
}

/// The stable name of the desktop application's instance lock.
pub const APP_MUTEX: &str = "Local\\Eternal.Desktop";

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_name(label: &str) -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        format!(
            "Local\\Eternal.Test.{label}.{}.{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )
    }

    #[test]
    fn a_second_acquisition_reports_an_existing_instance() {
        let name = unique_name("second");
        let first = SingleInstance::acquire(&name).expect("first acquisition");
        match first {
            SingleInstance::Acquired(guard) => {
                match SingleInstance::acquire(&name).expect("second acquisition") {
                    SingleInstance::AlreadyRunning => {}
                    SingleInstance::Acquired(_) => {
                        panic!("the second acquisition also took the lock")
                    }
                }
                drop(guard);
                // With the last handle closed the object is gone, so a later
                // launch may take the lock again.
                match SingleInstance::acquire(&name).expect("third acquisition") {
                    SingleInstance::Acquired(_) => {}
                    SingleInstance::AlreadyRunning => {
                        panic!("the lock outlived its only handle")
                    }
                }
            }
            SingleInstance::AlreadyRunning => panic!("the first acquisition did not take the lock"),
        }
    }

    #[test]
    fn focusing_a_window_that_does_not_exist_is_a_plain_false() {
        let title = format!("Eternal test window {}", std::process::id());
        assert!(!focus_existing_window(&title));
    }
}
