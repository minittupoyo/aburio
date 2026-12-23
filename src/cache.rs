//! 件数と保持時間に上限のあるメモリキャッシュ

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// 件数が少ないので線形に探す。末尾ほど最近使ったもの
pub struct Cache<K, V> {
    entries: Mutex<Vec<(K, Instant, V)>>,
    capacity: usize,
    ttl: Duration,
}

impl<K: PartialEq, V: Clone> Cache<K, V> {
    pub fn new(capacity: usize, ttl: Duration) -> Self {
        Self {
            entries: Mutex::default(),
            capacity,
            ttl,
        }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        let mut entries = self.entries.lock().unwrap();
        let index = entries.iter().position(|(k, ..)| k == key)?;
        let entry = entries.remove(index);
        if entry.1.elapsed() >= self.ttl {
            return None;
        }
        let value = entry.2.clone();
        entries.push(entry);
        Some(value)
    }

    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }

    pub fn insert(&self, key: K, value: V) {
        let mut entries = self.entries.lock().unwrap();
        entries.retain(|(k, ..)| *k != key);
        entries.push((key, Instant::now(), value));
        if entries.len() > self.capacity {
            entries.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_least_recently_used_and_expired() {
        let cache = Cache::new(2, Duration::from_secs(60));
        cache.insert(1, "a");
        cache.insert(2, "b");
        assert_eq!(cache.get(&1), Some("a"));
        cache.insert(3, "c");
        assert_eq!(cache.get(&2), None);
        assert_eq!(cache.get(&1), Some("a"));

        let expired = Cache::new(2, Duration::ZERO);
        expired.insert(1, "a");
        assert_eq!(expired.get(&1), None);
    }
}
