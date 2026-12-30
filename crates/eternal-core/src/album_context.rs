//! Explicit, revision-scoped observations; never inferred from XML metadata.
use crate::model::{Library, TrackId};
use crate::smart_limits::{build_random_candidate_order, RandomDraw};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumContextScope {
    pub library: String,
    pub source: String,
    /// Host revision covering membership, source order and relevant settings.
    pub revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedAlbumGroup {
    /// Host-mapped opaque key in this context, not a persistent native identity.
    pub key: u32,
    pub members: Vec<TrackId>,
}

/// Deserialization does not establish validity or native provenance.
/// The host must map captured tracks/keys explicitly and supply a truthful revision.
/// This is an optional Eternal carrier, not an Apple plist field or acquisition API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedAlbumContext {
    pub version: u32,
    pub scope: AlbumContextScope,
    pub provenance: String,
    pub complete: bool,
    pub groups: Vec<ObservedAlbumGroup>,
    pub source_order: Vec<TrackId>,
    /// Aligned host-mapped keys; source order is independent of member order.
    pub source_group_keys: Vec<u32>,
}

impl ObservedAlbumContext {
    pub fn validate(&self, library: &Library, expected: &AlbumContextScope) -> Result<(), String> {
        if self.version != 1 {
            return Err("Unsupported album context version".into());
        }
        if [
            &self.scope.library,
            &self.scope.source,
            &self.scope.revision,
            &self.provenance,
        ]
        .iter()
        .any(|s| s.trim().is_empty())
        {
            return Err("Missing album context scope or provenance".into());
        }
        if &self.scope != expected {
            return Err("Album context library, source or revision mismatch".into());
        }
        if !self.complete {
            return Err("Incomplete album context".into());
        }
        let mut keys = BTreeSet::new();
        let mut owners = BTreeMap::new();
        for group in &self.groups {
            if !keys.insert(group.key) {
                return Err("Duplicate album context group key".into());
            }
            if group.members.is_empty() {
                return Err("Empty album context group".into());
            }
            for id in &group.members {
                if !library.tracks.contains_key(id) {
                    return Err(format!("Track {id}: unknown album context member"));
                }
                if owners.insert(*id, group.key).is_some() {
                    return Err(format!("Track {id}: duplicate album context ownership"));
                }
            }
        }
        if self.source_order.len() != self.source_group_keys.len() {
            return Err("Album context keys do not cover source order".into());
        }
        let mut seen = BTreeSet::new();
        for (id, key) in self.source_order.iter().zip(&self.source_group_keys) {
            if !seen.insert(*id) {
                return Err(format!("Track {id}: duplicate album context source item"));
            }
            match owners.get(id) {
                None => return Err(format!("Track {id}: missing album context membership")),
                Some(owner) if owner != key => {
                    return Err(format!("Track {id}: album context source key mismatch"));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Validate on every use; retain source order and contiguous group boundaries.
    /// The host must advance its revision after relevant changes. No snapshot can
    /// automatically detect edits or settings changes outside that revision contract.
    pub fn build_random_order(
        &self,
        library: &Library,
        expected: &AlbumContextScope,
        draws: &[RandomDraw],
    ) -> Result<Vec<TrackId>, String> {
        self.validate(library, expected)?;
        build_random_candidate_order(&self.source_order, Some(&self.source_group_keys), draws)
    }
}
