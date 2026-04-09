use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

/// A single node in the skip list
/// Allocated on the heap via Box::into_raw; freed by epoch collector or manually
pub struct Node<K, V> {
    pub key: K,
    pub value: ManuallyDrop<V>,
    pub height: usize,
    pub next: Box<[AtomicPtr<Node<K, V>>]>,
    pub fully_linked: AtomicBool,
    pub marked: AtomicBool,
    _phantom: PhantomData<(K, V)>,
}

impl<K, V> Node<K, V> {
    /// Create a new node with the given key, value, and height
    pub fn new(key: K, value: V, height: usize) -> Self {
        let mut next = Vec::with_capacity(height);
        for _ in 0..height {
            next.push(AtomicPtr::new(std::ptr::null_mut()));
        }

        Node {
            key,
            value: ManuallyDrop::new(value),
            height,
            next: next.into_boxed_slice(),
            fully_linked: AtomicBool::new(false),
            marked: AtomicBool::new(false),
            _phantom: PhantomData,
        }
    }

    /// Allocate a node on the heap and return a raw mutable pointer
    pub fn alloc(key: K, value: V, height: usize) -> *mut Node<K, V> {
        Box::into_raw(Box::new(Node::new(key, value, height)))
    }

    /// SAFETY: ptr must be a valid pointer from Node::alloc that hasn't been freed yet
    pub unsafe fn dealloc(ptr: *mut Node<K, V>) {
        if !ptr.is_null() {
            let _boxed = Box::from_raw(ptr);
            // ManuallyDrop value will NOT be dropped here; caller must handle that
        }
    }

    /// Get forward pointer at level `level` with Acquire ordering (reads visible writes)
    pub fn next_acquire(&self, level: usize) -> *mut Node<K, V> {
        if level >= self.height {
            std::ptr::null_mut()
        } else {
            self.next[level].load(Ordering::Acquire)
        }
    }

    /// Get forward pointer at level `level` with Relaxed ordering
    pub fn next_relaxed(&self, level: usize) -> *mut Node<K, V> {
        if level >= self.height {
            std::ptr::null_mut()
        } else {
            self.next[level].load(Ordering::Relaxed)
        }
    }

    /// Set forward pointer at level `level` with Relaxed store (not yet visible)
    pub fn set_next_relaxed(&self, level: usize, ptr: *mut Node<K, V>) {
        if level < self.height {
            self.next[level].store(ptr, Ordering::Relaxed);
        }
    }

    /// CAS forward pointer at level `level`; on success, the new pointer is visible to readers
    pub fn cas_next(
        &self,
        level: usize,
        expected: *mut Node<K, V>,
        new: *mut Node<K, V>,
    ) -> Result<*mut Node<K, V>, *mut Node<K, V>> {
        if level >= self.height {
            Err(std::ptr::null_mut())
        } else {
            self.next[level].compare_exchange(
                expected,
                new,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_node_creation() {
        let node = Node::new(42u64, "hello".to_string(), 5);
        assert_eq!(node.key, 42);
        assert_eq!(*node.value, "hello".to_string());
        assert_eq!(node.height, 5);
        assert_eq!(node.next.len(), 5);
    }

    #[test]
    fn test_node_alloc_dealloc() {
        unsafe {
            let ptr = Node::alloc(1u64, vec![1, 2, 3], 3);
            assert!(!ptr.is_null());
            let node = &*ptr;
            assert_eq!(node.key, 1);
            Node::dealloc(ptr);
        }
    }

    #[test]
    fn test_node_pointer_operations() {
        let node = Node::new(10u64, "test".to_string(), 3);
        
        // Initially all pointers are null
        assert!(node.next_relaxed(0).is_null());
        
        // Set and CAS
        let dummy = Box::into_raw(Box::new(Node::new(20u64, "other".to_string(), 1)));
        node.set_next_relaxed(0, dummy);
        assert_eq!(node.next_relaxed(0), dummy);
        
        unsafe { Box::from_raw(dummy); }
    }
}
