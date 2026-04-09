# Architecture Notes

## Design Decisions

### 1. Skip List Over B-Tree
- **Why**: Simpler CAS primitive, cleaner lock-free implementation
- **Tradeoff**: Slightly worse cache locality than B-tree but much simpler code

### 2. Epoch-Based GC Over Reference Counting
- **Why**: Lower per-operation overhead, amortized reclamation
- **Tradeoff**: Memory retained longer until epoch advancement

### 3. Logical + Physical Deletion
- **Why**: Avoids ABA problem in concurrent scenarios
- **Implementation**: Marked bit in pointer, physical unlink on next traversal

### 4. Async API Over Blocking Calls
- **Why**: Fits naturally into Tokio ecosystem, prevents executor starvation
- **Implementation**: `tokio::task::yield_now()` on contention

## Memory Layout

```
Node<K, V> {
    key: K,
    value: ManuallyDrop<V>,
    height: usize,
    next: [AtomicPtr; height],
    fully_linked: AtomicBool,
    marked: AtomicBool,
}
```

Total overhead per node (beyond K/V):
- 3 * usize (height, flags, padding) = ~24 bytes
- 32 * 8 bytes max (AtomicPtr array) = 256 bytes
- **Total**: ~280 bytes per node worst-case

## Ordering Semantics

| Operation | Ordering | Reasoning |
|-----------|----------|-----------|
| Load pointer | Acquire | Observe all prior writes |
| Store pointer (pre-CAS) | Relaxed | Not yet visible |
| CAS pointer | AcqRel | Full sync with all threads |
| Mark deletion | Release | Visibility of value writes |
| Detect mark | Acquire | See deletion release |

## Search Algorithm

```
for level from MAX_HEIGHT down to 0:
    while current.next[level].key < search_key:
        advance forward
    descend to next level

// At level 0: compare key
if current.key == search_key:
    return value
else:
    return None
```

Time complexity: O(log n) expected, O(n) worst-case (degenerate random levels)

## Insertion Algorithm

```
1. Random height generation
2. Search for insertion points at each level
3. For each level h from 0 to height:
   a. Create new node with next[h] = successor
   b. CAS(predecessor[h].next[h], successor[h], new_node)
      - If success: level linked
      - If fail: retry search and relink
4. Mark fully_linked = true
```

Retries on contention: bounded by O(log n) height, amortized O(1) levels per insert

## Deletion Algorithm

```
1. Logical marking phase: set marked = true on target node
2. Physical unlinking: next traversal encounters marked node,
   CAS-unlinks and defers drop to epoch collector
3. Memory safety: all readers holding references protected by epoch guard
```

Two-phase approach prevents ABA problem where:
- Thread A reads pointer to Node X
- Thread B deletes X, frees memory, new Node Y allocated at same address
- Thread A writes to X, but actually writes to Y
- Result: corruption

With marking, Node X is logically invisible even if not yet physically removed.

## Epoch-Based Reclamation Timeline

```
Epoch 5 (active, ~128 operations old)
  └─ Thread A: drop(RangeGuard)
     └─ No longer pinning epoch 5
  └─ Global coordinator advances: Epoch 5 -> Epoch 6
     └─ Can now drop all deferred memory from Epoch 5

Thread B: pin() returns Guard(6)
  └─ Can read inserted nodes with safety guarantee:
     └─ Won't be freed until all threads exit Epoch 6
     └─ Which won't happen while Thread B holds Guard(6)
```

## Skip List Invariants

1. **All keys present at all levels above the base level**
   - If node appears at level h, it appears at all levels < h

2. **Ordered at each level**
   - key[i] < key[i+1] at each level

3. **Head and tail sentinels**
   - Always present at all levels
   - key[head] = -∞, key[tail] = +∞

4. **Fully linked before visibility**
   - Reader sees node only after all levels linked
   - Enforced via fully_linked flag read with Acquire

## Performance Characteristics

| Operation | Time | Space | Contention |
|-----------|------|-------|-----------|
| Insert | O(log n) | O(1) | Increases with level count |
| Get | O(log n) | O(1) low | None (read-only) |
| Remove | O(log n) | Deferred | Increases with level count |
| Range scan | O(k) | O(1) | Epoch guard retention |
| Memory waste | O(n log n) | N/A | Max height pointers |

## Future Optimizations

1. **Cache-line padding**: Separate hot/cold fields
2. **Lock-free delete**: Physical unlink without marking phase
3. **Skip list fusion**: Merge adjacent levels to reduce pointer chasing
4. **Range scan prefetching**: Predict next node access
5. **Compressed pointers**: Use 32-bit offsets instead of 64-bit for huge arrays
