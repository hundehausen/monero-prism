use serde::Serialize;
use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

struct Entry {
    value: Box<dyn Any + Send + Sync>,
    bytes: usize,
    expires: Instant,
    seq: u64,
}

struct Inner {
    map: HashMap<String, Entry>,
    bytes: usize,
    seq: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CacheStats {
    pub entries: usize,
    pub bytes: usize,
    pub max_bytes: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

/// A small bounded in-memory cache. Every value is type-erased so one byte
/// budget covers everything the explorer remembers.
pub struct Cache {
    inner: Mutex<Inner>,
    max_bytes: usize,
}

impl Cache {
    pub fn new(max_bytes: usize) -> Cache {
        Cache {
            inner: Mutex::new(Inner {
                map: HashMap::new(),
                bytes: 0,
                seq: 0,
                hits: 0,
                misses: 0,
                evictions: 0,
            }),
            max_bytes,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Fetch a cached `Arc<T>`. Returns `None` when absent, expired or of a
    /// different type under the same key.
    pub fn get<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        let now = Instant::now();
        let mut inner = self.lock();
        let expired = match inner.map.get(key) {
            Some(e) => e.expires <= now,
            None => {
                inner.misses += 1;
                return None;
            }
        };
        if expired {
            if let Some(e) = inner.map.remove(key) {
                inner.bytes = inner.bytes.saturating_sub(e.bytes);
            }
            inner.misses += 1;
            return None;
        }
        inner.seq += 1;
        let seq = inner.seq;
        let found = match inner.map.get_mut(key) {
            Some(e) => match e.value.downcast_ref::<Arc<T>>() {
                Some(v) => {
                    e.seq = seq;
                    Some(v.clone())
                }
                None => None,
            },
            None => None,
        };
        if found.is_some() {
            inner.hits += 1;
        } else {
            inner.misses += 1;
        }
        found
    }

    pub fn insert<T: Any + Send + Sync>(
        &self,
        key: &str,
        value: Arc<T>,
        bytes: usize,
        ttl: Duration,
    ) {
        if ttl.is_zero() {
            return;
        }
        let bytes = bytes.max(128);
        if bytes > self.max_bytes {
            return;
        }
        let boxed: Box<dyn Any + Send + Sync> = Box::new(value);
        let now = Instant::now();
        let mut inner = self.lock();
        if let Some(old) = inner.map.remove(key) {
            inner.bytes = inner.bytes.saturating_sub(old.bytes);
        }
        let expired: Vec<String> = inner
            .map
            .iter()
            .filter(|(_, e)| e.expires <= now)
            .map(|(k, _)| k.clone())
            .collect();
        for k in expired {
            if let Some(e) = inner.map.remove(&k) {
                inner.bytes = inner.bytes.saturating_sub(e.bytes);
            }
        }
        while inner.bytes.saturating_add(bytes) > self.max_bytes && !inner.map.is_empty() {
            let victim = inner
                .map
                .iter()
                .min_by_key(|(_, e)| (e.seq, e.expires))
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    if let Some(e) = inner.map.remove(&k) {
                        inner.bytes = inner.bytes.saturating_sub(e.bytes);
                        inner.evictions += 1;
                    }
                }
                None => break,
            }
        }
        inner.seq += 1;
        let seq = inner.seq;
        inner.map.insert(
            key.to_string(),
            Entry {
                value: boxed,
                bytes,
                expires: now + ttl,
                seq,
            },
        );
        inner.bytes = inner.bytes.saturating_add(bytes);
    }

    pub fn stats(&self) -> CacheStats {
        let inner = self.lock();
        CacheStats {
            entries: inner.map.len(),
            bytes: inner.bytes,
            max_bytes: self.max_bytes,
            hits: inner.hits,
            misses: inner.misses,
            evictions: inner.evictions,
        }
    }
}

pub fn json_size<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).map(|v| v.len()).unwrap_or(1024)
}
