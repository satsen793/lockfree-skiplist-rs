/// Error types for the skip list and memtable
use thiserror::Error;

#[derive(Error, Debug)]
pub enum SkipListError {
    #[error("Key not found")]
    KeyNotFound,
    
    #[error("Concurrent operation conflict")]
    ConcurrencyConflict,
    
    #[error("Memory allocation failed")]
    AllocationFailed,
    
    #[error("Invalid operation: {0}")]
    InvalidOperation(String),
}

#[derive(Error, Debug)]
pub enum MemTableError {
    #[error("Memtable is full and not accepting writes")]
    WritesStalled,
    
    #[error("Flush operation failed: {0}")]
    FlushFailed(String),
    
    #[error("Invalid state transition")]
    InvalidStateTransition,
    
    #[error("Skip list error: {0}")]
    SkipListError(#[from] SkipListError),
}

/// Result type for skip list operations
pub type Result<T> = std::result::Result<T, SkipListError>;

/// Result type for memtable operations
pub type MemTableResult<T> = std::result::Result<T, MemTableError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display() {
        let err = SkipListError::KeyNotFound;
        assert_eq!(err.to_string(), "Key not found");
    }

    #[test]
    fn test_error_chain() {
        let skip_err = SkipListError::AllocationFailed;
        let mem_err = MemTableError::from(skip_err);
        assert!(mem_err.source().is_some());
    }
}
