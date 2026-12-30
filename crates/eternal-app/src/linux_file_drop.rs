//! Scoped Wayland file-drop bridge for the Linux desktop.
//!
//! Slint 1.18.1's winit backend does not forward external `DroppedFile` events
//! to the application, and winit's Wayland backend does not implement file
//! drag-and-drop itself. The window's `wl_display` is available through
//! raw-window-handle, so this module attaches a small `wl_data_device` on a
//! separate event queue of that same display. The queue is drained from a
//! Slint timer on the UI thread; accepted drops are read from the
//! `text/uri-list` offer and sent back through the existing import channel.
//!
//! Source files are never moved, modified or deleted. Clipboard selection
//! offers are ignored so this bridge only handles drag-and-drop.

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Read;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use wayland_client::backend::{Backend, ObjectId};
use wayland_client::protocol::{
    wl_data_device::{self, WlDataDevice},
    wl_data_device_manager::{self, DndAction, WlDataDeviceManager},
    wl_data_offer::{self, WlDataOffer},
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
};
use wayland_client::{event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle};

const URI_MIME: &str = "text/uri-list";

struct DropState {
    sender: Sender<Vec<PathBuf>>,
    /// Kept alive so the registry proxy remains associated with this queue.
    _registry: WlRegistry,
    seat: Option<WlSeat>,
    manager: Option<WlDataDeviceManager>,
    device: Option<WlDataDevice>,
    drag_offer: Option<WlDataOffer>,
    offer_has_uris: HashMap<ObjectId, bool>,
}

impl DropState {
    fn new(sender: Sender<Vec<PathBuf>>, registry: WlRegistry) -> Self {
        Self {
            sender,
            _registry: registry,
            seat: None,
            manager: None,
            device: None,
            drag_offer: None,
            offer_has_uris: HashMap::new(),
        }
    }

    fn ensure_device(&mut self, qh: &QueueHandle<DropState>) {
        if self.device.is_some() {
            return;
        }
        let (Some(seat), Some(manager)) = (self.seat.clone(), self.manager.clone()) else {
            return;
        };
        self.device = Some(manager.get_data_device(&seat, qh, ()));
    }

    fn clear_drag(&mut self) {
        if let Some(offer) = self.drag_offer.take() {
            self.offer_has_uris.remove(&offer.id());
            offer.destroy();
        }
    }
}

pub struct FileDropBridge {
    conn: Connection,
    queue: EventQueue<DropState>,
    state: DropState,
}

impl FileDropBridge {
    /// Flush outgoing Wayland requests and dispatch already-read events for the
    /// drop queue. Called periodically from the UI thread.
    pub fn dispatch(&mut self) -> Result<(), String> {
        let dispatched = self
            .queue
            .dispatch_pending(&mut self.state)
            .map_err(|error| format!("Wayland drop dispatch failed: {error:?}"))?;
        let _ = dispatched;
        self.conn
            .flush()
            .map_err(|error| format!("Wayland drop flush failed: {error:?}"))?;
        Ok(())
    }
}

/// Attach a Wayland data-device bridge to an existing `wl_display`.
///
/// # Safety
/// `display` must be a live `wl_display` owned by the windowing backend for as
/// long as the returned bridge exists.
pub unsafe fn install(
    display: *mut c_void,
    sender: Sender<Vec<PathBuf>>,
) -> Result<FileDropBridge, String> {
    if display.is_null() {
        return Err("the window has no Wayland display".to_owned());
    }
    // SAFETY: the caller guarantees `display` is a live `wl_display` owned by
    // the windowing backend for at least the lifetime of this bridge.
    let backend = unsafe { Backend::from_foreign_display(display.cast()) };
    let conn = Connection::from_backend(backend);
    let mut queue = conn.new_event_queue::<DropState>();
    let qh = queue.handle();
    let registry = conn.display().get_registry(&qh, ());
    let state = DropState::new(sender, registry);
    let mut bridge = FileDropBridge { conn, queue, state };
    bridge
        .conn
        .flush()
        .map_err(|error| format!("Wayland drop setup failed: {error:?}"))?;
    Ok(bridge)
}

impl Dispatch<WlRegistry, ()> for DropState {
    fn event(
        state: &mut Self,
        proxy: &WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        match interface.as_str() {
            "wl_seat" if state.seat.is_none() => {
                let seat: WlSeat = proxy.bind(name, version.min(7), qh, ());
                state.seat = Some(seat);
            }
            "wl_data_device_manager" if state.manager.is_none() => {
                // Version 3 provides drag-and-drop actions and offer.finish().
                let manager: WlDataDeviceManager = proxy.bind(name, version.min(3), qh, ());
                state.manager = Some(manager);
            }
            _ => {}
        }
        state.ensure_device(qh);
    }
}

