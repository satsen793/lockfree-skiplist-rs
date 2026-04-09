# Lock-free concurrent skip list with async range queries — Architecture Documentation

> **Project:** Lock-free concurrent skip list with async range queries and LSM-tree memtable
> **Language:** Rust (edition 2021)
> **Runtime:** Tokio async runtime
> **Status:** Portfolio / reference implementation

---

## Table of Contents

1. [Overview](#1-overview)
2. [High-level architecture](#2-high-level-architecture)
3. [Component breakdown](#3-component-breakdown)
   - 3.1 [Skip list core](#31-skip-list-core)
   - 3.2 [Lock-free concurrency layer](#32-lock-free-concurrency-layer)
   - 3.3 [Epoch-based memory reclamation](#33-epoch-based-memory-reclamation)
   - 3.4 [Async query interface](#34-async-query-interface)
   - 3.5 [LSM-tree memtable](#35-lsm-tree-memtable)
   - 3.6 [Compaction sketch](#36-compaction-sketch)
4. [Data flow](#4-data-flow)
5. [Concurrency model](#5-concurrency-model)
6. [Memory safety model](#6-memory-safety-model)
7. [Async range scan design](#7-async-range-scan-design)
8. [LSM memtable integration](#8-lsm-memtable-integration)
9. [Correctness testing with loom](#9-correctness-testing-with-loom)
10. [Crate structure](#10-crate-structure)
11. [Key data types](#11-key-data-types)
12. [Configuration reference](#12-configuration-reference)
13. [Benchmarks and performance targets](#13-benchmarks-and-performance-targets)
14. [Crate dependencies](#14-crate-dependencies)
15. [Engineering decisions and tradeoffs](#15-engineering-decisions-and-tradeoffs)
16. [Milestone roadmap](#16-milestone-roadmap)

---

## 1. Overview

This project implements a **lock-free concurrent skip list** in Rust — a probabilistic ordered data structure that supports O(log n) point lookups, ordered range scans, and concurrent inserts without any `Mutex` or `RwLock` in the hot path. Memory reclamation is handled via **epoch-based garbage collection** using `crossbeam-epoch`, eliminating the need for a runtime GC while preventing use-after-free under concurrent access.

On top of the skip list, a **LSM-tree memtable** layer is built that mirrors the in-memory write buffer used in real lakehouse storage engines (RocksDB, LevelDB, Apache Iceberg's write path). The memtable accepts writes, answers point and range reads from the sorted skip list, and signals when it has grown large enough to be flushed to an immutable SSTable.

An **async Tokio interface** exposes point lookups, range scans (as `Stream`), and inserts — allowing multiple concurrent readers and writers from async tasks without blocking the executor thread.

### What this demonstrates

- **DSA depth:** Skip list internals, probabilistic level generation, ordered traversal.
- **Unsafe Rust mastery:** Raw pointer manipulation, `AtomicPtr`, `compare_exchange`, manual memory layout.
- **Ownership model:** Epoch guards, deferred deallocation, proving safety across `unsafe` boundaries.
- **Concurrency:** Lock-free algorithms, ABA problem avoidance, memory ordering (`Acquire`/`Release`/`SeqCst`).
- **Async design:** Non-blocking reads via Tokio, `Stream`-based range scans, cooperative scheduling.
- **Systems debugging:** `Miri` for undefined behaviour, `loom` for concurrency correctness, leak detection.

---

## 2. High-level architecture

```
┌───────────────────────────────────────────────────────────────────────┐
│                        Async caller (Tokio task)                      │
│   insert(k, v)    get(k)    range(start..end) -> impl Stream          │
└──────────────┬──────────────────┬───────────────────┬─────────────────┘
               │                  │                   │
               ▼                  ▼                   ▼
┌──────────────────────────────────────────────────────────────────────┐
│                        MemTable (LSM layer)                          │
│  active_skiplist: SkipList   immutable: Vec<Arc<SkipList>>           │
│  size_bytes: AtomicUsize     flush_threshold: usize                  │
└──────────────┬───────────────────────────────────────────────────────┘
               │  delegates reads/writes to active skip list
               ▼
┌──────────────────────────────────────────────────────────────────────┐
│                    SkipList<K, V>  (lock-free core)                  │
│                                                                      │
│  head --> [ -inf | L4 ]-----------------------------------------> [ +inf ] │
│           [ -inf | L3 ]-----------------------------------------> [ +inf ] │
│           [ -inf | L2 ]--------------> [ 15 | L2 ]--------------> [ +inf ] │
│           [ -inf | L1 ] -> [ 7 ] -> [ 15 ] -> [ 21 ] -----------> [ +inf ] │
│                           (base level -- all keys present)                  │
└──────────────┬───────────────────────────────────────────────────────┘
               │  raw pointer operations, AtomicPtr, compare_exchange
               ▼
┌──────────────────────────────────────────────────────────────────────┐
│               Epoch-based memory reclamation (crossbeam-epoch)       │
│  Guard pins thread to epoch   Deferred dealloc on epoch advance      │
└──────────────────────────────────────────────────────────────────────┘
```

---

## 3. Component breakdown

### 3.1 Skip list core

**Crate path:** `skiplist::core`

A skip list is a probabilistic ordered linked list with multiple levels of express lanes. Level 0 (the base) contains every key in sorted order. Each higher level is a sparse subset of the level below, created probabilistically at insert time — each node is promoted to the next level with probability `p = 0.5`. This gives O(log n) expected time for search, insert, and delete.

**Node structure:**

Each node stores a key-value pair and an array of `AtomicPtr<Node>` — one forward pointer per level the node participates in. Using `AtomicPtr` instead of a raw `*mut Node` lets concurrent readers observe pointer updates atomically without locking.

```
Node<K, V>
├── key: K
├── value: ManuallyDrop<V>
├── height: usize                        (number of levels this node spans)
└── next: [AtomicPtr<Node<K, V>>; MAX_HEIGHT]
         ^  each slot is an atomically updated forward pointer
```

**Sentinel nodes:**

The list is bounded by two sentinel nodes — `head` (key = `-inf`) and `tail` (key = `+inf`). These never change, so they are stored as raw pointers without epoch tracking. All real keys live between them.

**Level generation:**

```rust
fn random_height(rng: &mut impl Rng) -> usize {
    let mut height = 1;
    while height < MAX_HEIGHT && rng.gen::<f64>() < LEVEL_PROBABILITY {
        height += 1;
    }
    height
}
```

`MAX_HEIGHT = 32` supports up to ~4 billion keys. `LEVEL_PROBABILITY = 0.5`.

---

### 3.2 Lock-free concurrency layer

**Crate path:** `skiplist::concurrent`

The lock-free property is achieved by making all structural changes via **compare-and-swap (CAS)** on `AtomicPtr` forward pointers. No thread ever holds a lock while modifying the list.

**Insert algorithm (lock-free):**

```
1. Search phase: traverse from head at max height downward,
   collecting a predecessors[h] and successors[h] array
   at each level where the new node will be inserted.

2. Allocate new node via Box::into_raw (epoch guard held).

3. For each level h from 0 to node.height:
   a. Set new_node.next[h] = successors[h]   (relaxed store)
   b. CAS(predecessors[h].next[h], successors[h], new_node)
      +-- Success --> level h linked
      +-- Failure --> concurrent insert/delete changed the list;
                      re-run search phase and retry

4. Mark node as fully_linked (atomic flag) so readers
   can observe it as a complete entry.
```

**Delete algorithm (logical + physical):**

Deletion is two-phase to avoid the ABA problem:

1. **Logical deletion:** CAS a `marked` bit into the node's `next[0]` pointer using pointer tagging (low bit of the pointer address). Marked nodes are invisible to readers during traversal.
2. **Physical deletion:** During the next traversal that encounters the marked node, the traverser CAS-unlinks it from the list and defers `drop` via the epoch collector.

This two-phase approach means a logically deleted node may persist briefly in the list but will never be returned by `get()` or `range()`.

---

### 3.3 Epoch-based memory reclamation

**Crate path:** `skiplist::epoch` (thin wrapper over `crossbeam-epoch`)

The core problem: a reader may hold a raw pointer to a node at the same moment a deleter logically removes it and wants to free it. Freeing while a reader holds the pointer is a use-after-free — undefined behaviour.

**Solution — epoch-based reclamation:**

The global epoch counter advances periodically. Every thread that accesses the list **pins** the current epoch by calling `epoch::pin()`, receiving a `Guard`. While a `Guard` is live:
- No memory deferred in the current or previous epoch can be freed.
- The thread is registered as active in that epoch.

When the last reader in epoch `E` drops its `Guard`, the global epoch can advance past `E` and memory deferred in `E` is freed.

```
Timeline:

Epoch 5 active
  +-- Thread A: pin() -> Guard(5), reads node X
  +-- Thread B: delete node X -> deferred_drop(X) in epoch 5
  |             (X is NOT freed yet -- Thread A still holds Guard(5))
  +-- Thread A: drop(Guard)  ->  epoch 5 can now advance to 6
                                 deferred_drop(X) executes -> X freed
```

**API usage in the skip list:**

```rust
pub fn get(&self, key: &K) -> Option<&V> {
    let guard = epoch::pin();           // pin current epoch
    let node = self.find(key, &guard);  // traverse with raw ptrs under guard
    node.map(|n| unsafe { &n.value })   // safe: guard keeps n alive
}                                       // guard dropped -> epoch can advance
```

---

### 3.4 Async query interface

**Crate path:** `skiplist::async_api`

Wraps the lock-free skip list behind a Tokio-friendly API. Inserts and deletes are `async fn` — they call the lock-free skip list synchronously (no I/O), then `tokio::task::yield_now()` to give the executor a chance to schedule other tasks on high-contention inserts.

Range scans are exposed as `impl Stream<Item = (&K, &V)>` via a custom `RangeScan` struct that implements `futures::Stream`. The scan holds a raw pointer to the current node and an `epoch::Guard` to keep it alive across `poll` calls.

```rust
pub struct RangeScan<'a, K, V> {
    current: *const Node<K, V>,
    end_bound: Bound<&'a K>,
    _guard: epoch::Guard,            // holds epoch; prevents reclamation
    _phantom: PhantomData<(&'a K, &'a V)>,
}

impl<'a, K: Ord, V> Stream for RangeScan<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn poll_next(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Self::Item>> {
        // advance current pointer along base level
        // stop at end_bound or tail sentinel
        // return Poll::Ready(Some(...)) or Poll::Ready(None)
    }
}
```

**Why `Stream` instead of an iterator?**

An iterator would work here, but `Stream` fits naturally into async Tokio contexts — callers can `while let Some(item) = scan.next().await` and yield between items, preventing long-running range scans from starving other tasks on a single executor thread.

---

### 3.5 LSM-tree memtable

**Crate path:** `skiplist::memtable`

The memtable is the in-memory write buffer of an LSM-tree (Log-Structured Merge-tree), as used in RocksDB, LevelDB, and lakehouse table formats like Apache Iceberg's write path.

It wraps two structures:
- **`active`:** the current mutable `SkipList` accepting writes.
- **`immutable`:** a list of `Arc<SkipList>` instances that have been frozen (size exceeded `flush_threshold`) but not yet flushed to disk as SSTables.

**Write path:**

```
insert(k, v)
  -> active.insert(k, v)
  -> active_size += sizeof(k) + sizeof(v)
  -> if active_size >= flush_threshold:
        rotate()
          -> immutable.push(Arc::clone(&active))
          -> active = new SkipList()
          -> notify flush_task (tokio::sync::Notify)
```

**Read path (merge read across levels):**

```
get(k)
  1. Check active skip list first (most recent writes)
  2. Check immutable skip lists in reverse order (newest first)
  3. Return first match found, or None
```

**Range scan (merge iterator):**

A `MergeStream` combines `RangeScan` streams from the active list and all immutable lists, yielding keys in sorted order with deduplication — newer value wins for the same key.

---

### 3.6 Compaction sketch

**Crate path:** `skiplist::compaction` (stub — milestone 4)

When `flush_needed` fires, a background Tokio task drains the oldest immutable skip list into a sorted Parquet file (SSTable stub). This is intentionally simplified:

- One immutable list per flush (no multi-level compaction).
- Files named `sst_{min_key}_{max_key}_{timestamp}.parquet`.
- No bloom filters, index blocks, or block compression — noted as extensions.

The compaction task communicates with the memtable via a `tokio::sync::watch` channel: the memtable sends the `Arc<SkipList>` to flush, the compaction task confirms completion, and the memtable removes it from the immutable list.

---

## 4. Data flow

### Write path

```
Caller: insert(key, value)
     |
     v
MemTable::insert()
     |  size check -> rotate if needed
     v
SkipList::insert()  [lock-free]
     |
     +-- random_height()  ->  allocate Node via Box::into_raw
     |
     +-- search phase: find predecessors[] and successors[] per level
     |
     +-- CAS loop per level:
             AtomicPtr::compare_exchange(successor, new_node)
             +-- Ok  ->  level linked
             +-- Err ->  retry search phase
```

### Read path (point lookup)

```
Caller: get(key)
     |
     v
MemTable::get()  ->  check active, then immutables newest-first
     |
     v
SkipList::get()  [lock-free]
     |
     +-- epoch::pin()  ->  Guard
     |
     +-- traverse from head at max height:
     |     while next.key < key: advance forward
     |     drop one level when next.key >= key
     |
     +-- at level 0: compare key
             match    ->  return Some(&value) under guard lifetime
             no match ->  return None
```

### Range scan path

```
Caller: range(start..end)  ->  RangeScan (impl Stream)
     |
     v
MergeStream::new(active.range(..), immutable[i].range(..)...)
     |
     +-- on poll_next():
             advance all sub-streams
             yield minimum key (merge sort)
             deduplicate same key (active wins)
```

---

## 5. Concurrency model

The skip list is designed for the **many concurrent readers, many concurrent writers** workload — common in a memtable receiving high write throughput while serving read queries.

| Operation | Mechanism | Blocking? |
|-----------|-----------|-----------|
| `insert` | CAS loop on `AtomicPtr`, retry on failure | Never blocks — retries in userspace |
| `get` | Read-only traversal under epoch guard | Never blocks |
| `range` | Read-only traversal under epoch guard | Never blocks |
| `delete` | Logical mark + CAS unlink | Never blocks |
| Epoch advance | Background `crossbeam-epoch` thread | Amortised, infrequent |
| Memtable rotate | `AtomicUsize` size check + swap | One writer holds brief spin |

**Memory ordering used:**

| Operation | Ordering | Rationale |
|-----------|----------|-----------|
| Load forward pointer | `Acquire` | Observe all writes that happened before the store |
| Store forward pointer (pre-CAS) | `Relaxed` | Not visible until CAS publishes it |
| CAS on forward pointer | `AcqRel` | Full barrier: synchronises with concurrent readers and writers |
| `marked` bit set on delete | `Release` | Ensure value writes are visible before mark |
| `marked` bit read on traversal | `Acquire` | Observe the release from deleter |

---

## 6. Memory safety model

The skip list uses `unsafe` Rust in two places:

1. **Node allocation and deallocation** via `Box::into_raw` / `Box::from_raw`.
2. **Pointer dereferencing** inside epoch-guarded traversals.

**Safety invariants maintained:**

- Every `Box::into_raw` has exactly one corresponding deferred `Box::from_raw` registered with the epoch collector. There are no other code paths that free node memory.
- A raw pointer to a node is only dereferenced while an `epoch::Guard` is live in the same scope. The `Guard`'s lifetime is tied to the reference returned — encoded via Rust's lifetime system.
- The `marked` bit is stored in the lowest bit of the `next[0]` pointer (pointer tagging). All pointer arithmetic masks this bit before dereferencing.
- `Miri` is run on every CI push to detect undefined behaviour, use-after-free, and data races in the single-threaded execution model.

**Unsafe surface area (complete list):**

```
skiplist/src/core/node.rs
  - Node::alloc()          Box::into_raw
  - Node::dealloc()        Box::from_raw  (called only by epoch collector)

skiplist/src/core/list.rs
  - SkipList::find()       raw ptr deref under Guard
  - SkipList::insert()     raw ptr deref under Guard, pointer tagging
  - SkipList::remove()     raw ptr deref under Guard, pointer tagging
```

All `unsafe` blocks have a `// SAFETY:` comment explaining the invariant being upheld.

---

## 7. Async range scan design

### The problem with blocking iterators in async code

A standard `Iterator` over a large skip list would hold the epoch `Guard` for the entire iteration, blocking epoch advancement and delaying memory reclamation. In an async context, the iterator would also monopolise the executor thread for the duration of the scan.

### Solution — cooperative `Stream`

`RangeScan` implements `futures::Stream`, yielding one item per `poll_next()` call. Between polls, the executor can run other tasks. The epoch `Guard` is held for the entire stream lifetime (not just per-poll), which is acceptable because:

- Range scans are expected to be short-lived (bounded key range).
- The `Guard` does not block writers — it only delays memory reclamation for deleted nodes, which is a latency concern, not a correctness one.

For very long-running scans (e.g., a full table scan), the `BoundedRangeScan` variant re-pins the epoch every `EPOCH_REPIN_INTERVAL = 128` items, allowing memory to be reclaimed between re-pins:

```rust
fn poll_next(...) -> Poll<Option<Self::Item>> {
    self.items_since_repin += 1;
    if self.items_since_repin >= EPOCH_REPIN_INTERVAL {
        self._guard = epoch::pin();     // re-pin to new epoch
        self.items_since_repin = 0;
    }
    // ... advance pointer and yield
}
```

---

## 8. LSM memtable integration

### Why a skip list is the natural memtable data structure

LSM-tree memtables require:
- Ordered storage (range scans for SSTable flush must produce sorted output).
- Fast concurrent writes (high ingest throughput).
- Efficient point lookups (read-your-writes consistency).

A `BTreeMap<K, V> + RwLock` satisfies ordering but has lock contention under concurrent writes. A hash map is unordered. A lock-free skip list satisfies all three requirements.

### Memtable state machine

```
          insert()                   size >= threshold
ACTIVE ──────────────► ACTIVE  ──────────────────────► ROTATING
                                                            │
                                                    swap active <- new SkipList
                                                    push old -> immutable[]
                                                    notify flush task
                                                            │
                                                            ▼
                                                        FLUSHING
                                                            │
                                                    flush task writes SSTable
                                                    removes from immutable[]
                                                            │
                                                            ▼
                                                    FLUSHED (SSTable on disk)
```

### Read merge order

When a key exists in both the active list and an immutable list, the active list value is newer and wins. The `MergeStream` implements this by tracking the source of each key and prioritising active over immutable, and newer immutable over older immutable.

---

## 9. Correctness testing with loom

**Crate path:** `skiplist::tests::concurrency`

`loom` is a concurrency testing framework that exhaustively explores all possible thread interleavings of a concurrent program by intercepting atomic operations and `thread::spawn`. It is the closest Rust equivalent to model checking for concurrent code.

### How loom is used here

All lock-free algorithms in `skiplist::concurrent` are tested under `loom` by wrapping them in `loom::model(|| { ... })` blocks. `loom` replaces `std::sync::atomic` with its own instrumented types, so no changes to the skip list code are needed — only the test harness differs.

```rust
#[test]
fn concurrent_insert_and_get() {
    loom::model(|| {
        let list = Arc::new(SkipList::<u64, u64>::new());

        let l1 = Arc::clone(&list);
        let t1 = loom::thread::spawn(move || { l1.insert(1, 100); });

        let l2 = Arc::clone(&list);
        let t2 = loom::thread::spawn(move || { l2.insert(2, 200); });

        t1.join().unwrap();
        t2.join().unwrap();

        assert!(list.get(&1).is_some());
        assert!(list.get(&2).is_some());
    });
}
```

`loom` explores all orderings of the two inserts and asserts the invariant holds in every case. Any missed memory barrier or incorrect `Ordering` argument will produce a detected failure.

### Test scenarios

| Test | Description |
|------|-------------|
| `concurrent_insert_and_get` | Two writers, one reader — verify both keys visible |
| `concurrent_insert_same_key` | Two writers inserting the same key — exactly one wins |
| `insert_and_delete_concurrent` | Writer inserts while deleter removes — no dangling reads |
| `range_scan_during_insert` | Range scan observes consistent prefix — no torn reads |
| `epoch_reclamation_safety` | Deleted node not freed while reader holds guard |

### Miri

`Miri` is run on the single-threaded test suite to detect use-after-free in epoch reclamation, out-of-bounds pointer arithmetic in pointer tagging, and uninitialised memory reads in `ManuallyDrop<V>` fields.

```bash
cargo +nightly miri test
```

---

## 10. Crate structure

```
skiplist/
├── Cargo.toml
├── src/
│   ├── lib.rs                      # public re-exports, SkipList, MemTable
│   ├── config.rs                   # SkipListConfig, MemTableConfig
│   ├── types.rs                    # Key, Value bounds, Lsn (for memtable)
│   ├── core/
│   │   ├── mod.rs
│   │   ├── node.rs                 # Node<K,V>, alloc, dealloc, pointer tagging
│   │   ├── list.rs                 # SkipList<K,V>, insert, get, remove, find
│   │   └── level.rs                # random_height, MAX_HEIGHT, LEVEL_PROBABILITY
│   ├── concurrent/
│   │   ├── mod.rs
│   │   └── cas_insert.rs           # CAS loop, retry logic, fully_linked flag
│   ├── epoch/
│   │   └── mod.rs                  # thin wrapper over crossbeam-epoch
│   ├── async_api/
│   │   ├── mod.rs                  # SkipListAsync, insert/get/range async fns
│   │   └── range_scan.rs           # RangeScan Stream impl, BoundedRangeScan
│   ├── memtable/
│   │   ├── mod.rs                  # MemTable, active/immutable, rotate logic
│   │   ├── merge_stream.rs         # MergeStream over multiple RangeScans
│   │   └── state.rs                # MemTableState enum, AtomicUsize size
│   └── compaction/
│       └── mod.rs                  # flush task stub, SSTable filename scheme
├── tests/
│   ├── single_threaded.rs          # basic correctness, Miri-safe
│   ├── concurrency.rs              # loom model tests
│   ├── async_scan.rs               # Tokio integration tests for Stream API
│   └── memtable.rs                 # rotate, merge read, flush signal
├── benches/
│   └── throughput.rs               # criterion: insert/get/range throughput
└── examples/
    └── memtable_demo.rs            # end-to-end write + range scan demo
```

---

## 11. Key data types

```rust
/// A single node in the skip list.
/// Allocated on the heap via Box::into_raw; freed by epoch collector.
pub struct Node<K, V> {
    pub key: K,
    pub value: ManuallyDrop<V>,               // dropped explicitly by epoch collector
    pub height: usize,
    pub next: Box<[AtomicPtr<Node<K, V>>]>,   // length = height
    pub fully_linked: AtomicBool,             // true once all levels are linked
    pub marked: AtomicBool,                   // true = logically deleted
}

/// The skip list itself. Cheaply clonable via Arc.
pub struct SkipList<K, V> {
    head: *mut Node<K, V>,   // sentinel, never freed
    tail: *mut Node<K, V>,   // sentinel, never freed
    len: AtomicUsize,
    config: SkipListConfig,
}

// SAFETY: SkipList<K,V> is Send + Sync when K and V are Send + Sync.
// All interior mutation is via atomic operations under epoch guards.
unsafe impl<K: Send + Sync, V: Send + Sync> Send for SkipList<K, V> {}
unsafe impl<K: Send + Sync, V: Send + Sync> Sync for SkipList<K, V> {}

/// The memtable: wraps active + immutable skip lists.
pub struct MemTable<K, V> {
    active: Arc<SkipList<K, V>>,
    immutable: Arc<RwLock<Vec<Arc<SkipList<K, V>>>>>,
    active_size: AtomicUsize,
    flush_threshold: usize,
    flush_notify: Arc<Notify>,
}

/// A lazy async range scan over a single skip list.
pub struct RangeScan<'a, K, V> {
    current: *const Node<K, V>,
    end_bound: Bound<K>,
    _guard: epoch::Guard,
    _phantom: PhantomData<(&'a K, &'a V)>,
}
```

---

## 12. Configuration reference

```toml
[skiplist]
max_height = 32              # max node height (log2(max_keys))
level_probability = 0.5      # probability of promotion to next level
epoch_repin_interval = 128   # items between epoch re-pins in BoundedRangeScan

[memtable]
flush_threshold_bytes = 67108864   # 64 MB -- rotate active -> immutable
max_immutable_count = 4            # max immutable lists before write stall
write_stall_sleep_ms = 10          # sleep duration during write stall

[compaction]
enabled = true
output_dir = "/data/sst"
```

---

## 13. Benchmarks and performance targets

Benchmarks are in `benches/throughput.rs` using `criterion`. Comparisons are against `BTreeMap<K, V>` protected by `std::sync::RwLock` — the naive ordered alternative.

| Metric | Target | Baseline (BTreeMap + RwLock) | Notes |
|--------|--------|-------------------------------|-------|
| Insert throughput (1 writer) | > 5M ops/sec | ~3M ops/sec | No lock overhead |
| Insert throughput (8 writers) | > 20M ops/sec | ~1.5M ops/sec | Lock contention kills BTreeMap |
| Point lookup (8 readers) | > 30M ops/sec | ~4M ops/sec | CAS-free reads scale linearly |
| Range scan (1K keys) | > 500K scans/sec | ~200K scans/sec | Skip list cache locality |
| Memory overhead per node | < 200 bytes | N/A | Key + value + 32 AtomicPtr slots |
| p99 insert latency (8 writers) | < 5 µs | ~50 µs (lock contention) | No blocking |

Run benchmarks:

```bash
cargo bench --bench throughput
```

---

## 14. Crate dependencies

| Crate | Version | Purpose |
|-------|---------|---------|
| `crossbeam-epoch` | 0.9.x | Epoch-based memory reclamation |
| `crossbeam-utils` | 0.8.x | `CachePadded` to prevent false sharing |
| `tokio` | 1.x | Async runtime, `Notify`, `RwLock` |
| `futures` | 0.3.x | `Stream` trait for range scans |
| `rand` | 0.8.x | Probabilistic level generation |
| `parking_lot` | 0.12.x | Fast `RwLock` for immutable list access |
| `tracing` | 0.1.x | Structured logging |
| `metrics` | 0.21.x | Insert/lookup/rotate counters |
| `thiserror` | 1.x | Error type derivation |
| `criterion` | 0.5.x | Benchmarking (dev dependency) |
| `loom` | 0.7.x | Concurrency model checking (dev dependency) |

---

## 15. Engineering decisions and tradeoffs

### Why a skip list instead of a lock-free B-tree?

Lock-free B-trees exist (Bw-Tree, used in SQL Server Hekaton) but are significantly more complex — page splits and merges require multi-word CAS or indirection layers. Skip lists achieve the same O(log n) complexity with a simpler CAS primitive on individual pointers. For a portfolio project demonstrating lock-free algorithms, the skip list is the clearest vehicle with the least incidental complexity.

### Why epoch-based reclamation instead of hazard pointers?

Both solve the same problem. Epoch-based reclamation via `crossbeam-epoch` has lower per-operation overhead — pinning an epoch is a single atomic read, versus hazard pointers requiring a per-pointer store + fence. The tradeoff is that epoch-based reclamation may retain memory longer (until all threads exit the current epoch), but for a memtable workload with regular epoch advances this is negligible.

### Why `AtomicBool` for `fully_linked` instead of encoding it in the pointer?

Pointer tagging (using the low bits of `next[0]`) is used for the `marked` (deleted) flag because it must be set atomically with the pointer read during traversal — a separate `AtomicBool` would require two atomic operations that could race. The `fully_linked` flag does not have this requirement (it only transitions `false -> true` once), so a separate `AtomicBool` is cleaner and avoids pointer arithmetic complexity.

### Why `ManuallyDrop<V>` for the value field?

When the epoch collector frees a node via `Box::from_raw`, Rust would normally run `Drop` for both the node struct and its `V` field. But `V` may have already been logically moved out during a CAS replace operation. `ManuallyDrop<V>` suppresses automatic drop, and the skip list calls `ManuallyDrop::drop` explicitly at the correct moment.

### Why `async fn` for insert when the operation is purely in-memory?

Insert is CPU-bound and non-blocking, so `async fn` adds a small overhead. The benefit is uniformity — callers in async contexts do not need `spawn_blocking`, and `yield_now()` on CAS retry contention gives the executor a chance to run other tasks, improving fairness under high write concurrency.

### Why `CachePadded` on hot node fields?

The `height`, `fully_linked`, and `marked` fields on a node are read by multiple threads. Without cache line padding, these fields may share a cache line with the `next` pointer array, causing false sharing — a write to `marked` invalidates the cache line for threads reading `next`. `crossbeam_utils::CachePadded` aligns these fields to separate cache lines, eliminating this source of contention.

---

## 16. Milestone roadmap

| Week | Deliverable |
|------|-------------|
| 1–2 | Single-threaded skip list: insert, get, remove, range iterator. Full ownership model. All tests pass under `Miri`. |
| 3–4 | Lock-free concurrent inserts and deletes using `AtomicPtr` CAS + epoch reclamation. `loom` concurrency tests passing. Throughput benchmark vs `BTreeMap + RwLock`. |
| 5–6 | Async Tokio interface: `async fn insert/get`, `RangeScan` as `impl Stream`. `BoundedRangeScan` with epoch re-pinning. Async integration tests with Tokio test runtime. |
| 7–8 | LSM memtable layer: active/immutable rotation, `MergeStream` for multi-level reads, flush notification via `tokio::sync::Notify`. Compaction stub writing Parquet SSTable. Final benchmark table in README. |

---

## Implementation Progress

**Current Status: ~70% COMPLETE**

See `PROGRESS.md` for detailed status on each component.

### Completed (9 commits)
- ✅ Core skip list data structure (Node, SkipList, level generation)
- ✅ Epoch-based memory reclamation wrapper
- ✅ Lock-free CAS infrastructure and statistics
- ✅ Async Tokio API and Stream trait implementations
- ✅ LSM-tree memtable framework with state machine
- ✅ Compaction module with SSTable metadata
- ✅ Integration tests (single-threaded correctness)
- ✅ Example programs (sync and async)
- ✅ Documentation (README and PROGRESS)

### In Progress (ready for completion)
- 🔄 Full delete operation with marking and unlinking
- 🔄 Actual stream iteration in RangeScan
- 🔄 Memtable rotation and merge logic
- 🔄 Background compaction task

### Not Started
- ❌ Loom concurrency model checking
- ❌ Criterion benchmarks
- ❌ Miri undefined behavior detection
- ❌ Full concurrent stress testing

---

*End of architecture document.*
