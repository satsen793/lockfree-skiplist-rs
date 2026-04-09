# Lock-Free Concurrent Skip List with Async Range Queries

A high-performance, lock-free concurrent skip list implementation in Rust with async/await support via Tokio.

## Features

- **Lock-free design**: No mutexes or RwLocks in the hot path
- **Concurrent access**: Multiple readers and writers without blocking
- **Epoch-based memory reclamation**: Safe memory management using `crossbeam-epoch`
- **Async API**: Tokio-based async interface with Stream-based range scans
- **LSM-tree memtable**: In-memory write buffer with active/immutable layers
- **Performant ordering**: O(log n) inserts, lookups, and range scans

## Architecture

The implementation is organized into several modules:

- **`core`**: Skip list data structure with Node and basic operations
- **`concurrent`**: Lock-free CAS-based algorithms for concurrent access
- **`epoch`**: Epoch-based garbage collection wrapper
- **`async_api`**: Tokio async interface and Stream implementations
- **`memtable`**: LSM-tree memtable layer with state management
- **`compaction`**: SSTable flushing and compaction mechanics

## Quick Start

Add to your `Cargo.toml`:

```toml
[dependencies]
skiplist = { path = "." }
tokio = { version = "1", features = ["full"] }
```

## Usage Examples

### Basic Synchronous Usage

```rust
use skiplist::SkipList;

fn main() {
    let list = SkipList::new();
    
    list.insert(42, "answer");
    list.insert(100, "hundred");
    
    if let Some(value) = list.get(&42) {
        println!("Found: {}", value);
    }
}
```

### Async Usage

```rust
use skiplist::SkipListAsync;

#[tokio::main]
async fn main() {
    let list = SkipListAsync::new();
    
    list.insert(42, "answer").await;
    
    // Check the inner list for now
    if let Some(value) = list.inner().get(&42) {
        println!("Found: {}", value);
    }
}
```

### Memtable Usage

```rust
use skiplist::MemTable;

#[tokio::main]
async fn main() {
    let memtable = MemTable::new();
    
    memtable.insert(1, "one".to_string()).await;
    memtable.insert(2, "two".to_string()).await;
    
    if let Some(value) = memtable.get(&1) {
        println!("Found: {}", value);
    }
}
```

## Running Examples

```bash
# Basic sync example
cargo run --example basic_usage

# Async example
cargo run --example async_demo
```

## Testing

Run the full test suite:

```bash
cargo test
cargo test --tests
```

## Performance

Expected performance targets:
- **Insert throughput**: > 5M ops/sec (single writer)
- **Point lookup**: > 30M ops/sec (8 concurrent readers)
- **Range scan**: > 500K scans/sec (1K keys)

## Safety

The implementation uses unsafe Rust only in carefully controlled places:
- Node allocation/deallocation in `core/node.rs`
- Raw pointer dereferencing during tree traversal
- Pointer tagging for marking deleted nodes

All unsafe code is annotated with `// SAFETY:` comments explaining the invariants maintained.

## Dependencies

- `crossbeam-epoch`: Epoch-based memory reclamation
- `tokio`: Async runtime
- `futures`: Stream trait
- `rand`: Probabilistic level generation
- `parking_lot`: Fast synchronization primitives
- `tracing`: Structured logging
- `metrics`: Performance counters

## License

Educational/Portfolio project
# lockfree-skiplist-rs
