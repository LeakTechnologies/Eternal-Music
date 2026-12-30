//! Scoped Windows file-drop bridge.
//!
//! Slint 1.18.1's winit backend receives Explorer drops from winit but has no
//! handler for the resulting `DroppedFile` events. Winit also owns the window's
//! OLE drop target, so a shell-only `WM_DROPFILES` hook never sees a real drag.
//! This module replaces that target with a small `IDropTarget` that reads the
//! dropped `CF_HDROP` file list and forwards the paths to the UI thread.
//!
//! Files, folders and archives stay in the application's existing import
//! pipeline. No source file is modified or deleted.

use std::{
    ffi::{c_void, OsString},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::Sender,
    },
};

use windows_sys::{
    core::{GUID, HRESULT},
    Win32::{
        Foundation::{POINTL, S_OK},
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL},
            Ole::{
                OleInitialize, RegisterDragDrop, RevokeDragDrop, CF_HDROP, DROPEFFECT_COPY,
                DROPEFFECT_NONE,
            },
        },
        UI::Shell::{DragFinish, DragQueryFileW, HDROP},
    },
};

const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as HRESULT;
const E_POINTER: HRESULT = 0x8000_4003u32 as HRESULT;

const IID_IUNKNOWN: GUID = GUID {
    data1: 0,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};
const IID_IDROP_TARGET: GUID = GUID {
    data1: 0x0000_0122,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};

#[repr(C)]
struct IUnknownVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IDataObject {
    lp_vtbl: *const IDataObjectVtbl,
}

/// The first three entries are `IUnknown`. The unused entries are kept at their
/// proper pointer offsets so `GetData` is called through the real COM layout.
#[repr(C)]
struct IDataObjectVtbl {
    parent: IUnknownVtbl,
    get_data:
        unsafe extern "system" fn(*mut IDataObject, *const FORMATETC, *mut STGMEDIUM) -> HRESULT,
    get_data_here: *const c_void,
    query_get_data: *const c_void,
    get_canonical_format_etc: *const c_void,
    set_data: *const c_void,
    enum_format_etc: *const c_void,
    d_advise: *const c_void,
    d_unadvise: *const c_void,
    enum_d_advise: *const c_void,
}

#[repr(C)]
struct IDropTarget {
    lp_vtbl: *const IDropTargetVtbl,
}

#[repr(C)]
struct IDropTargetVtbl {
    parent: IUnknownVtbl,
    drag_enter: unsafe extern "system" fn(
        *mut IDropTarget,
        *const IDataObject,
        u32,
        *const POINTL,
        *mut u32,
    ) -> HRESULT,
    drag_over: unsafe extern "system" fn(*mut IDropTarget, u32, *const POINTL, *mut u32) -> HRESULT,
    drag_leave: unsafe extern "system" fn(*mut IDropTarget) -> HRESULT,
    drop: unsafe extern "system" fn(
        *mut IDropTarget,
        *const IDataObject,
        u32,
        *const POINTL,
        *mut u32,
    ) -> HRESULT,
}

#[repr(C)]
struct DropTarget {
    // Must remain first: COM receives this pointer as an IDropTarget.
    interface: IDropTarget,
    refcount: AtomicUsize,
    sender: Sender<Vec<PathBuf>>,
}

static DROP_TARGET_VTBL: IDropTargetVtbl = IDropTargetVtbl {
    parent: IUnknownVtbl {
        query_interface: DropTarget::query_interface,
        add_ref: DropTarget::add_ref,
        release: DropTarget::release,
    },
    drag_enter: DropTarget::drag_enter,
    drag_over: DropTarget::drag_over,
    drag_leave: DropTarget::drag_leave,
    drop: DropTarget::drop,
};

impl DropTarget {
    unsafe fn from_interface<'a>(this: *mut IDropTarget) -> &'a mut DropTarget {
        unsafe { &mut *(this as *mut DropTarget) }
    }

    unsafe extern "system" fn query_interface(
        this: *mut c_void,
        riid: *const GUID,
        result: *mut *mut c_void,
    ) -> HRESULT {
        if result.is_null() {
            return E_POINTER;
        }
        unsafe { *result = ptr::null_mut() };
        if riid.is_null() {
            return E_POINTER;
        }
        let requested = unsafe { &*riid };
        if !same_guid(requested, &IID_IUNKNOWN) && !same_guid(requested, &IID_IDROP_TARGET) {
            return E_NOINTERFACE;
        }
        unsafe {
            *result = this;
            DropTarget::add_ref(this);
        }
        S_OK
    }

    unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
        let target = unsafe { &*(this as *mut DropTarget) };
        (target.refcount.fetch_add(1, Ordering::SeqCst) + 1) as u32
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        let target = unsafe { &*(this as *mut DropTarget) };
        let previous = target.refcount.fetch_sub(1, Ordering::SeqCst);
        if previous == 1 {
            unsafe { drop(Box::from_raw(this as *mut DropTarget)) };
            0
        } else {
            (previous - 1) as u32
        }
    }

    unsafe extern "system" fn drag_enter(
        _this: *mut IDropTarget,
        _data: *const IDataObject,
        _keys: u32,
        _point: *const POINTL,
        effect: *mut u32,
    ) -> HRESULT {
        if !effect.is_null() {
            unsafe { *effect = DROPEFFECT_COPY };
        }
        S_OK
    }

    unsafe extern "system" fn drag_over(
        _this: *mut IDropTarget,
        _keys: u32,
        _point: *const POINTL,
        effect: *mut u32,
    ) -> HRESULT {
        if !effect.is_null() {
            unsafe { *effect = DROPEFFECT_COPY };
        }
        S_OK
    }

    unsafe extern "system" fn drag_leave(_this: *mut IDropTarget) -> HRESULT {
        S_OK
    }

    unsafe extern "system" fn drop(
        this: *mut IDropTarget,
        data: *const IDataObject,
        _keys: u32,
        _point: *const POINTL,
        effect: *mut u32,
    ) -> HRESULT {
        let target = unsafe { DropTarget::from_interface(this) };
        let paths = if data.is_null() {
            None
        } else {
            unsafe { read_dropped_paths(data) }
        };
        if !effect.is_null() {
            unsafe {
                *effect = if paths.as_ref().is_some_and(|paths| !paths.is_empty()) {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        if let Some(paths) = paths.filter(|paths| !paths.is_empty()) {
            let _ = target.sender.send(paths);
        }
        S_OK
    }
}

fn same_guid(left: &GUID, right: &GUID) -> bool {
    left.data1 == right.data1
        && left.data2 == right.data2
        && left.data3 == right.data3
        && left.data4 == right.data4
}

unsafe fn read_dropped_paths(data: *const IDataObject) -> Option<Vec<PathBuf>> {
    let format = FORMATETC {
        cfFormat: CF_HDROP,
        ptd: ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT,
        lindex: -1,
        tymed: TYMED_HGLOBAL as u32,
    };
    let mut medium: STGMEDIUM = unsafe { std::mem::zeroed() };
    let vtbl = unsafe { &*(*data).lp_vtbl };
    let result = unsafe { (vtbl.get_data)(data as *mut IDataObject, &format, &mut medium) };
    if result < 0 {
        return None;
    }
    let hdrop = unsafe { medium.u.hGlobal as HDROP };
    if hdrop.is_null() {
        return None;
    }
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, ptr::null_mut(), 0) };
    let mut paths = Vec::with_capacity(count as usize);
    for index in 0..count {
        let length = unsafe { DragQueryFileW(hdrop, index, ptr::null_mut(), 0) };
        if length == 0 {
            continue;
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let written =
            unsafe { DragQueryFileW(hdrop, index, buffer.as_mut_ptr(), buffer.len() as u32) };
        if written == 0 {
            continue;
        }
        paths.push(PathBuf::from(OsString::from_wide(
            &buffer[..written as usize],
        )));
    }
    unsafe { DragFinish(hdrop) };
    Some(paths)
}

/// Replace the window's existing OLE drop target with Eternal's importer.
///
/// The returned receiver is polled on the UI thread. Calling this more than once
/// replaces the target; the previous target is revoked first.
pub fn install(hwnd: isize, sender: Sender<Vec<PathBuf>>) -> Result<(), String> {
    if hwnd == 0 {
        return Err("the window has no native handle".to_owned());
    }
    let target = Box::into_raw(Box::new(DropTarget {
        interface: IDropTarget {
            lp_vtbl: &DROP_TARGET_VTBL,
        },
        refcount: AtomicUsize::new(1),
        sender,
    }));
    unsafe {
        let initialized = OleInitialize(ptr::null());
        if initialized < 0 {
            drop(Box::from_raw(target));
            return Err("OLE could not be initialized on the UI thread".to_owned());
        }
        let hwnd = hwnd as _;
        // Winit registers a drop target of its own and discards the events in
        // Slint's backend. Replace it; the target owns its own reference.
        let registered = {
            RevokeDragDrop(hwnd);
            RegisterDragDrop(hwnd, target.cast())
        };
        if registered < 0 {
            drop(Box::from_raw(target));
            return Err(format!(
                "Windows rejected the file-drop target (HRESULT 0x{:08X})",
                registered as u32
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, sync::atomic::AtomicIsize};
    use windows_sys::Win32::{
        Foundation::POINT,
        System::{
            Com::{STGMEDIUM_0, TYMED_HGLOBAL},
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT},
        },
        UI::Shell::DROPFILES,
    };

    static FAKE_HDROP: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "system" fn fake_query_interface(
        _this: *mut c_void,
        _riid: *const GUID,
        _result: *mut *mut c_void,
    ) -> HRESULT {
        E_NOINTERFACE
    }

    unsafe extern "system" fn fake_add_ref(_this: *mut c_void) -> u32 {
        1
    }

    unsafe extern "system" fn fake_release(_this: *mut c_void) -> u32 {
        0
    }

    unsafe extern "system" fn fake_get_data(
        _data: *mut IDataObject,
        _format: *const FORMATETC,
        medium: *mut STGMEDIUM,
    ) -> HRESULT {
        if medium.is_null() {
            return E_POINTER;
        }
        unsafe {
            (*medium).tymed = TYMED_HGLOBAL as u32;
            (*medium).u = STGMEDIUM_0 {
                hGlobal: FAKE_HDROP.load(Ordering::SeqCst) as *mut c_void,
            };
            (*medium).pUnkForRelease = ptr::null_mut();
        }
        S_OK
    }

    #[test]
    fn drop_reads_a_dropped_file_path() {
        let path = r"C:\Temp\Eternal Drop Test.flac";
        let mut text: Vec<u16> = OsStr::new(path).encode_wide().collect();
        text.push(0);
        text.push(0);
        let header = DROPFILES {
            pFiles: std::mem::size_of::<DROPFILES>() as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: 0,
            fWide: 1,
        };
        let header_size = std::mem::size_of::<DROPFILES>();
        let bytes = header_size + text.len() * std::mem::size_of::<u16>();
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes) };
        assert!(!memory.is_null());
        let locked = unsafe { GlobalLock(memory) };
        assert!(!locked.is_null());
        unsafe {
            std::ptr::write_unaligned(locked as *mut DROPFILES, header);
            std::ptr::copy_nonoverlapping(
                text.as_ptr(),
                (locked as *mut u8).add(header_size) as *mut u16,
                text.len(),
            );
            GlobalUnlock(memory);
        }
        FAKE_HDROP.store(memory as isize, Ordering::SeqCst);

        let vtable = IDataObjectVtbl {
            parent: IUnknownVtbl {
                query_interface: fake_query_interface,
                add_ref: fake_add_ref,
                release: fake_release,
            },
            get_data: fake_get_data,
            get_data_here: ptr::null(),
            query_get_data: ptr::null(),
            get_canonical_format_etc: ptr::null(),
            set_data: ptr::null(),
            enum_format_etc: ptr::null(),
            d_advise: ptr::null(),
            d_unadvise: ptr::null(),
            enum_d_advise: ptr::null(),
        };
        let data = IDataObject { lp_vtbl: &vtable };
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut target = DropTarget {
            interface: IDropTarget {
                lp_vtbl: &DROP_TARGET_VTBL,
            },
            refcount: AtomicUsize::new(1),
            sender,
        };
        let mut effect = DROPEFFECT_NONE;
        let result =
            unsafe { DropTarget::drop(&mut target.interface, &data, 0, ptr::null(), &mut effect) };
        assert_eq!(result, S_OK);
        assert_eq!(effect, DROPEFFECT_COPY);
        assert_eq!(
            receiver.try_recv().expect("the drop path is forwarded"),
            vec![PathBuf::from(path)]
        );
    }
}
