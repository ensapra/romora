//! Locks that keep working after a panic.
//!
//! A std lock is "poisoned" when a thread panics while holding it, and every later
//! `lock().unwrap()` then panics too, so one bug would break that state for the rest
//! of the session. The data these locks guard (config, caches, job lists) is always
//! left whole between statements, so taking the guard back is safe and keeps the app
//! usable; the panic itself is still logged by the panic hook.

use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

pub trait MutexExt<T: ?Sized> {
    /// Locks, recovering the guard if an earlier holder panicked.
    fn locked(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> MutexExt<T> for Mutex<T> {
    fn locked(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub trait RwLockExt<T: ?Sized> {
    /// Read-locks, recovering the guard if an earlier writer panicked.
    fn read_locked(&self) -> RwLockReadGuard<'_, T>;
    /// Write-locks, recovering the guard if an earlier writer panicked.
    fn write_locked(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T: ?Sized> RwLockExt<T> for RwLock<T> {
    fn read_locked(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
    fn write_locked(&self) -> RwLockWriteGuard<'_, T> {
        self.write().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_panic_while_locked_does_not_break_the_lock() {
        let m = Arc::new(Mutex::new(1));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let mut g = m2.lock().unwrap();
            *g = 2;
            panic!("boom");
        })
        .join();
        assert!(m.is_poisoned());
        *m.locked() += 1;
        assert_eq!(*m.locked(), 3);
    }

    #[test]
    fn a_panic_while_write_locked_does_not_break_the_rwlock() {
        let l = Arc::new(RwLock::new(vec![1]));
        let l2 = l.clone();
        let _ = std::thread::spawn(move || {
            l2.write().unwrap().push(2);
            panic!("boom");
        })
        .join();
        l.write_locked().push(3);
        assert_eq!(*l.read_locked(), vec![1, 2, 3]);
    }
}
