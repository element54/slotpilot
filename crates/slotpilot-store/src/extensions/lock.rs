//! The one lock for writing to the extensions folder.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};

use slotpilot_core::LockExt;

/// Held by everything that writes to `extensions/`.
static WRITING: Mutex<()> = Mutex::new(());

thread_local! {
    /// Whether this thread holds [`WRITING`].
    static HOLDING: Cell<bool> = const { Cell::new(false) };
}

/// The write lock held ([`write_lock`]); released when dropped.
#[must_use = "the lock is released at once"]
pub struct WriteGuard {
    _guard: MutexGuard<'static, ()>,
}

impl Drop for WriteGuard {
    fn drop(&mut self) {
        HOLDING.with(|holding| holding.set(false));
    }
}

/// The lock for writing to the extensions folder: import, replace and
/// delete take it, as do making and changing a theme or a certificate
/// design. Writes are rare, so one lock for all of them is enough. It is
/// not reentrant: a function that holds it must not call another that
/// takes it.
pub fn write_lock() -> WriteGuard {
    let guard = WRITING.lock_or_recover();
    HOLDING.with(|holding| holding.set(true));
    WriteGuard { _guard: guard }
}

/// Whether this thread holds the write lock.
pub(super) fn holding_write_lock() -> bool {
    HOLDING.with(Cell::get)
}
