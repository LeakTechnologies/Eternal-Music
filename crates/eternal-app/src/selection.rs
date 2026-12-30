//! Identity-based, session-only selection for list rows.
use std::collections::HashSet;
use std::hash::Hash;

pub struct Selection<K> {
    selected: HashSet<K>,
    anchor: Option<K>,
}
impl<K> Default for Selection<K> {
    fn default() -> Self {
        Self {
            selected: HashSet::new(),
            anchor: None,
        }
    }
}
impl<K: Copy + Eq + Hash> Selection<K> {
    pub fn contains(&self, key: K) -> bool {
        self.selected.contains(&key)
    }
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }
    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }
    pub fn reconcile(&mut self, keys: &[K]) {
        let visible: HashSet<_> = keys.iter().copied().collect();
        self.selected.retain(|key| visible.contains(key));
        if self.anchor.is_some_and(|key| !visible.contains(&key)) {
            self.anchor = None;
        }
    }
    pub fn select_all(&mut self, keys: &[K]) {
        self.selected = keys.iter().copied().collect();
        self.anchor = keys.first().copied();
    }
    pub fn add_keys(&mut self, keys: &[K]) {
        self.selected.extend(keys.iter().copied());
    }
    pub fn remove_keys(&mut self, keys: &[K]) {
        for key in keys {
            self.selected.remove(key);
        }
    }
    pub fn all_contained(&self, keys: &[K]) -> bool {
        !keys.is_empty() && keys.iter().all(|key| self.selected.contains(key))
    }
    pub fn any_contained(&self, keys: &[K]) -> bool {
        keys.iter().any(|key| self.selected.contains(key))
    }
    pub fn anchor_row(&self, keys: &[K]) -> Option<usize> {
        let anchor = self.anchor?;
        keys.iter().position(|key| *key == anchor)
    }
    pub fn set_anchor(&mut self, key: Option<K>) {
        self.anchor = key;
    }
    pub fn select(&mut self, keys: &[K], row: i32, control: bool, shift: bool, context: bool) {
        let Some(key) = usize::try_from(row)
            .ok()
            .and_then(|row| keys.get(row))
            .copied()
        else {
            return;
        };
        if context && self.contains(key) {
            return;
        }
        if shift && !context {
            let end = row as usize;
            let start = self
                .anchor
                .and_then(|anchor| keys.iter().position(|key| *key == anchor))
                .unwrap_or(end);
            if !control {
                self.selected.clear();
            }
            self.selected
                .extend(keys[start.min(end)..=start.max(end)].iter().copied());
            if self.anchor.is_none() {
                self.anchor = Some(key);
            }
        } else if control && !context {
            if !self.selected.remove(&key) {
                self.selected.insert(key);
            }
            self.anchor = Some(key);
        } else {
            self.selected.clear();
            self.selected.insert(key);
            self.anchor = Some(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chosen(s: &Selection<i32>, keys: &[i32]) -> Vec<i32> {
        keys.iter()
            .copied()
            .filter(|key| s.contains(*key))
            .collect()
    }
    #[test]
    fn control_toggles_without_losing_other_rows() {
        let mut s = Selection::default();
        let keys = [10, 20, 30];
        s.select(&keys, 0, false, false, false);
        s.select(&keys, 2, true, false, false);
        assert_eq!(chosen(&s, &keys), vec![10, 30]);
        s.select(&keys, 0, true, false, false);
        assert_eq!(chosen(&s, &keys), vec![30]);
    }
    #[test]
    fn shift_range_keeps_its_original_anchor() {
        let mut s = Selection::default();
        let keys = [10, 20, 30, 40, 50];
        s.select(&keys, 2, false, false, false);
        s.select(&keys, 4, false, true, false);
        assert_eq!(chosen(&s, &keys), vec![30, 40, 50]);
        s.select(&keys, 0, false, true, false);
        assert_eq!(chosen(&s, &keys), vec![10, 20, 30]);
    }
    #[test]
    fn control_shift_adds_a_range() {
        let mut s = Selection::default();
        let keys = [10, 20, 30, 40, 50];
        s.select(&keys, 0, false, false, false);
        s.select(&keys, 3, true, false, false);
        s.select(&keys, 4, true, true, false);
        assert_eq!(chosen(&s, &keys), vec![10, 40, 50]);
    }
    #[test]
    fn context_preserves_a_group_but_selects_an_unselected_row() {
        let mut s = Selection::default();
        let keys = [10, 20, 30];
        s.select_all(&keys[..2]);
        s.select(&keys, 1, false, false, true);
        assert_eq!(chosen(&s, &keys), vec![10, 20]);
        s.select(&keys, 2, false, false, true);
        assert_eq!(chosen(&s, &keys), vec![30]);
    }
    #[test]
    fn sorting_keeps_identity_and_filtering_drops_hidden_rows() {
        let mut s = Selection::default();
        let keys = [10, 20, 30];
        s.select_all(&keys);
        s.reconcile(&[30, 10]);
        assert_eq!(chosen(&s, &[30, 10]), vec![30, 10]);
        s.reconcile(&[20]);
        assert!(chosen(&s, &[20]).is_empty());
    }
    #[test]
    fn album_bulk_operations_share_the_row_selection() {
        let mut s = Selection::default();
        let keys = [10, 20, 30, 40];
        s.add_keys(&keys[..2]);
        assert!(s.all_contained(&keys[..2]));
        assert!(s.any_contained(&keys[1..3]));
        s.add_keys(&keys[2..]);
        assert!(s.all_contained(&keys));
        s.remove_keys(&keys[1..3]);
        assert_eq!(chosen(&s, &keys), vec![10, 40]);
        s.select_all(&keys[..2]);
        assert_eq!(s.anchor_row(&keys), Some(0));
    }

    #[test]
    fn repeated_tracks_can_have_distinct_occurrence_keys() {
        let mut s = Selection::default();
        let keys = [(10, 0), (10, 1)];
        s.select(&keys, 1, false, false, false);
        assert!(!s.contains(keys[0]));
        assert!(s.contains(keys[1]));
        s.clear();
        assert!(!s.contains(keys[1]));
    }
}
