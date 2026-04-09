// Benchmarks for skip list operations
use criterion::{black_box, criterion_group, criterion_main, Criterion};
use skiplist::SkipList;

fn benchmark_insert(c: &mut Criterion) {
    c.bench_function("insert_sequential_1k", |b| {
        b.iter(|| {
            let list = SkipList::new();
            for i in 0..1000 {
                list.insert(black_box(i), black_box(format!("value_{}", i)));
            }
        })
    });
}

fn benchmark_get(c: &mut Criterion) {
    c.bench_function("get_random_1k", |b| {
        b.iter_batched(
            || {
                let list = SkipList::new();
                for i in 0..1000 {
                    list.insert(i, format!("value_{}", i));
                }
                list
            },
            |list| {
                for i in (0..1000).step_by(7) {
                    let _ = list.get(&black_box(i));
                }
            },
            criterion::BatchSize::SmallInput,
        )
    });
}

fn benchmark_mixed(c: &mut Criterion) {
    c.bench_function("mixed_insert_get_100k", |b| {
        b.iter(|| {
            let list = SkipList::new();
            for i in 0..100000 {
                if i % 10 == 0 {
                    let _ = list.get(&black_box(i / 10));
                } else {
                    list.insert(black_box(i), black_box(format!("v{}", i)));
                }
            }
        })
    });
}

criterion_group!(benches, benchmark_insert, benchmark_get, benchmark_mixed);
criterion_main!(benches);
