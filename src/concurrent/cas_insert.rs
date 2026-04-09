/// Compare-and-swap based insertion algorithm for lock-free skip list
///
/// The algorithm works in phases:
/// 1. Search phase: find predecessors and successors at each level
/// 2. Node allocation: create new node with random height
/// 3. CAS loop: attempt to link at each level, retry on failure
/// 4. Mark fully_linked: make node visible to all readers

use std::cmp::Ordering as CmpOrdering;

/// Result of a CAS operation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CasResult {
    Success,
    Retry,
    Conflict,
}

/// Statistics for CAS-based operations
#[derive(Debug, Clone, Copy, Default)]
pub struct CasStats {
    pub attempts: u64,
    pub retries: u64,
    pub conflicts: u64,
}

impl CasStats {
    pub fn new() -> Self {
        CasStats::default()
    }

    pub fn record_attempt(&mut self) {
        self.attempts += 1;
    }

    pub fn record_retry(&mut self) {
        self.retries += 1;
    }

    pub fn record_conflict(&mut self) {
        self.conflicts += 1;
    }

    pub fn retry_ratio(&self) -> f64 {
        if self.attempts == 0 {
            0.0
        } else {
            self.retries as f64 / self.attempts as f64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cas_result() {
        assert_ne!(CasResult::Success, CasResult::Retry);
        assert_ne!(CasResult::Retry, CasResult::Conflict);
    }

    #[test]
    fn test_cas_stats() {
        let mut stats = CasStats::new();
        stats.record_attempt();
        stats.record_attempt();
        stats.record_retry();
        
        assert_eq!(stats.attempts, 2);
        assert_eq!(stats.retries, 1);
        assert_eq!(stats.retry_ratio(), 0.5);
    }
}
