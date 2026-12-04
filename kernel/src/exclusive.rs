//! One owner at a time for the kernel's state on a single core: IRQs are masked
//! while it is held (ADR 0037), so a tick cannot switch away from the thread that
//! holds it, and a flag reports re-entry. The heap, the scheduler and the process
//! table use it.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering, compiler_fence};

use crate::arch::IrqGuard;

/// What ADR 0029 asked the items after it, and what was done, as the heap's lock
/// needed it (the scheduler's state and the process table take the same):
///
/// What ADR 0029 asked of the items after it, and what was done:
///
/// - K6, interrupts, and K7, threads: the masking above (`IrqGuard` saves and
///   restores `DAIF`, so it nests and never unmasks a caller that had IRQs
///   masked). Because it is only ever held with IRQs masked, a handler never finds
///   it held: one that allocated would not be reported. That a policy's `pick`
///   must not allocate is a rule of its bounded time (ADR 0037), not something
///   this check enforces.
/// - Memory ordering: on one core the masked section is not interleaved with
///   anything, `msr daifset` is a compiler barrier and so are the fences below;
///   one core sees its own accesses in order, and exception entry and `eret`
///   are context synchronisation events, so no hardware barrier or atomic
///   `swap` is needed. K11 must replace all of this.
/// - Panics: if the closure panics the flag stays set, and an allocation on the
///   panic path would hit the re-entry assertion. The panic handler must not
///   allocate (it does not).
/// - K11, cores: a spin lock on `compare_exchange`. A plain load and store
///   cannot exclude a second core. Not done now because exclusive accesses to
///   memory that is Device or non-cacheable may never succeed on real cores
///   (the direct path runs uncached), and `memory.rs` avoids them for the same
///   reason.
pub struct Exclusive<T> {
    /// What it guards, for the report of a re-entry.
    what: &'static str,
    busy: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: access goes through `with`, which masks IRQs and refuses a second
// entry. With one core that is exclusion; K11 must change `with` before a
// second core runs (see the type's documentation).
unsafe impl<T: Send> Sync for Exclusive<T> {}

impl<T> Exclusive<T> {
    pub const fn new(what: &'static str, value: T) -> Self {
        Self {
            what,
            busy: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    pub fn with<R>(&self, use_value: impl FnOnce(&mut T) -> R) -> R {
        // A tick must not switch away from a thread that holds the heap (ADR 0037).
        let _irqs_masked = IrqGuard::new();
        // A plain load and store, not `swap`: see the type's documentation.
        assert!(
            !self.busy.load(Ordering::Relaxed),
            "{} was entered while it was in use",
            self.what
        );
        self.busy.store(true, Ordering::Relaxed);
        compiler_fence(Ordering::SeqCst);
        // SAFETY: the flag above is set, so this is the only reference to the
        // value until it is cleared below.
        let result = use_value(unsafe { &mut *self.value.get() });
        compiler_fence(Ordering::SeqCst);
        self.busy.store(false, Ordering::Relaxed);
        result
    }
}
