use std::path::PathBuf;

#[cfg(windows)]
pub fn choose_library() -> anyhow::Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let filter: Vec<u16> = "Library XML\0*.xml\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Import library XML\0".encode_utf16().collect();
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    // All pointers refer to live buffers; the dialog is synchronous on the UI thread.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        anyhow::ensure!(code == 0, "Could not open library picker ({code})");
        return Ok(None);
    }
    let length = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    Ok(Some(std::ffi::OsString::from_wide(&path[..length]).into()))
}

#[cfg(not(windows))]
pub fn choose_library() -> anyhow::Result<Option<PathBuf>> {
    anyhow::bail!("Pass the library XML path when launching Eternal on this platform")
}

/// Choose a path for a new Eternal library XML.
#[cfg(windows)]
pub fn choose_new_library() -> anyhow::Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let default_name: Vec<u16> = "Eternal Music Library.xml\0".encode_utf16().collect();
    path[..default_name.len()].copy_from_slice(&default_name);
    let filter: Vec<u16> = "Library XML\0*.xml\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Create Eternal library\0".encode_utf16().collect();
    let extension: Vec<u16> = "xml\0".encode_utf16().collect();
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.lpstrDefExt = extension.as_ptr();
    dialog.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        anyhow::ensure!(code == 0, "Could not open the new library picker ({code})");
        return Ok(None);
    }
    let length = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    Ok(Some(std::ffi::OsString::from_wide(&path[..length]).into()))
}

#[cfg(not(windows))]
pub fn choose_new_library() -> anyhow::Result<Option<PathBuf>> {
    anyhow::bail!("Creating libraries is not implemented on this platform yet")
}

/// Choose a destination for a one-off XML export.
#[cfg(windows)]
pub fn choose_export_library() -> anyhow::Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let default_name: Vec<u16> = "Eternal Music Library.xml\0".encode_utf16().collect();
    path[..default_name.len()].copy_from_slice(&default_name);
    let filter: Vec<u16> = "Library XML\0*.xml\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Export library XML\0".encode_utf16().collect();
    let extension: Vec<u16> = "xml\0".encode_utf16().collect();
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.lpstrDefExt = extension.as_ptr();
    dialog.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        anyhow::ensure!(code == 0, "Could not open the export picker ({code})");
        return Ok(None);
    }
    let length = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    Ok(Some(std::ffi::OsString::from_wide(&path[..length]).into()))
}

#[cfg(not(windows))]
pub fn choose_export_library() -> anyhow::Result<Option<PathBuf>> {
    anyhow::bail!("Exporting libraries is not implemented on this platform yet")
}

/// The files the user chose in File > Add File to Library.
///
/// The filter is the scanner's own extension list, so the picker cannot offer a
/// format the rest of the application does not recognise. Archives are offered
/// too, because choosing one here means "unpack this and add what it holds".
#[cfg(windows)]
pub fn choose_library_files() -> anyhow::Result<Vec<PathBuf>> {
    choose_audio_files_titled("Add File to Library", true)
}

#[cfg(windows)]
pub fn choose_conversion_files() -> anyhow::Result<Vec<PathBuf>> {
    choose_audio_files_titled("Choose Files to Convert", false)
}

/// The pictures the owner chose for a track's artwork.
///
/// The filter is what `artwork_edit` can read back, so the picker cannot offer
/// a format that would later be refused.
#[cfg(windows)]
pub fn choose_images(caption: &str) -> anyhow::Result<Vec<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;

    let patterns = "*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.gif";
    let filter: Vec<u16> = format!("Pictures\0{patterns}\0All files\0*.*\0\0")
        .encode_utf16()
        .collect();
    let title: Vec<u16> = caption.encode_utf16().chain(std::iter::once(0)).collect();

    let mut path = vec![0u16; 32768];
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.Flags = OFN_ALLOWMULTISELECT
        | OFN_EXPLORER
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_NOCHANGEDIR;
    // All pointers refer to live buffers; the dialog is synchronous on the UI thread.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        anyhow::ensure!(code == 0, "Could not open the picture picker ({code})");
        return Ok(Vec::new());
    }

    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    let mut start = 0;
    for index in 0..path.len() {
        if path[index] != 0 {
            continue;
        }
        if index == start {
            break;
        }
        parts.push(std::ffi::OsString::from_wide(&path[start..index]));
        start = index + 1;
    }
    if parts.len() <= 1 {
        return Ok(parts.into_iter().map(PathBuf::from).collect());
    }
    let directory = PathBuf::from(&parts[0]);
    Ok(parts[1..].iter().map(|name| directory.join(name)).collect())
}

