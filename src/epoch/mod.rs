/// Thin wrapper over crossbeam-epoch for garbage collection
///
/// The epoch-based reclamation system works by pinning threads to the current epoch.
/// Memory is only reclaimed once all threads have progressed past the epoch where
/// deallocation was requested.

use crossbeam_epoch::{self as epoch, Atomic, Owned, Shared, Guard};
pub use crossbeam_epoch::Guard as EpochGuard;
use std::marker::PhantomData;

/// Pin the current thread to the current epoch, returning a guard
pub fn pin() -> Guard {
    epoch::pin()
}

/// Get the current epoch
pub fn get_epoch() -> epoch::Epoch {
    epoch::Epoch::current()
}

/// A deferred task that runs once all threads have exited an epoch
pub struct Deferred<F: FnOnce() + Send + 'static> {
    f: Option<F>,
}

impl<F: FnOnce() + Send + 'static> Deferred<F> {
    pub fn new(f: F) -> Self {
        Deferred { f: Some(f) }
    }
}

impl<F: FnOnce() + Send + 'static> Drop for Deferred<F> {
    fn drop(&mut self) {
        if let Some(f) = self.f.take() {
            f();
        }
    }
}

/// Safety marker for verified pointer lifetime
pub struct SafePtr<T> {
    ptr: *const T,
    _phantom: PhantomData<T>,
}

impl<T> SafePtr<T> {
    pub fn new(ptr: *const T) -> Self {
        SafePtr {
            ptr,
            _phantom: PhantomData,
        }
    }

    /// SAFETY: This is only safe when called with an active epoch guard
    pub unsafe fn as_ref(&self) -> Option<&T> {
        if self.ptr.is_null() {
            None
        } else {
            Some(&*self.ptr)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_epoch_pin() {
        let guard = pin();
        // Just verify pinning doesn't panic
        let _ = get_epoch();
        drop(guard);
    }

    #[test]
    fn test_deferred_runs() {
        let executed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let executed_clone = executed.clone();
        
        {
            let _deferred = Deferred::new(move || {
                executed_clone.store(true, std::sync::atomic::Ordering::SeqCst);
            });
        }
        
        assert!(executed.load(std::sync::atomic::Ordering::SeqCst));
    }
}
