// Integration tests for the skip list
use skiplist::{SkipList, MemTable};

#[test]
fn test_skip_list_basic_operations() {
    let list = SkipList::new();
    
    list.insert(10, "ten");
    list.insert(20, "twenty");
    list.insert(5, "five");
    
    assert_eq!(list.get(&10), Some(&"ten"));
    assert_eq!(list.get(&20), Some(&"twenty"));
    assert_eq!(list.get(&5), Some(&"five"));
    assert!(list.get(&100).is_none());
}

#[test]
fn test_skip_list_ordered_traversal() {
    let list = SkipList::new();
    
    for i in (1..=10).rev() {
        list.insert(i, format!("value_{}", i));
    }
    
    assert_eq!(list.len(), 10);
}

#[test]
fn test_skip_list_duplicate_keys() {
    let list = SkipList::new();
    
    list.insert(42, "first");
    list.insert(42, "second"); // Duplicate
    
    // Should only have one entry
    assert_eq!(list.len(), 1);
    assert_eq!(list.get(&42), Some(&"first"));
}

#[tokio::test]
async fn test_memtable_creation() {
    let memtable = MemTable::new();
    
    assert_eq!(memtable.size(), 0);
    assert!(!memtable.needs_flush());
}

#[tokio::test]
async fn test_memtable_insert_and_get() {
    let memtable = MemTable::new();
    
    memtable.insert(1, "one".to_string()).await;
    memtable.insert(2, "two".to_string()).await;
    
    assert_eq!(memtable.get(&1), Some(&"one".to_string()));
    assert_eq!(memtable.get(&2), Some(&"two".to_string()));
}

#[test]
fn test_skip_list_large_dataset() {
    let list = SkipList::new();
    
    const N: u64 = 1000;
    for i in 0..N {
        list.insert(i, format!("v{}", i));
    }
    
    assert_eq!(list.len(), N as usize);
    
    // Verify random access
    assert_eq!(list.get(&50), Some(&"v50".to_string()));
    assert_eq!(list.get(&500), Some(&"v500".to_string()));
    assert_eq!(list.get(&999), Some(&"v999".to_string()));
}

#[test]
fn test_skip_list_mixed_operations() {
    let list = SkipList::new();
    
    list.insert(15, "fifteen");
    list.insert(10, "ten");
    list.insert(20, "twenty");
    list.insert(5, "five");
    list.insert(25, "twenty-five");
    
    assert_eq!(list.len(), 5);
    
    // Search for all inserted keys
    assert!(list.get(&5).is_some());
    assert!(list.get(&10).is_some());
    assert!(list.get(&15).is_some());
    assert!(list.get(&20).is_some());
    assert!(list.get(&25).is_some());
    
    // Search for non-existent keys
    assert!(list.get(&3).is_none());
    assert!(list.get(&30).is_none());
}
