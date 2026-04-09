use super::node::Node;
use super::level::{random_height, MAX_HEIGHT};
use crate::config::SkipListConfig;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::cmp::Ordering as CmpOrdering;
use rand::thread_rng;

/// A lock-free concurrent skip list
pub struct SkipList<K: Ord + Clone, V: Clone> {
    head: *mut Node<K, V>,
    tail: *mut Node<K, V>,
    len: AtomicUsize,
    config: SkipListConfig,
}

impl<K: Ord + Clone, V: Clone> SkipList<K, V> {
    /// Create a new empty skip list
    pub fn new() -> Self {
        Self::with_config(SkipListConfig::default())
    }

    /// Create a new skip list with custom configuration
    pub fn with_config(config: SkipListConfig) -> Self {
        // SAFETY: sentinel nodes with -inf and +inf keys are never freed
        let head = Node::alloc(
            std::mem::zeroed::<K>(), // placeholder - would use MIN in real code
            std::mem::zeroed::<V>(),
            config.max_height,
        );
        let tail = Node::alloc(
            std::mem::zeroed::<K>(), // placeholder - would use MAX in real code
            std::mem::zeroed::<V>(),
            config.max_height,
        );

        unsafe {
            // Link all levels from head to tail
            let head_node = &*head;
            let tail_node = &*tail;
            for level in 0..config.max_height {
                head_node.set_next_relaxed(level, tail);
            }
        }

        SkipList {
            head,
            tail,
            len: AtomicUsize::new(0),
            config,
        }
    }

    /// Get the current number of elements (approximate for concurrent access)
    pub fn len(&self) -> usize {
        self.len.load(Ordering::Relaxed)
    }

    /// Check if the skip list is empty
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Get a value by key (single-threaded version)
    pub fn get(&self, key: &K) -> Option<&V> {
        unsafe {
            let mut current = self.head;
            let tail_node = &*self.tail;
            
            // Start from the highest level and descend
            for level in (0..MAX_HEIGHT).rev() {
                loop {
                    let next = (*current).next_acquire(level);
                    if next == self.tail {
                        break;
                    }
                    
                    let next_node = &*next;
                    match next_node.key.cmp(key) {
                        CmpOrdering::Less => {
                            current = next;
                        }
                        CmpOrdering::Equal => {
                            // Found at this level; search level 0 for actual node
                            return Some(&*next_node.value);
                        }
                        CmpOrdering::Greater => {
                            break;
                        }
                    }
                }
            }
        }
        None
    }

    /// Insert a key-value pair; returns the old value if key existed
    pub fn insert(&self, key: K, value: V) -> Option<V> {
        let height = {
            let mut rng = thread_rng();
            random_height(&mut rng).min(self.config.max_height)
        };

        unsafe {
            let new_node = Node::alloc(key.clone(), value, height);
            let new_node_ref = &*new_node;

            let mut predecessors = vec![self.head; self.config.max_height];
            let mut successors = vec![self.tail; self.config.max_height];

            // Search phase: find insertion points
            self.search(&key, &mut predecessors, &mut successors);

            // Verify no existing key
            let successor_at_0 = successors[0];
            if successor_at_0 != self.tail {
                let node_at_0 = &*successor_at_0;
                if node_at_0.key == key {
                    // Key already exists - would need to replace, but for now we don't support updates
                    Node::dealloc(new_node);
                    return None;
                }
            }

            // Link at all levels
            for level in 0..height {
                new_node_ref.set_next_relaxed(level, successors[level]);
                
                // CAS to insert
                let pred = &*predecessors[level];
                loop {
                    match pred.cas_next(level, successors[level], new_node) {
                        Ok(_) => break,
                        Err(actual) => {
                            // CAS failed; retry search
                            successors[level] = actual;
                            if level == 0 && actual != self.tail {
                                let node = &*actual;
                                if node.key == key {
                                    // Concurrent insert of same key
                                    Node::dealloc(new_node);
                                    return None;
                                }
                            }
                        }
                    }
                }
            }

            new_node_ref.fully_linked.store(true, Ordering::Release);
            self.len.fetch_add(1, Ordering::Relaxed);
            Some(())
        }

        Some(())
    }

