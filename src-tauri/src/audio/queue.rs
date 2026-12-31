//! The play queue: order, shuffle and repeat. Pure logic, no audio.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// A queued track. `uid` stays unique even if the same track is queued twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub uid: u64,
    pub track_id: i64,
}

/// Entries are kept in playing order, 16 bytes each, so even a huge library
/// can be queued at once.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Queue {
    entries: Vec<Entry>,
    /// The order before shuffling, as uids. Empty while shuffle is off.
    original: Vec<u64>,
    current: Option<usize>,
    pub repeat: Repeat,
    next_uid: u64,
    /// Entries nobody asked for, added to keep the music going. What the user
    /// adds goes before them.
    #[serde(default)]
    suggested: HashSet<u64>,
}

impl Queue {
    fn make(&mut self, track_id: i64) -> Entry {
        self.next_uid += 1;
        Entry { uid: self.next_uid, track_id }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current(&self) -> Option<Entry> {
        self.entries.get(self.current?).copied()
    }

    pub fn is_shuffled(&self) -> bool {
        !self.original.is_empty()
    }

    /// Replaces the queue and selects `start`. An active shuffle stays on:
    /// the chosen track plays first and the rest follow in random order.
    pub fn replace(&mut self, track_ids: &[i64], start: usize) -> Option<Entry> {
        let shuffled = self.is_shuffled();
        self.entries = track_ids.iter().map(|&id| self.make(id)).collect();
        self.original.clear();
        self.suggested.clear();
        self.current = (!self.entries.is_empty()).then(|| start.min(self.entries.len() - 1));
        if shuffled {
            self.set_shuffle(true);
        }
        self.current()
    }

    /// Adds what the user chose: at the end, but before suggestions.
    pub fn append(&mut self, track_ids: &[i64]) {
        let asked_for = |uid: &u64| !self.suggested.contains(uid);
        let end = self.entries.iter().rposition(|e| asked_for(&e.uid)).map_or(0, |i| i + 1);
        let at = end.max(self.current.map_or(0, |i| i + 1));
        let original_at = self.original.iter().rposition(asked_for).map_or(0, |i| i + 1);
        let new: Vec<Entry> = track_ids.iter().map(|&id| self.make(id)).collect();
        if self.is_shuffled() {
            self.original.splice(original_at..original_at, new.iter().map(|e| e.uid));
        }
        self.entries.splice(at..at, new);
    }

    /// Adds songs nobody asked for, at the very end.
    pub fn suggest(&mut self, track_ids: &[i64]) {
        for &id in track_ids {
            let entry = self.make(id);
            self.entries.push(entry);
            self.suggested.insert(entry.uid);
            if self.is_shuffled() {
                self.original.push(entry.uid);
            }
        }
    }

    /// How many entries follow the current one.
    pub fn upcoming(&self) -> usize {
        self.entries.len() - self.current.map_or(0, |i| i + 1)
    }

    /// Inserts right after the current track.
    pub fn insert_next(&mut self, track_ids: &[i64]) {
        let at = self.current.map_or(0, |i| i + 1);
        let new: Vec<Entry> = track_ids.iter().map(|&id| self.make(id)).collect();
        if self.is_shuffled() {
            let anchor = self.current().and_then(|c| self.original.iter().position(|&u| u == c.uid));
            let at = anchor.map_or(self.original.len(), |i| i + 1);
            self.original.splice(at..at, new.iter().map(|e| e.uid));
        }
        self.entries.splice(at..at, new);
    }

    pub fn select(&mut self, uid: u64) -> Option<Entry> {
        self.current = Some(self.entries.iter().position(|e| e.uid == uid)?);
        self.current()
    }

    /// Removes an entry. If it was the current one, the one after it becomes
    /// current. Returns whether the current entry changed.
    pub fn remove(&mut self, uid: u64) -> bool {
        let Some(index) = self.entries.iter().position(|e| e.uid == uid) else { return false };
        self.entries.remove(index);
        self.original.retain(|&u| u != uid);
        self.suggested.remove(&uid);
        match self.current {
            Some(c) if index < c => self.current = Some(c - 1),
            Some(c) if index == c => {
                self.current = (index < self.entries.len()).then_some(index);
                return true;
            }
            _ => {}
        }
        false
    }

    pub fn move_entry(&mut self, from: usize, to: usize) {
        if from >= self.entries.len() {
            return;
        }
        let playing = self.current().map(|e| e.uid);
        let entry = self.entries.remove(from);
        // Giving a suggestion a place makes it the user's choice.
        self.suggested.remove(&entry.uid);
        self.entries.insert(to.min(self.entries.len()), entry);
        self.current = playing.and_then(|uid| self.entries.iter().position(|e| e.uid == uid));
    }

    /// Drops everything after the current track.
    pub fn clear_upcoming(&mut self) {
        let keep = self.current.map_or(0, |i| i + 1);
        let dropped: HashSet<u64> = self.entries.drain(keep..).map(|e| e.uid).collect();
        self.original.retain(|u| !dropped.contains(u));
        self.suggested.retain(|u| !dropped.contains(u));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.original.clear();
        self.suggested.clear();
        self.current = None;
    }

    /// Shuffling keeps the current track playing and moves it to the front.
    /// Turning it off restores the original order.
    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.is_shuffled() || self.entries.is_empty() {
            return;
        }
        let playing = self.current().map(|e| e.uid);
        if on {
            self.original = self.entries.iter().map(|e| e.uid).collect();
            if let Some(index) = self.current {
                self.entries.swap(0, index);
                fastrand::shuffle(&mut self.entries[1..]);
            } else {
                fastrand::shuffle(&mut self.entries);
            }
        } else {
            let rank: std::collections::HashMap<u64, usize> =
                self.original.drain(..).enumerate().map(|(i, uid)| (uid, i)).collect();
            self.entries.sort_by_key(|e| rank.get(&e.uid).copied().unwrap_or(usize::MAX));
        }
        self.current = playing.and_then(|uid| self.entries.iter().position(|e| e.uid == uid));
    }

