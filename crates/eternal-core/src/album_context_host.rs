//! Host-side lifecycle for explicit observations, independent of native tooling.
use crate::album_context::{AlbumContextScope, ObservedAlbumContext};
use crate::model::Library;
use crate::smart_limits::RandomDraw;

/// A verified source adapter must advance its revision for every relevant external
/// event, including edits later undone, settings and candidate-source changes.
/// Revision tokens must identify the provider/source instance as well as its
/// state; a provider restart must not silently reuse an earlier token.
/// XML metadata alone cannot implement this contract for original native groups.
pub trait AlbumContextProvider {
    fn source_revision(&mut self) -> Result<String, String>;
    fn acquire(
        &mut self,
        library: &Library,
        scope: &AlbumContextScope,
    ) -> Result<ObservedAlbumContext, String>;
}

/// One library/session, one cached source. No on-disk persistence or native
/// acquisition is implied. Supply a fresh session identity after restarting.
/// Full-library comparison conservatively catches public-field edits even when
/// Library::revision was not bumped; unseen edit-and-undo history requires the
/// provider revision or an explicit invalidate notification.
pub struct AlbumContextHost {
    library_identity: String,
    session: String,
    generation: u64,
    state: Option<(Vec<u8>, String, String)>,
    context: Option<ObservedAlbumContext>,
}

impl AlbumContextHost {
    pub fn new(library_identity: String, session: String) -> Result<Self, String> {
        if library_identity.trim().is_empty() || session.trim().is_empty() {
            return Err("Missing album context library/session identity".into());
        }
        Ok(Self {
            library_identity,
            session,
            generation: 0,
            state: None,
            context: None,
        })
    }

    /// Notify even if an operation restores identical final metadata.
    pub fn invalidate(&mut self) -> Result<(), String> {
        self.context = None;
        self.state = None;
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or("Album context generation exhausted")?;
        Ok(())
    }

    fn context(
        &mut self,
        library: &Library,
        source: &str,
        provider: &mut impl AlbumContextProvider,
    ) -> Result<&ObservedAlbumContext, String> {
        if source.trim().is_empty() {
            self.invalidate()?;
            return Err("Missing album context source identity".into());
        }
        let revision = match provider.source_revision() {
            Ok(value) if !value.trim().is_empty() => value,
            Ok(_) => {
                self.invalidate()?;
                return Err("Missing external album context revision".into());
            }
            Err(error) => {
                self.invalidate()?;
                return Err(error);
            }
        };
        let bytes = serde_json::to_vec(library).map_err(|error| {
            // Library is composed of serializable domain values.
            self.context = None;
            self.state = None;
            format!("Cannot snapshot album context library: {error}")
        })?;
        let state = (bytes, source.to_owned(), revision);
        if self.state.as_ref() != Some(&state) {
            self.invalidate()?;
            self.state = Some(state);
        }
        let scope = AlbumContextScope {
            library: self.library_identity.clone(),
            source: source.to_owned(),
            revision: format!("{}:{}", self.session, self.generation),
        };
        if self.context.is_none() {
            let captured = match provider.acquire(library, &scope) {
                Ok(value) => value,
                Err(error) => {
                    self.invalidate()?;
                    return Err(error);
                }
            };
            let after = match provider.source_revision() {
                Ok(value) => value,
                Err(error) => {
                    self.invalidate()?;
                    return Err(error);
                }
            };
            if self.state.as_ref().map(|s| s.2.as_str()) != Some(after.as_str()) {
                self.invalidate()?;
                return Err("Album context source changed during acquisition".into());
            }
            if let Err(error) = captured.validate(library, &scope) {
                self.invalidate()?;
                return Err(error);
            }
            self.context = Some(captured);
        }
        Ok(self.context.as_ref().expect("validated context installed"))
    }

    /// Refresh if needed, then validate/replay using explicit observed draws.
    /// This does not generate draws or infer native groups.
    pub fn build_random_order(
        &mut self,
        library: &Library,
        source: &str,
        provider: &mut impl AlbumContextProvider,
        draws: &[RandomDraw],
    ) -> Result<Vec<crate::TrackId>, String> {
        let context = self.context(library, source, provider)?;
        context.build_random_order(library, &context.scope, draws)
    }
}
