use serde::Serialize;
use std::any::Any;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};
use tokio::sync::Mutex as AsyncMutex;

const TARGET_SHARD_BYTES: usize = 16 * 1024 * 1024;
const MAX_SHARDS: usize = 16;

/// Typed cache keys shared by the cache and single-flight coordinator.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CacheKey {
    Info,
    InfoExtra,
    ExtraDown,
    HeaderHeight(u64),
    HeaderHash(String),
    HeaderLast,
    HeadersRange {
        start: u64,
        end: u64,
    },
    BlockHeight(u64),
    BlockHash(String),
    Tx(String),
    /// Request-coalescing key for batched transaction lookups; never cached.
    TxBatch(String),
    PoolStats,
    PoolHashes,
    Fee,
    Emission(u64),
    Outs(String),
    AltHeaderHash(String),
    AltBlocks,
    MempoolBase,
}

struct Node {
    key: CacheKey,
    value: Box<dyn Any + Send + Sync>,
    bytes: usize,
    expires: Instant,
    id: u64,
    prev: Option<usize>,
    next: Option<usize>,
}

struct Shard {
    max_bytes: usize,
    map: HashMap<CacheKey, usize>,
    nodes: Vec<Option<Node>>,
    free: Vec<usize>,
    head: Option<usize>,
    tail: Option<usize>,
    expiry: BTreeSet<(Instant, u64, usize)>,
    next_id: u64,
    bytes: usize,
    entries: usize,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl Shard {
    fn new(max_bytes: usize) -> Shard {
        Shard {
            max_bytes,
            map: HashMap::new(),
            nodes: Vec::new(),
            free: Vec::new(),
            head: None,
            tail: None,
            expiry: BTreeSet::new(),
            next_id: 0,
            bytes: 0,
            entries: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    fn unlink(&mut self, slot: usize, prev: Option<usize>, next: Option<usize>) {
        match prev {
            Some(prev_slot) => {
                if let Some(node) = self.nodes[prev_slot].as_mut() {
                    node.next = next;
                }
            }
            None => self.head = next,
        }
        match next {
            Some(next_slot) => {
                if let Some(node) = self.nodes[next_slot].as_mut() {
                    node.prev = prev;
                }
            }
            None => self.tail = prev,
        }
        if let Some(node) = self.nodes[slot].as_mut() {
            node.prev = None;
            node.next = None;
        }
    }

    fn link_front(&mut self, slot: usize) {
        let old_head = self.head;
        if let Some(node) = self.nodes[slot].as_mut() {
            node.prev = None;
            node.next = old_head;
        }
        if let Some(head_slot) = old_head
            && let Some(node) = self.nodes[head_slot].as_mut()
        {
            node.prev = Some(slot);
        }
        self.head = Some(slot);
        if self.tail.is_none() {
            self.tail = Some(slot);
        }
    }

    fn touch(&mut self, slot: usize) {
        if self.head == Some(slot) {
            return;
        }
        let (prev, next) = match self.nodes.get(slot).and_then(Option::as_ref) {
            Some(node) => (node.prev, node.next),
            None => return,
        };
        self.unlink(slot, prev, next);
        self.link_front(slot);
    }

    fn remove_slot(&mut self, slot: usize) -> Option<Node> {
        let node = self.nodes.get_mut(slot)?.take()?;
        self.map.remove(&node.key);
        self.expiry.remove(&(node.expires, node.id, slot));
        self.unlink(slot, node.prev, node.next);
        self.bytes = self.bytes.saturating_sub(node.bytes);
        self.entries = self.entries.saturating_sub(1);
        self.free.push(slot);
        Some(node)
    }

    fn purge_expired(&mut self, now: Instant) {
        while let Some((expires, id, slot)) = self.expiry.first().cloned() {
            if expires > now {
                break;
            }
            let live = self
                .nodes
                .get(slot)
                .and_then(Option::as_ref)
                .is_some_and(|node| node.id == id && node.expires == expires);
            if live {
                self.remove_slot(slot);
            } else {
                self.expiry.remove(&(expires, id, slot));
            }
        }
    }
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
///
/// Keys are sharded to reduce lock contention while the sum of shard budgets
/// still enforces the global byte cap. Each shard tracks LRU order in O(1) and
/// expiry in O(log n), avoiding full-table scans on insert or eviction.
pub struct Cache {
    shards: Box<[Mutex<Shard>]>,
    max_bytes: usize,
    flights: Mutex<HashMap<CacheKey, Weak<AsyncMutex<()>>>>,
    generation: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Cache {
    pub fn new(max_bytes: usize) -> Cache {
        let shard_count = (max_bytes / TARGET_SHARD_BYTES)
            .clamp(1, MAX_SHARDS)
            .next_power_of_two()
            .min(MAX_SHARDS);
        let base_budget = max_bytes / shard_count;
        let remainder = max_bytes % shard_count;
        let shards = (0..shard_count)
            .map(|index| {
                let budget = base_budget + usize::from(index < remainder);
                Mutex::new(Shard::new(budget))
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Cache {
            shards,
            max_bytes,
            flights: Mutex::new(HashMap::new()),
            generation: AtomicU64::new(0),
        }
    }

    fn shard_for(&self, key: &CacheKey) -> &Mutex<Shard> {
        if self.shards.len() == 1 {
            return &self.shards[0];
        }
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        &self.shards[(hasher.finish() as usize) % self.shards.len()]
    }

    /// Fetch a cached `Arc<T>`. Returns `None` when absent, expired or of a
    /// different type under the same key.
    pub fn get<T: Any + Send + Sync>(&self, key: &CacheKey) -> Option<Arc<T>> {
        let mut shard = lock(self.shard_for(key));
        let now = Instant::now();
        let Some(slot) = shard.map.get(key).copied() else {
            shard.misses = shard.misses.saturating_add(1);
            return None;
        };
        let expired = shard
            .nodes
            .get(slot)
            .and_then(Option::as_ref)
            .is_some_and(|node| node.expires <= now);
        if expired {
            shard.remove_slot(slot);
            shard.misses = shard.misses.saturating_add(1);
            return None;
        }
        let found = shard
            .nodes
            .get(slot)
            .and_then(Option::as_ref)
            .and_then(|node| node.value.downcast_ref::<Arc<T>>())
            .cloned();
        match found {
            Some(value) => {
                shard.touch(slot);
                shard.hits = shard.hits.saturating_add(1);
                Some(value)
            }
            None => {
                shard.misses = shard.misses.saturating_add(1);
                None
            }
        }
    }

    pub fn insert<T: Any + Send + Sync>(
        &self,
        key: CacheKey,
        value: Arc<T>,
        bytes: usize,
        ttl: Duration,
    ) {
        self.insert_current(key, value, bytes, ttl, self.generation());
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn insert_current<T: Any + Send + Sync>(
        &self,
        key: CacheKey,
        value: Arc<T>,
        bytes: usize,
        ttl: Duration,
        generation: u64,
    ) {
        if ttl.is_zero() {
            return;
        }
        let bytes = bytes.max(128);
        if bytes > self.max_bytes {
            return;
        }
        let mut shard = lock(self.shard_for(&key));
        if bytes > shard.max_bytes || generation != self.generation() {
            return;
        }
        let now = Instant::now();
        shard.purge_expired(now);
        if let Some(slot) = shard.map.get(&key).copied() {
            shard.remove_slot(slot);
        }
        while shard.bytes.saturating_add(bytes) > shard.max_bytes {
            let Some(tail) = shard.tail else {
                break;
            };
            if shard.remove_slot(tail).is_some() {
                shard.evictions = shard.evictions.saturating_add(1);
            } else {
                break;
            }
        }
        if shard.bytes.saturating_add(bytes) > shard.max_bytes {
            return;
        }
        shard.next_id = shard.next_id.saturating_add(1);
        let id = shard.next_id;
        let expires = now + ttl;
        let node = Node {
            key,
            value: Box::new(value),
            bytes,
            expires,
            id,
            prev: None,
            next: None,
        };
        let slot = match shard.free.pop() {
            Some(slot) => {
                let map_key = node.key.clone();
                shard.nodes[slot] = Some(node);
                shard.map.insert(map_key, slot);
                slot
            }
            None => {
                let map_key = node.key.clone();
                shard.nodes.push(Some(node));
                let slot = shard.nodes.len() - 1;
                shard.map.insert(map_key, slot);
                slot
            }
        };
        shard.link_front(slot);
        shard.expiry.insert((expires, id, slot));
        shard.bytes = shard.bytes.saturating_add(bytes);
        shard.entries = shard.entries.saturating_add(1);
    }

    /// Run a single loader for concurrent misses of the same key and cache the
    /// successful result. Waiters re-check the cache after acquiring the flight.
    pub async fn get_or_load<T, E, F, Fut>(
        &self,
        key: CacheKey,
        ttl: Duration,
        load: F,
    ) -> Result<Arc<T>, E>
    where
        T: Any + Send + Sync,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<(Arc<T>, usize), E>>,
    {
        if let Some(value) = self.get::<T>(&key) {
            return Ok(value);
        }
        let flight = self.flight(&key);
        let _guard = flight.lock_owned().await;
        if let Some(value) = self.get::<T>(&key) {
            return Ok(value);
        }
        let generation = self.generation();
        let (value, bytes) = load().await?;
        // A fresh get_info can itself advance the generation.
        if key == CacheKey::Info {
            self.insert(key, value.clone(), bytes, ttl);
        } else {
            self.insert_current(key, value.clone(), bytes, ttl, generation);
        }
        Ok(value)
    }

    // Only active requests keep a strong reference. Cancellation releases the lock too.
    pub fn flight(&self, key: &CacheKey) -> Arc<AsyncMutex<()>> {
        let mut flights = lock(&self.flights);
        if let Some(lock) = flights.get(key).and_then(Weak::upgrade) {
            return lock;
        }
        flights.retain(|_, lock| lock.strong_count() > 0);
        let lock = Arc::new(AsyncMutex::new(()));
        flights.insert(key.clone(), Arc::downgrade(&lock));
        lock
    }

    pub fn stats(&self) -> CacheStats {
        let mut stats = CacheStats {
            entries: 0,
            bytes: 0,
            max_bytes: self.max_bytes,
            hits: 0,
            misses: 0,
            evictions: 0,
        };
        for shard in &self.shards {
            let shard = lock(shard);
            stats.entries = stats.entries.saturating_add(shard.entries);
            stats.bytes = stats.bytes.saturating_add(shard.bytes);
            stats.hits = stats.hits.saturating_add(shard.hits);
            stats.misses = stats.misses.saturating_add(shard.misses);
            stats.evictions = stats.evictions.saturating_add(shard.evictions);
        }
        stats
    }

    pub fn invalidate_chain(&self, reorg: bool) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        for shard in &self.shards {
            let mut shard = lock(shard);
            if reorg {
                while let Some(slot) = shard.tail {
                    shard.remove_slot(slot);
                }
            } else {
                // Discard tip-sensitive entries, retaining long-lived history.
                shard.purge_expired(Instant::now() + Duration::from_secs(20));
            }
        }
    }
}

pub fn json_size<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).map(|v| v.len()).unwrap_or(1024)
}