    /// The entry that follows when the current one ends by itself.
    pub fn peek_next(&self) -> Option<Entry> {
        let current = self.current?;
        match self.repeat {
            Repeat::One => self.current(),
            Repeat::All => self.entries.get((current + 1) % self.entries.len()).copied(),
            Repeat::Off => self.entries.get(current + 1).copied(),
        }
    }

    /// The next button: skips ahead even when repeating one track.
    pub fn skip_next(&mut self) -> Option<Entry> {
        let next = self.current.map_or(0, |i| i + 1);
        let next = if next < self.entries.len() {
            next
        } else if self.repeat == Repeat::All || self.repeat == Repeat::One {
            0
        } else {
            return None;
        };
        self.current = (next < self.entries.len()).then_some(next);
        self.current()
    }

    pub fn skip_previous(&mut self) -> Option<Entry> {
        let current = self.current?;
        self.current = Some(match current {
            0 if self.repeat == Repeat::All => self.entries.len() - 1,
            0 => 0,
            i => i - 1,
        });
        self.current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(n: i64) -> Queue {
        let mut q = Queue::default();
        q.replace(&(0..n).collect::<Vec<_>>(), 0);
        q
    }

    fn order(q: &Queue) -> Vec<i64> {
        q.entries().iter().map(|e| e.track_id).collect()
    }

    #[test]
    fn repeat_modes_choose_the_follower() {
        let mut q = queue(2);
        assert_eq!(q.peek_next().unwrap().track_id, 1);
        q.skip_next();
        assert_eq!(q.peek_next(), None);
        assert_eq!(q.clone().skip_next(), None);
        q.repeat = Repeat::All;
        assert_eq!(q.peek_next().unwrap().track_id, 0);
        q.repeat = Repeat::One;
        assert_eq!(q.peek_next().unwrap().track_id, 1);
        assert_eq!(q.skip_next().unwrap().track_id, 0);
    }

    #[test]
    fn shuffle_keeps_the_current_track_and_can_be_undone() {
        let mut q = queue(50);
        q.select(q.entries()[20].uid);
        q.set_shuffle(true);
        assert_eq!(q.current().unwrap().track_id, 20);
        assert_eq!(q.current_index(), Some(0));
        assert_ne!(order(&q), (0..50).collect::<Vec<_>>());
        q.append(&[99]);
        q.insert_next(&[77]);
        q.set_shuffle(false);
        assert_eq!(q.current().unwrap().track_id, 20);
        let mut expected: Vec<i64> = (0..50).collect();
        expected.insert(21, 77);
        expected.push(99);
        assert_eq!(order(&q), expected);
    }

    #[test]
    fn a_new_queue_stays_shuffled() {
        let mut q = queue(5);
        q.set_shuffle(true);
        q.replace(&(0..40).collect::<Vec<_>>(), 7);
        assert!(q.is_shuffled());
        assert_eq!(q.current().unwrap().track_id, 7);
    }

    #[test]
    fn removing_and_moving_track_the_current_entry() {
        let mut q = queue(5);
        q.select(q.entries()[2].uid);
        assert!(!q.remove(q.entries()[0].uid));
        assert_eq!(q.current().unwrap().track_id, 2);
        q.move_entry(1, 3);
        assert_eq!(order(&q), [1, 3, 4, 2]);
        assert_eq!(q.current().unwrap().track_id, 2);
        assert!(q.remove(q.current().unwrap().uid));
        assert_eq!(q.current(), None);
    }

    #[test]
    fn duplicates_are_told_apart() {
        let mut q = Queue::default();
        q.replace(&[5, 5, 5], 1);
        q.remove(q.entries()[2].uid);
        assert_eq!((q.len(), q.current_index()), (2, Some(1)));
        q.clear_upcoming();
        assert_eq!(q.len(), 2);
    }

    #[test]
    fn the_users_songs_go_before_suggestions() {
        let mut q = Queue::default();
        q.replace(&[1], 0);
        q.suggest(&[10, 11, 12]);
        q.append(&[2]);
        q.append(&[3]);
        q.insert_next(&[4]);
        assert_eq!(order(&q), [1, 4, 2, 3, 10, 11, 12]);
        // Once a suggestion plays, new songs go after it.
        q.select(q.entries()[4].uid);
        q.append(&[5]);
        assert_eq!(order(&q), [1, 4, 2, 3, 10, 5, 11, 12]);
        assert_eq!(q.upcoming(), 3);
        // A suggestion the user moved counts as chosen.
        q.move_entry(7, 6);
        q.append(&[6]);
        assert_eq!(order(&q), [1, 4, 2, 3, 10, 5, 12, 6, 11]);
        q.set_shuffle(true);
        q.append(&[7]);
        q.set_shuffle(false);
        assert_eq!(order(&q).last(), Some(&11));
        q.clear_upcoming();
        q.append(&[8]);
        assert_eq!(order(&q).last(), Some(&8));
    }

    #[test]
    fn an_empty_queue_is_safe() {
        let mut q = Queue::default();
        assert_eq!(q.replace(&[], 3), None);
        q.set_shuffle(true);
        q.move_entry(0, 1);
        assert!(q.peek_next().is_none() && q.skip_next().is_none() && q.skip_previous().is_none());
    }
}
