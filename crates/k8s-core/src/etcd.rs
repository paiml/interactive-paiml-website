//! Deterministic revisioned `etcd` key-value store backed by `BTreeMap` with a bounded watch queue.

use std::collections::{BTreeMap, VecDeque};

const MAX_WATCH_HISTORY: usize = 256;

/// Event emitted into the `etcd` watch stream on every mutation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchKind {
    Put,
    Delete,
}

/// Revisioned `etcd` watch event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchEvent {
    pub revision: u64,
    pub kind: WatchKind,
    pub key: String,
    pub value: Option<String>,
}

/// Deterministic revisioned `etcd` store (`BTreeMap` only).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EtcdStore {
    pub revision: u64,
    pub kv: BTreeMap<String, (u64, String)>,
    pub watch_queue: VecDeque<WatchEvent>,
}

impl EtcdStore {
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<String>) -> u64 {
        let key = key.into();
        let value = value.into();
        self.revision += 1;
        let rev = self.revision;
        self.kv.insert(key.clone(), (rev, value.clone()));
        self.push_event(WatchEvent {
            revision: rev,
            kind: WatchKind::Put,
            key,
            value: Some(value),
        });
        rev
    }

    pub fn delete(&mut self, key: &str) -> Option<u64> {
        self.kv.remove(key)?;
        self.revision += 1;
        let rev = self.revision;
        self.push_event(WatchEvent {
            revision: rev,
            kind: WatchKind::Delete,
            key: key.to_string(),
            value: None,
        });
        Some(rev)
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.kv.get(key).map(|(_, v)| v.as_str())
    }

    #[must_use]
    pub fn watch_since(&self, rev: u64) -> Vec<&WatchEvent> {
        self.watch_queue
            .iter()
            .filter(|e| e.revision > rev)
            .collect()
    }

    fn push_event(&mut self, ev: WatchEvent) {
        self.watch_queue.push_back(ev);
        if self.watch_queue.len() > MAX_WATCH_HISTORY {
            self.watch_queue.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_success_path_and_watch_since_strict_boundary() {
        let mut s = EtcdStore::default();
        assert_eq!(s.put("a", "1"), 1);
        assert_eq!(s.put("b", "2"), 2);
        assert_eq!(s.delete("a"), Some(3));
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some("2"));
        assert_eq!(s.delete("a"), None);
        assert_eq!(s.revision, 3);

        let since2 = s.watch_since(2);
        assert_eq!(since2.len(), 1);
        assert_eq!(since2[0].revision, 3);
        assert_eq!(since2[0].kind, WatchKind::Delete);
        assert_eq!(since2[0].key, "a");
        assert_eq!(since2[0].value, None);

        assert_eq!(s.watch_since(0).len(), 3);
    }
}
