//! Locks that keep working after a panic.
//!
//! A thread that panics while it holds a [`Mutex`] or [`RwLock`] poisons
//! it. The data behind it is still whole wherever this workspace locks
//! (each change is done in one go), so the service keeps going with it
//! instead of panicking too.

use std::sync::{
    Condvar, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard,
    WaitTimeoutResult,
};
use std::time::Duration;

/// [`Mutex::lock`], also after another thread panicked while holding it.
pub trait LockExt<T: ?Sized> {
    fn lock_or_recover(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> LockExt<T> for Mutex<T> {
    fn lock_or_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// [`RwLock::read`] and [`RwLock::write`], also after another thread
/// panicked while holding the lock.
pub trait RwLockExt<T: ?Sized> {
    fn read_or_recover(&self) -> RwLockReadGuard<'_, T>;
    fn write_or_recover(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T: ?Sized> RwLockExt<T> for RwLock<T> {
    fn read_or_recover(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_or_recover(&self) -> RwLockWriteGuard<'_, T> {
        self.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// [`Condvar::wait_timeout`], also after another thread panicked while
/// holding the lock.
pub trait CondvarExt {
    fn wait_timeout_or_recover<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult);
}

impl CondvarExt for Condvar {
    fn wait_timeout_or_recover<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult) {
        self.wait_timeout(guard, timeout)
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    /// Runs `hold` on another thread, which then panics with the lock held.
    fn panic_holding<L: Send + Sync + 'static>(lock: &Arc<L>, hold: fn(&L)) {
        let lock = lock.clone();
        let held = thread::spawn(move || hold(&lock));
        assert!(held.join().is_err());
    }

    #[test]
    fn a_mutex_locks_after_a_panic_in_another_thread() {
        let mutex = Arc::new(Mutex::new(1));
        panic_holding(&mutex, |mutex| {
            let mut value = mutex.lock().unwrap();
            *value = 2;
            panic!("panics while holding the lock");
        });
        assert!(mutex.is_poisoned());
        assert_eq!(*mutex.lock_or_recover(), 2);
        *mutex.lock_or_recover() = 3;
        assert_eq!(*mutex.lock_or_recover(), 3);
    }

    #[test]
    fn a_rw_lock_reads_and_writes_after_a_panic_in_another_thread() {
        let lock = Arc::new(RwLock::new(1));
        panic_holding(&lock, |lock| {
            let mut value = lock.write().unwrap();
            *value = 2;
            panic!("panics while holding the lock");
        });
        assert!(lock.is_poisoned());
        assert_eq!(*lock.read_or_recover(), 2);
        *lock.write_or_recover() = 3;
        assert_eq!(*lock.read_or_recover(), 3);
    }

    #[test]
    fn a_condvar_waits_after_a_panic_in_another_thread() {
        let mutex = Arc::new(Mutex::new(1));
        panic_holding(&mutex, |mutex| {
            let _value = mutex.lock().unwrap();
            panic!("panics while holding the lock");
        });
        let (value, waited) =
            Condvar::new().wait_timeout_or_recover(mutex.lock_or_recover(), Duration::ZERO);
        assert_eq!(*value, 1);
        assert!(waited.timed_out());
    }
}