impl Dispatch<WlSeat, ()> for DropState {
    fn event(
        _state: &mut Self,
        _proxy: &WlSeat,
        _event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlDataDeviceManager, ()> for DropState {
    fn event(
        _state: &mut Self,
        _proxy: &WlDataDeviceManager,
        _event: wl_data_device_manager::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlDataOffer, ()> for DropState {
    fn event(
        state: &mut Self,
        proxy: &WlDataOffer,
        event: wl_data_offer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            if mime_type == URI_MIME {
                state.offer_has_uris.insert(proxy.id(), true);
            }
        }
    }
}

impl Dispatch<WlDataDevice, ()> for DropState {
    event_created_child!(DropState, WlDataDevice, [
        0 => (WlDataOffer, ()),
    ]);

    fn event(
        state: &mut Self,
        _proxy: &WlDataDevice,
        event: wl_data_device::Event,
        _data: &(),
        conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Enter {
                serial,
                surface: _,
                x: _,
                y: _,
                id,
            } => {
                state.clear_drag();
                let Some(offer) = id else {
                    return;
                };
                if state
                    .offer_has_uris
                    .get(&offer.id())
                    .copied()
                    .unwrap_or(false)
                {
                    offer.accept(serial, Some(URI_MIME.to_owned()));
                    if state
                        .manager
                        .as_ref()
                        .is_some_and(|manager| manager.version() >= 3)
                    {
                        offer.set_actions(DndAction::Copy, DndAction::Copy);
                    }
                    state.drag_offer = Some(offer);
                } else {
                    offer.accept(serial, None);
                    offer.destroy();
                }
                let _ = conn.flush();
            }
            wl_data_device::Event::Leave => {
                state.clear_drag();
                let _ = conn.flush();
            }
            wl_data_device::Event::Motion { .. } => {}
            wl_data_device::Event::Drop => {
                let Some(offer) = state.drag_offer.take() else {
                    return;
                };
                state.offer_has_uris.remove(&offer.id());
                let Some(read_fd) = receive_pipe(&offer) else {
                    offer.destroy();
                    return;
                };
                // Flush receive before the reader thread waits; the source
                // cannot answer until this request reaches the compositor.
                let _ = conn.flush();
                let sender = state.sender.clone();
                let offer_version = offer.version();
                std::thread::spawn(move || {
                    let mut bytes = Vec::new();
                    let mut file = std::fs::File::from(read_fd);
                    let _ = file.read_to_end(&mut bytes);
                    let paths = parse_uri_list(&String::from_utf8_lossy(&bytes));
                    if offer_version >= 3 {
                        offer.finish();
                    }
                    offer.destroy();
                    if !paths.is_empty() {
                        let _ = sender.send(paths);
                    }
                });
            }
            wl_data_device::Event::Selection { id } => {
                // This bridge only handles drops; clipboard selection is owned
                // by the toolkit's clipboard implementation.
                if let Some(offer) = id {
                    state.offer_has_uris.remove(&offer.id());
                    offer.destroy();
                }
            }
            _ => {}
        }
    }
}

fn receive_pipe(offer: &WlDataOffer) -> Option<OwnedFd> {
    let mut fds = [-1i32; 2];
    // SAFETY: fds is a valid two-element array for pipe2.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return None;
    }
    // SAFETY: both descriptors were just created by pipe2 and are owned here.
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    let write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    offer.receive(URI_MIME.to_owned(), write_fd.as_fd());
    drop(write_fd);
    Some(read_fd)
}

fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(uri_to_path)
        .collect()
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = percent_decode(rest);
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (
                (bytes[index + 1] as char).to_digit(16),
                (bytes[index + 2] as char).to_digit(16),
            ) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_list_decodes_percent_escaped_paths() {
        let paths = parse_uri_list(
            "# comment\r\nfile:///tmp/Smoke%20Tone.flac\r\nfile://localhost/home/a/b%27c.flac\r\n",
        );
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/tmp/Smoke Tone.flac"),
                PathBuf::from("/home/a/b'c.flac"),
            ]
        );
    }

    #[test]
    fn uri_list_ignores_non_local_or_non_file_entries() {
        assert!(parse_uri_list("https://example.invalid/a.flac").is_empty());
        assert!(parse_uri_list("file://remote/tmp/a.flac").is_empty());
    }
}
