//! A small in-memory cache: bounded in size and in age.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

pub struct Cache<K, V> {
    entries: Mutex<HashMap<K, (Instant, V)>>,
    capacity: usize,
    lifetime: Duration,
}

impl<K: Hash + Eq + Clone, V: Clone> Cache<K, V> {
    pub fn new(capacity: usize, lifetime: Duration) -> Self {
        Self { entries: Mutex::new(HashMap::new()), capacity, lifetime }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        let entries = self.entries.lock();
        let (stored, value) = entries.get(key)?;
        (stored.elapsed() < self.lifetime).then(|| value.clone())
    }

    pub fn put(&self, key: K, value: V) {
        let mut entries = self.entries.lock();
        if entries.len() >= self.capacity && !entries.contains_key(&key) {
            entries.retain(|_, (stored, _)| stored.elapsed() < self.lifetime);
            let oldest = entries.iter().min_by_key(|(_, (stored, _))| *stored).map(|(k, _)| k.clone());
            if let (true, Some(oldest)) = (entries.len() >= self.capacity, oldest) {
                entries.remove(&oldest);
            }
        }
        entries.insert(key, (Instant::now(), value));
    }

    pub fn clear(&self) {
        self.entries.lock().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_within_its_size_and_forgets_the_oldest() {
        let c = Cache::new(2, Duration::from_secs(60));
        for n in 0..3 {
            c.put(n, n * 10);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!((c.get(&0), c.get(&1), c.get(&2)), (None, Some(10), Some(20)));
    }

    #[test]
    fn entries_expire() {
        let c = Cache::new(2, Duration::ZERO);
        c.put(1, 1);
        assert_eq!(c.get(&1), None);
    }
}
