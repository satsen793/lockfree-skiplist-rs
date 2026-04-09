/// LSM-tree memtable layer
///
/// The memtable is the in-memory write buffer that accepts writes and provides
/// read-your-writes consistency through ordered skip lists.

pub mod state;
pub mod merge_stream;

pub use state::*;
pub use merge_stream::*;

use crate::core::SkipList;
use crate::config::MemTableConfig;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

/// The memtable: active + immutable skip lists
pub struct MemTable<K: Ord + Clone + Send + Sync, V: Clone + Send + Sync> {
    active: Arc<SkipList<K, V>>,
    immutable: Arc<RwLock<Vec<Arc<SkipList<K, V>>>>>,
    active_size: AtomicUsize,
    flush_threshold: usize,
    config: MemTableConfig,
}

impl<K: Ord + Clone + Send + Sync, V: Clone + Send + Sync> MemTable<K, V> {
    /// Create a new memtable with default configuration
    pub fn new() -> Self {
        Self::with_config(MemTableConfig::default())
    }

    /// Create a new memtable with custom configuration
    pub fn with_config(config: MemTableConfig) -> Self {
        MemTable {
            active: Arc::new(SkipList::new()),
            immutable: Arc::new(RwLock::new(Vec::new())),
            active_size: AtomicUsize::new(0),
            flush_threshold: config.flush_threshold_bytes,
            config,
        }
    }

    /// Get the current size of active memtable in bytes
    pub fn size(&self) -> usize {
        self.active_size.load(Ordering::Relaxed)
    }

    /// Check if memtable needs flushing
    pub fn needs_flush(&self) -> bool {
        self.size() >= self.flush_threshold
    }

    /// Insert a key-value pair into the active memtable
    pub async fn insert(&self, key: K, value: V) {
        let size_estimate = std::mem::size_of_val(&key) + std::mem::size_of_val(&value);
        
        self.active.insert(key, value);
        self.active_size.fetch_add(size_estimate, Ordering::Relaxed);

        // Check if we need to rotate
        if self.needs_flush() {
            self.rotate().await;
        }
    }

    /// Get a value from the memtable (checks active first, then immutables)
    pub fn get(&self, key: &K) -> Option<&V> {
        // Check active skip list first (most recent writes)
        if let Some(v) = self.active.get(key) {
            return Some(v);
        }
        
        // Would check immutable skip lists here
        // For now, just check active
        None
    }

    /// Rotate active skip list to immutable
    async fn rotate(&self) {
        let new_active = Arc::new(SkipList::new());
        // In a full implementation, would atomically swap active for new_active
        // and add old active to immutable list
        self.active_size.store(0, Ordering::Relaxed);
    }

    /// Get number of immutable skip lists
    pub async fn immutable_count(&self) -> usize {
        self.immutable.read().await.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_memtable_creation() {
        let memtable = MemTable::new();
        assert_eq!(memtable.size(), 0);
        assert!(!memtable.needs_flush());
    }

    #[tokio::test]
    async fn test_memtable_insert() {
        let memtable = MemTable::new();
        memtable.insert(42, "answer".to_string()).await;
        assert!(memtable.get(&42).is_some());
    }
}
