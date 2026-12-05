//! Clean-room Windows kernel IRQL-safe spinlock wrappers (`ntoskrnl.exe`).
//!
//! Uses `KeInitializeSpinLock`, `KeAcquireSpinLockRaiseToDpc`, `KeReleaseSpinLock`,
//! `KeAcquireSpinLockAtDpcLevel`, `KeReleaseSpinLockFromDpcLevel`, and `KeGetCurrentIrql`
//! (all verified statically imported by `621.47` `nvlddmkm.sys` `[A]`).

use crate::nt::{
    KSpinLock, KeAcquireSpinLockAtDpcLevel, KeAcquireSpinLockRaiseToDpc, KeGetCurrentIrql,
    KeInitializeSpinLock, KeReleaseSpinLock, KeReleaseSpinLockFromDpcLevel, Kirql, DISPATCH_LEVEL,
};
use core::cell::UnsafeCell;

/// Non-pageable kernel spinlock suitable for synchronizing `WddmAdapterContext` across
/// `PASSIVE_LEVEL` DDIs and `DISPATCH_LEVEL` DPCs.
#[repr(C)]
pub struct SpinLock {
    raw: UnsafeCell<KSpinLock>,
}

unsafe impl Sync for SpinLock {}

impl SpinLock {
    pub const fn uninit() -> Self {
        Self {
            raw: UnsafeCell::new(0),
        }
    }

    /// Initializes the underlying `KSPIN_LOCK` via `KeInitializeSpinLock`.
    pub unsafe fn init(&self) {
        unsafe { KeInitializeSpinLock(self.raw.get()) };
    }

    /// Acquires the spinlock, raising IRQL to `DISPATCH_LEVEL` (`IRQL <= DISPATCH_LEVEL`).
    #[inline]
    pub unsafe fn lock_raise_to_dpc(&self) -> SpinLockGuard<'_> {
        let old_irql = unsafe { KeAcquireSpinLockRaiseToDpc(self.raw.get()) };
        SpinLockGuard {
            lock: self,
            old_irql,
        }
    }

    /// Acquires the spinlock when already executing at `DISPATCH_LEVEL` (e.g., inside `DxgkDdiDpcRoutine`).
    #[inline]
    pub unsafe fn lock_at_dpc(&self) -> SpinLockDpcGuard<'_> {
        unsafe { KeAcquireSpinLockAtDpcLevel(self.raw.get()) };
        SpinLockDpcGuard { lock: self }
    }

    /// Returns the current processor IRQL (`KeGetCurrentIrql`).
    #[inline]
    pub fn current_irql() -> Kirql {
        unsafe { KeGetCurrentIrql() }
    }

    /// Returns true if the caller is currently at `DISPATCH_LEVEL` or higher.
    #[inline]
    pub fn at_or_above_dpc() -> bool {
        Self::current_irql() >= DISPATCH_LEVEL
    }
}

pub struct SpinLockGuard<'a> {
    lock: &'a SpinLock,
    old_irql: Kirql,
}

impl Drop for SpinLockGuard<'_> {
    #[inline]
    fn drop(&mut self) {
        unsafe { KeReleaseSpinLock(self.lock.raw.get(), self.old_irql) };
    }
}

pub struct SpinLockDpcGuard<'a> {
    lock: &'a SpinLock,
}

impl Drop for SpinLockDpcGuard<'_> {
    #[inline]
    fn drop(&mut self) {
        unsafe { KeReleaseSpinLockFromDpcLevel(self.lock.raw.get()) };
    }
}
