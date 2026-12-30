//! Optional per-user Windows sign-in launch; no elevation or startup task.
#[cfg(windows)]
pub fn enabled() -> bool {
    use windows_sys::Win32::System::Registry::*;
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let name: Vec<u16> = "Eternal\0".encode_utf16().collect();
    let mut buffer = vec![0u16; 32768];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: all strings are nul-terminated and the output buffer is sized in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return false;
    }
    let actual = String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]);
    command().is_ok_and(|expected| actual == expected)
}

#[cfg(windows)]
fn command() -> anyhow::Result<String> {
    Ok(format!("\"{}\"", std::env::current_exe()?.display()))
}

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> anyhow::Result<()> {
    use windows_sys::Win32::System::Registry::*;
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let name: Vec<u16> = "Eternal\0".encode_utf16().collect();
    let value: Vec<u16> = if enabled {
        command()?
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    } else {
        Vec::new()
    };
    let mut handle = std::ptr::null_mut();
    // SAFETY: pointers refer to nul-terminated strings and a live output handle.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut handle,
        )
    };
    anyhow::ensure!(
        status == 0,
        "Could not open sign-in startup settings ({status})"
    );
    let result = if enabled {
        // SAFETY: the value buffer remains live for the synchronous registry call.
        unsafe {
            RegSetValueExW(
                handle,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        }
    } else {
        // SAFETY: handle is open and the name is nul-terminated.
        unsafe { RegDeleteValueW(handle, name.as_ptr()) }
    };
    // SAFETY: this function owns the successfully opened registry handle.
    unsafe {
        RegCloseKey(handle);
    }
    anyhow::ensure!(
        result == 0 || (!enabled && result == 2),
        "Could not update sign-in startup settings ({result})"
    );
    Ok(())
}

#[cfg(not(windows))]
pub fn enabled() -> bool {
    false
}
#[cfg(not(windows))]
pub fn set_enabled(_: bool) -> anyhow::Result<()> {
    anyhow::bail!("Sign-in startup is not supported on this platform yet")
}
