/// Configuration for skip list behavior
#[derive(Debug, Clone)]
pub struct SkipListConfig {
    pub max_height: usize,
    pub level_probability: f64,
}

impl SkipListConfig {
    pub fn new(max_height: usize, level_probability: f64) -> Self {
        Self {
            max_height,
            level_probability,
        }
    }

    pub fn default() -> Self {
        Self {
            max_height: 32,
            level_probability: 0.5,
        }
    }
}

/// Configuration for memtable behavior
#[derive(Debug, Clone)]
pub struct MemTableConfig {
    pub flush_threshold_bytes: usize,
    pub max_immutable_count: usize,
    pub write_stall_sleep_ms: u64,
}

impl MemTableConfig {
    pub fn new(flush_threshold_bytes: usize, max_immutable_count: usize, write_stall_sleep_ms: u64) -> Self {
        Self {
            flush_threshold_bytes,
            max_immutable_count,
            write_stall_sleep_ms,
        }
    }

    pub fn default() -> Self {
        Self {
            flush_threshold_bytes: 67108864, // 64 MB
            max_immutable_count: 4,
            write_stall_sleep_ms: 10,
        }
    }
}
