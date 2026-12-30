//! Serialize preparation on owned snapshots; only current-session results reach UI.
use crate::{
    album_artwork::AlbumRef,
    artwork_edit::{Confirmation, Item, Session},
    ui::{AppWindow, ArtworkItem},
};
use slint::{ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::VecDeque,
    path::PathBuf,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

pub enum Action {
    Open {
        source: PathBuf,
        album: Option<AlbumRef>,
    },
    Add(Vec<PathBuf>),
    Replace(usize, Vec<PathBuf>),
    Remove(usize),
    Paste(Vec<u8>),
}
struct Request {
    action: Action,
    note: Option<String>,
}
struct Response {
    id: u64,
    generation: u64,
    base: Option<Confirmation>,
    result: Result<(Session, Vec<Item>, Option<String>), String>,
}
#[derive(Default)]
struct State {
    generation: u64,
    next_id: u64,
    active: Option<(u64, Arc<AtomicBool>)>,
    queue: VecDeque<Request>,
    cancelled_note: bool,
}
impl State {
    fn invalidate(&mut self, keep_edits: bool) {
        self.generation = self.generation.wrapping_add(1);
        self.queue.clear();
        self.cancelled_note = keep_edits;
        if let Some((_, stop)) = &self.active {
            stop.store(true, Ordering::Release);
        }
    }
    fn finish(&mut self, id: u64, generation: u64) -> Option<bool> {
        if !self
            .active
            .as_ref()
            .is_some_and(|(active, _)| *active == id)
        {
            return None;
        }
        self.active = None;
        Some(generation == self.generation)
    }
}
struct Inner {
    window: slint::Weak<AppWindow>,
    editor: Rc<RefCell<Option<Session>>>,
    state: RefCell<State>,
    sender: mpsc::Sender<Response>,
}
pub struct Worker {
    inner: Rc<Inner>,
    _timer: slint::Timer,
}
impl Worker {
    pub fn new(window: slint::Weak<AppWindow>, editor: Rc<RefCell<Option<Session>>>) -> Self {
        let (sender, receiver) = mpsc::channel();
        let inner = Rc::new(Inner {
            window,
            editor,
            state: RefCell::new(State::default()),
            sender,
        });
        let tick = inner.clone();
        let timer = slint::Timer::default();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(50),
            move || {
                while let Ok(response) = receiver.try_recv() {
                    tick.accept(response);
                }
                tick.pump();
            },
        );
        Self {
            inner,
            _timer: timer,
        }
    }
    pub fn generation(&self) -> u64 {
        self.inner.state.borrow().generation
    }
    pub fn busy(&self) -> bool {
        let state = self.inner.state.borrow();
        state.active.is_some() || !state.queue.is_empty()
    }
    pub fn open(&self, source: Option<PathBuf>, album: Option<AlbumRef>) {
        self.cancel(false);
        *self.inner.editor.borrow_mut() = None;
        if let Some(source) = source {
            self.submit(Action::Open { source, album }, None);
        } else if let Some(w) = self.inner.window.upgrade() {
            w.set_info_artwork_status("The music file is unavailable.".into());
        }
    }
    pub fn submit(&self, action: Action, note: Option<String>) {
        self.inner
            .state
            .borrow_mut()
            .queue
            .push_back(Request { action, note });
        self.inner.sync_busy();
        self.inner.pump();
    }
    pub fn cancel(&self, keep_edits: bool) {
        let mut state = self.inner.state.borrow_mut();
        state.invalidate(keep_edits);
        drop(state);
        self.inner.sync_busy();
        if keep_edits {
            if let Some(w) = self.inner.window.upgrade() {
                w.set_info_artwork_status(
                    if self.busy() {
                        "Cancelling artwork preparation…"
                    } else {
                        "Artwork preparation cancelled. Earlier pending edits were kept."
                    }
                    .into(),
                );
            }
        }
    }
}
impl Inner {
    fn sync_busy(&self) {
        if let Some(w) = self.window.upgrade() {
            let state = self.state.borrow();
            w.set_info_artwork_busy(state.active.is_some() || !state.queue.is_empty());
        }
    }
    fn pump(&self) {
        let Some(w) = self.window.upgrade() else {
            return;
        };
        let mut state = self.state.borrow_mut();
        if state.active.is_some() {
            return;
        }
        let Some(request) = state.queue.pop_front() else {
            drop(state);
            self.sync_busy();
            return;
        };
        let session = self.editor.borrow().as_ref().cloned();
        if !matches!(request.action, Action::Open { .. }) && session.is_none() {
            state.queue.clear();
            drop(state);
            self.sync_busy();
            w.set_info_artwork_status(
                "Artwork could not be opened for this song. Reopen Get Info to retry.".into(),
            );
            return;
        }
        state.next_id = state.next_id.wrapping_add(1);
        let id = state.next_id;
        let generation = state.generation;
        let stop = Arc::new(AtomicBool::new(false));
        state.active = Some((id, stop.clone()));
        let base = if matches!(request.action, Action::Open { .. }) {
            None
        } else {
            session.as_ref().map(Session::confirmation)
        };
        drop(state);
        self.sync_busy();
        w.set_info_artwork_status("Preparing artwork…".into());
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let result = prepare(session, request, stop.clone());
            // Drop cancelled snapshots on this worker, including their scratch files.
            let result = if stop.load(Ordering::Acquire) {
                drop(result);
                Err("Artwork preparation cancelled".into())
            } else {
                result
            };
            let _ = sender.send(Response {
                id,
                generation,
                base,
                result,
            });
        });
    }
    fn accept(&self, response: Response) {
        let mut state = self.state.borrow_mut();
        let Some(current) = state.finish(response.id, response.generation) else {
            return;
        };
        let cancelled = state.cancelled_note && state.queue.is_empty();
        if cancelled {
            state.cancelled_note = false;
        }
        drop(state);
        let Some(w) = self.window.upgrade() else {
            return;
        };
        if current && w.get_get_info_open() {
            let matches = response.base.as_ref().is_none_or(|base| {
                self.editor
                    .borrow()
                    .as_ref()
                    .is_some_and(|session| session.matches_confirmation(base))
            });
            if matches {
                match response.result {
                    Ok((mut session, items, note)) => {
                        session.set_cancellation(None);
                        publish(&w, &session, items, note);
                        *self.editor.borrow_mut() = Some(session);
                    }
                    Err(error) => {
                        w.set_info_artwork_status(
                            format!("Could not prepare artwork: {error}").into(),
                        );
                        self.state.borrow_mut().queue.clear();
                    }
                }
            } else {
                self.state.borrow_mut().queue.clear();
                w.set_info_artwork_status(
                    "Artwork changed before preparation finished. Please try again.".into(),
                );
            }
        } else if cancelled && w.get_get_info_open() {
            w.set_info_artwork_status(
                "Artwork preparation cancelled. Earlier pending edits were kept.".into(),
            );
        }
        self.sync_busy();
    }
}
fn prepare(
    session: Option<Session>,
    request: Request,
    stop: Arc<AtomicBool>,
) -> Result<(Session, Vec<Item>, Option<String>), String> {
    (|| -> anyhow::Result<_> {
        let mut session = match request.action {
            Action::Open { source, album } => {
                let session = Session::open_cancellable(&source, Some(stop.clone()))?;
                if let Some(album) = album {
                    if let Err(error) = crate::album_artwork::ensure_from_source(&album, &source) {
                        crate::diagnostics::log(
                            "artwork",
                            &format!("could not cache album artwork: {error:#}"),
                        );
                    }
                }
                session
            }
            action => {
                let mut session = session.ok_or_else(|| anyhow::anyhow!("No artwork session"))?;
                session.set_cancellation(Some(stop.clone()));
                session.check_cancelled()?;
                match action {
                    Action::Add(paths) => session.add(paths),
                    Action::Replace(index, paths) => {
                        for path in paths {
                            session.check_cancelled()?;
                            session.replace(index, path);
                        }
                    }
                    Action::Remove(index) => session.remove(index),
                    Action::Paste(dib) => {
                        let path = crate::artwork_edit::paste_dib_into(
                            &session.scratch(),
                            &dib,
                            stop.clone(),
                        )?;
                        session.add([path]);
                    }
                    Action::Open { .. } => unreachable!(),
                }
                session
            }
        };
        session.check_cancelled()?;
        let items = session.items()?;
        session.check_cancelled()?;
        session.set_cancellation(None);
        Ok((session, items, request.note))
    })()
    .map_err(|error| format!("{error:#}"))
}
fn publish(window: &AppWindow, session: &Session, items: Vec<Item>, note: Option<String>) {
    let entries = items
        .into_iter()
        .map(|item| {
            let image = slint::Image::load_from_path(&item.path).unwrap_or_default();
            let readable = image.size().width > 0;
            ArtworkItem {
                preview: image,
                caption: item.caption.into(),
                readable,
            }
        })
        .collect::<Vec<_>>();
    let first = entries
        .first()
        .map(|item| item.preview.clone())
        .unwrap_or_default();
    window.set_info_has_artwork(first.size().width > 0);
    window.set_info_artwork(first);
    let count = entries.len() as i32;
    window.set_info_artwork_items(ModelRc::new(VecModel::from(entries)));
    window.set_info_artwork_selected(if count == 0 {
        0
    } else {
        window.get_info_artwork_selected().clamp(0, count - 1)
    });
    let assessment = session.assessment_note();
    if !assessment.is_empty() {
        window.invoke_status_notice(assessment.into());
    }
    let status = match note {
        Some(note) => format!("{note} {assessment}"),
        None if !assessment.is_empty() => assessment.into(),
        None if count == 0 => "No artwork. Add one, or paste a picture from the clipboard.".into(),
        None => String::new(),
    };
    window.set_info_artwork_status(status.into());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_waits_for_the_active_job_before_new_work_can_start() {
        let mut state = State::default();
        let stop = Arc::new(AtomicBool::new(false));
        state.active = Some((1, stop.clone()));
        state.queue.push_back(Request {
            action: Action::Remove(0),
            note: None,
        });
        let old = state.generation;
        state.invalidate(true);
        assert!(stop.load(Ordering::Acquire));
        assert!(state.queue.is_empty());
        assert!(
            state.active.is_some(),
            "cancel must wait for worker acknowledgement"
        );
        state.queue.push_back(Request {
            action: Action::Open {
                source: "new-song.flac".into(),
                album: None,
            },
            note: None,
        });
        assert_eq!(state.finish(99, old), None);
        assert!(state.active.is_some());
        assert_eq!(state.finish(1, old), Some(false));
        assert!(state.active.is_none());
        assert_eq!(state.queue.len(), 1);
        let generation = state.generation;
        state.active = Some((2, Arc::new(AtomicBool::new(false))));
        assert_eq!(state.finish(2, generation), Some(true));
    }
    #[test]
    fn queued_actions_keep_click_order() {
        let mut state = State::default();
        state.queue.push_back(Request {
            action: Action::Add(vec!["first.png".into()]),
            note: None,
        });
        state.queue.push_back(Request {
            action: Action::Paste(vec![1, 2, 3]),
            note: None,
        });
        assert!(matches!(
            state.queue.pop_front().unwrap().action,
            Action::Add(_)
        ));
        assert!(matches!(
            state.queue.pop_front().unwrap().action,
            Action::Paste(_)
        ));
    }
}
