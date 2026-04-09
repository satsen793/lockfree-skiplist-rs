/// Merge iterator for combining multiple range scans into a single sorted stream
///
/// Merges the active skip list with all immutable skip lists, yielding keys
/// in sorted order with deduplication (newer values win).

use futures::stream::Stream;
use std::collections::BinaryHeap;
use std::cmp::Ordering;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::marker::PhantomData;

/// Entry in the merge heap
struct HeapEntry<'a, K, V> {
    key: &'a K,
    value: &'a V,
    source: usize, // 0 = active, >0 = immutable index
}

impl<'a, K: Ord, V> Eq for HeapEntry<'a, K, V> {}

impl<'a, K: Ord, V> PartialEq for HeapEntry<'a, K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<'a, K: Ord, V> Ord for HeapEntry<'a, K, V> {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse for min-heap; prefer newer sources (active=0)
        match other.key.cmp(self.key) {
            Ordering::Equal => other.source.cmp(&self.source),
            o => o,
        }
    }
}

impl<'a, K: Ord, V> PartialOrd for HeapEntry<'a, K, V> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Merge stream combining multiple range scans
pub struct MergeStream<'a, K, V> {
    heap: BinaryHeap<HeapEntry<'a, K, V>>,
    last_key: Option<&'a K>,
    _phantom: PhantomData<(&'a K, &'a V)>,
}

impl<'a, K: Ord, V> MergeStream<'a, K, V> {
    pub fn new() -> Self {
        MergeStream {
            heap: BinaryHeap::new(),
            last_key: None,
            _phantom: PhantomData,
        }
    }
}

impl<'a, K: Ord, V> Stream for MergeStream<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn poll_next(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Self::Item>> {
        // Placeholder implementation
        Poll::Ready(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_merge_stream_creation() {
        let _stream: MergeStream<u64, String> = MergeStream::new();
        // Just test that it can be created
    }
}