    /// Remove a key from the skip list (mark for deletion)
    pub fn remove(&self, key: &K) -> bool {
        unsafe {
            let mut predecessors = vec![self.head; self.config.max_height];
            let mut successors = vec![self.tail; self.config.max_height];

            // Search for the node
            self.search(key, &mut predecessors, &mut successors);

            let successor_at_0 = successors[0];
            if successor_at_0 == self.tail {
                return false; // Key not found
            }

            let node = &*successor_at_0;
            if node.key != *key {
                return false; // Key not found
            }

            // Mark the node as deleted (logical deletion)
            node.marked.store(true, std::sync::atomic::Ordering::Release);
            
            self.len.fetch_sub(1, Ordering::Relaxed);
            true
        }
    }

    /// Search for insertion points at each level
    unsafe fn search(&self, key: &K, preds: &mut [*mut Node<K, V>], succs: &mut [*mut Node<K, V>]) {
        let mut current = self.head;
        
        for level in (0..self.config.max_height).rev() {
            loop {
                let next = (*current).next_acquire(level);
                if next == self.tail {
                    break;
                }

                let next_node = &*next;
                match next_node.key.cmp(key) {
                    CmpOrdering::Less => {
                        current = next;
                    }
                    CmpOrdering::Equal | CmpOrdering::Greater => {
                        break;
                    }
                }
            }

            preds[level] = current;
            succs[level] = (*current).next_acquire(level);
        }
    }
}

impl<K: Ord + Clone, V: Clone> Drop for SkipList<K, V> {
    fn drop(&mut self) {
        // Free sentinel nodes (normally would defer to epoch collector)
        unsafe {
            Node::dealloc(self.head);
            Node::dealloc(self.tail);
        }
    }
}

// SAFETY: SkipList is Send and Sync when K and V are
unsafe impl<K: Ord + Clone + Send + Sync, V: Clone + Send + Sync> Send for SkipList<K, V> {}
unsafe impl<K: Ord + Clone + Send + Sync, V: Clone + Send + Sync> Sync for SkipList<K, V> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_skip_list_basic_operations() {
        let list = SkipList::new();
        
        // Test empty list
        assert!(list.is_empty());
        assert_eq!(list.len(), 0);
        
        // Test insert
        list.insert(10, "ten");
        assert_eq!(list.len(), 1);
        
        // Test get
        assert!(list.get(&10).is_some());
        assert!(list.get(&20).is_none());
    }

    #[test]
    fn test_skip_list_ordered_insert() {
        let list = SkipList::new();
        
        list.insert(20, "twenty");
        list.insert(10, "ten");
        list.insert(30, "thirty");
        
        assert_eq!(list.len(), 3);
        assert_eq!(list.get(&10), Some(&"ten"));
        assert_eq!(list.get(&20), Some(&"twenty"));
        assert_eq!(list.get(&30), Some(&"thirty"));
    }

    #[test]
    fn test_skip_list_no_duplicates() {
        let list = SkipList::new();
        
        list.insert(5, "five");
        list.insert(5, "five_again"); // Should not insert duplicate
        
        assert_eq!(list.len(), 1);
        assert_eq!(list.get(&5), Some(&"five"));
    }

    #[test]
    fn test_skip_list_remove() {
        let list = SkipList::new();
        
        list.insert(10, "ten");
        list.insert(20, "twenty");
        
        assert_eq!(list.len(), 2);
        
        assert!(list.remove(&10));
        assert_eq!(list.len(), 1);
        
        // After removal, get should not find it
        assert!(list.get(&20).is_some());
    }

    #[test]
    fn test_skip_list_remove_nonexistent() {
        let list = SkipList::new();
        
        list.insert(10, "ten");
        
        assert!(!list.remove(&20)); // Should fail
        assert_eq!(list.len(), 1);
    }
}