#[cfg(not(windows))]
pub fn choose_images(_caption: &str) -> anyhow::Result<Vec<PathBuf>> {
    anyhow::bail!("Choosing pictures is not implemented on this platform yet")
}

#[cfg(windows)]
fn choose_audio_files_titled(caption: &str, with_archives: bool) -> anyhow::Result<Vec<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;

    let mut patterns = eternal_core::scan::AUDIO_EXTENSIONS
        .iter()
        .map(|ext| format!("*.{ext}"))
        .collect::<Vec<_>>();
    if with_archives {
        patterns.extend(
            eternal_core::scan::ARCHIVE_EXTENSIONS
                .iter()
                .map(|ext| format!("*.{ext}")),
        );
    }
    let patterns = patterns.join(";");
    let label = if with_archives {
        "Music and archives"
    } else {
        "Audio files"
    };
    let filter: Vec<u16> = format!("{label}\0{patterns}\0All files\0*.*\0\0")
        .encode_utf16()
        .collect();
    let title: Vec<u16> = caption.encode_utf16().chain(std::iter::once(0)).collect();

    // The multi-select dialog writes the directory followed by the chosen file
    // names, each NUL-terminated; a single selection is one full path.
    let mut path = vec![0u16; 32768];
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.Flags = OFN_ALLOWMULTISELECT
        | OFN_EXPLORER
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_NOCHANGEDIR;
    // All pointers refer to live buffers; the dialog is synchronous on the UI thread.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        anyhow::ensure!(code == 0, "Could not open the file picker ({code})");
        return Ok(Vec::new());
    }

    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    let mut start = 0;
    for index in 0..path.len() {
        if path[index] != 0 {
            continue;
        }
        if index == start {
            break;
        }
        parts.push(std::ffi::OsString::from_wide(&path[start..index]));
        start = index + 1;
    }
    if parts.len() <= 1 {
        return Ok(parts.into_iter().map(PathBuf::from).collect());
    }
    let directory = PathBuf::from(&parts[0]);
    Ok(parts[1..].iter().map(|name| directory.join(name)).collect())
}

#[cfg(not(windows))]
pub fn choose_library_files() -> anyhow::Result<Vec<PathBuf>> {
    anyhow::bail!("Adding individual files is not implemented on this platform yet")
}

#[cfg(not(windows))]
pub fn choose_conversion_files() -> anyhow::Result<Vec<PathBuf>> {
    anyhow::bail!("The conversion file picker is not implemented on this platform yet")
}

/// A folder chosen in File > Add Folder to Library.
#[cfg(windows)]
pub fn choose_library_folder() -> anyhow::Result<Option<PathBuf>> {
    choose_folder_titled("Add Folder to Library")
}

#[cfg(not(windows))]
pub fn choose_library_folder() -> anyhow::Result<Option<PathBuf>> {
    anyhow::bail!("Folder browsing is not implemented on this platform yet")
}

/// Native filesystem-only destination picker. Cancelling leaves the old path intact.
#[cfg(windows)]
pub fn choose_output_folder() -> anyhow::Result<Option<PathBuf>> {
    choose_folder_titled("Choose Output Folder")
}

#[cfg(windows)]
fn choose_folder_titled(caption: &str) -> anyhow::Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{System::Com::*, UI::Shell::*};
    // Balance successful initialization; an already initialized UI apartment is usable.
    let initialized = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
    struct Apartment(bool);
    impl Drop for Apartment {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }
    let _apartment = Apartment(initialized >= 0);
    anyhow::ensure!(
        initialized >= 0,
        "Could not initialize folder picker ({initialized:#x})"
    );
    let title: Vec<u16> = caption.encode_utf16().chain(std::iter::once(0)).collect();
    let mut display = [0u16; 260];
    let mut dialog: BROWSEINFOW = unsafe { std::mem::zeroed() };
    dialog.lpszTitle = title.as_ptr();
    dialog.pszDisplayName = display.as_mut_ptr();
    dialog.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    // The buffers remain live for the synchronous shell dialog.
    let selection = unsafe { SHBrowseForFolderW(&dialog) };
    if selection.is_null() {
        return Ok(None);
    }
    let mut path = [0u16; 260];
    let resolved = unsafe { SHGetPathFromIDListW(selection, path.as_mut_ptr()) };
    unsafe { CoTaskMemFree(selection.cast()) };
    anyhow::ensure!(resolved != 0, "Select a filesystem folder");
    let length = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    Ok(Some(std::ffi::OsString::from_wide(&path[..length]).into()))
}

#[cfg(not(windows))]
pub fn choose_output_folder() -> anyhow::Result<Option<PathBuf>> {
    anyhow::bail!(
        "Folder browsing is not implemented on this platform yet; enter the destination path"
    )
}
