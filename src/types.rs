/// Core type bounds for keys and values in the skip list
use std::fmt;

pub trait Key: Ord + Clone + Send + Sync + fmt::Debug {}
pub trait Value: Clone + Send + Sync + fmt::Debug {}

// Blanket implementations
impl<T: Ord + Clone + Send + Sync + fmt::Debug> Key for T {}
impl<T: Clone + Send + Sync + fmt::Debug> Value for T {}

/// Logical sequence number for ordering writes in the memtable
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Lsn(pub u64);

impl Lsn {
    pub fn new(value: u64) -> Self {
        Lsn(value)
    }

    pub fn next(&self) -> Self {
        Lsn(self.0.saturating_add(1))
    }
}
