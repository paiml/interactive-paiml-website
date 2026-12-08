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
