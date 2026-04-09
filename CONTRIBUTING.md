# Contributing to Skip List

This is a reference implementation project for educational and portfolio purposes. 

## Code Style

- Use `// SAFETY:` comments for all unsafe blocks
- Keep functions small and focused
- Add doc comments to public APIs
- Write tests for new functionality

## Safety Checklist

When modifying unsafe code:

- [ ] Invariant is documented
- [ ] Pointer arithmetic is bounds-checked
- [ ] Lifetime relationships are explicit
- [ ] All atomic operations use correct Ordering
- [ ] SAFETY comment explains the guarantee

## Testing Expectations

- Unit tests in module files
- Integration tests in `tests/` directory
- Benchmarks in `benches/`
- Run `cargo test` before commit
- Run `cargo clippy` for linting

## Commit Messages

Format:
```
<type>: <description>

<optional body>
```

Types:
- `feat:` New feature
- `fix:` Bug fix
- `refactor:` Code restructuring
- `docs:` Documentation
- `test:` Test additions
- `perf:` Performance improvement

Example:
```
feat: Add remove operation with logical marking

Implements two-phase deletion to avoid ABA problem.
Marked nodes are logically deleted but physically removed
lazily on next traversal. Tests cover deletion of existing
and non-existent keys.
```

## Pull Request Checklist

- [ ] Tests pass: `cargo test`
- [ ] Clippy passes: `cargo clippy`
- [ ] No unsafe without SAFETY comment
- [ ] Documentation updated
- [ ] Commit messages are clear
- [ ] Branch based on main/master

## Performance Considerations

- Minimize lock-free algorithm complexity
- Prefer relaxed atomic operations when possible
- Measure with `cargo bench` before/after changes
- Profile with `perf` on Linux or Instruments on macOS

## Architecture Stability

Core interfaces should remain stable:
- `SkipList::new(), insert(), get(), remove()`
- `MemTable::new(), insert(), get(), rotate()`
- `SkipListAsync::new(), insert(), get()`

Internal module organization can change freely.

## Known Limitations

Current implementation (70% complete):

- [ ] Stream iteration logic not fully implemented
- [ ] Concurrent stress testing incomplete
- [ ] Loom model checking pending
- [ ] Miri undefined behavior detection pending
- [ ] Benchmark comparison against baseline pending
- [ ] Background compaction task not spawned

See `PROGRESS.md` for detailed status.

## Questions?

Refer to:
- `ARCHITECTURE_NOTES.md` for design decisions
- `skiplist_architecture.md` for specification
- `PROGRESS.md` for current status
