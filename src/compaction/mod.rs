/// Compaction and flushing mechanism for SSTables
///
/// When a memtable grows beyond the flush threshold, its immutable skip lists
/// are flushed to disk as sorted SSTables (Parquet format in this implementation).

use std::path::PathBuf;
use chrono::Local;

/// Configuration for compaction and SSTable output
#[derive(Debug, Clone)]
pub struct CompactionConfig {
    pub enabled: bool,
    pub output_dir: PathBuf,
}

impl CompactionConfig {
    pub fn new(enabled: bool, output_dir: PathBuf) -> Self {
        CompactionConfig { enabled, output_dir }
    }

    pub fn default() -> Self {
        CompactionConfig {
            enabled: true,
            output_dir: PathBuf::from("/data/sst"),
        }
    }
}

/// Metadata for an SSTable file
#[derive(Debug, Clone)]
pub struct SStableMetadata {
    pub min_key: String,
    pub max_key: String,
    pub timestamp: i64,
    pub key_count: usize,
    pub size_bytes: usize,
}

impl SStableMetadata {
    /// Generate SSTable filename from metadata
    pub fn filename(&self) -> String {
        format!(
            "sst_{}_{}_{}",
            self.min_key, self.max_key, self.timestamp
        )
    }

    /// Generate full path for SSTable output
    pub fn full_path(&self, output_dir: &std::path::Path) -> PathBuf {
        output_dir.join(format!("{}.parquet", self.filename()))
    }
}

/// Compaction statistics and progress tracking
#[derive(Debug, Clone, Default)]
pub struct CompactionStats {
    pub total_flushes: u64,
    pub total_keys_flushed: u64,
    pub total_bytes_flushed: u64,
    pub avg_flush_time_ms: f64,
}

impl CompactionStats {
    pub fn new() -> Self {
        CompactionStats::default()
    }

    pub fn record_flush(&mut self, keys_count: usize, bytes_count: usize, duration_ms: f64) {
        self.total_flushes += 1;
        self.total_keys_flushed += keys_count as u64;
        self.total_bytes_flushed += bytes_count as u64;
        
        // Update running average
        self.avg_flush_time_ms = 
            (self.avg_flush_time_ms * (self.total_flushes - 1) as f64 + duration_ms) 
            / self.total_flushes as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sstable_metadata() {
        let meta = SStableMetadata {
            min_key: "a".to_string(),
            max_key: "z".to_string(),
            timestamp: 1234567890,
            key_count: 1000,
            size_bytes: 50000,
        };

        let filename = meta.filename();
        assert!(filename.contains("a"));
        assert!(filename.contains("z"));
        assert!(filename.contains("1234567890"));
    }

    #[test]
    fn test_compaction_stats() {
        let mut stats = CompactionStats::new();
        stats.record_flush(100, 5000, 10.0);
        stats.record_flush(150, 7500, 15.0);

        assert_eq!(stats.total_flushes, 2);
        assert_eq!(stats.total_keys_flushed, 250);
        assert_eq!(stats.total_bytes_flushed, 12500);
    }
}
