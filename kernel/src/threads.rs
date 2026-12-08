//! Kernel threads and the scheduler's mechanism (ADR 0037).
//!
//! The decisions are `sched`'s (the thread table, the ready set, the slice, the
//! checks on a policy's answer). This module owns what the architecture
//! provides: each thread's saved context, which is always a `TrapFrame`, its
//! stack, and the entry points the exception handlers call. A switch returns
//! from an exception into another thread's frame.
//!
//! One core: every access to the scheduler's state is with IRQs masked, by a
//! guard in a thread and by exception entry in a handler.

mod selftest;

use alloc::boxed::Box;
use core::sync::atomic::{AtomicUsize, Ordering};

use kernelvm::{PAGE_SIZE, THREAD_STACK_SIZE, thread_stack};
use sched::{Core, MAX_THREADS, Policy, Switch, ThreadId, ThreadIndex};

use crate::arch::{self, SVC_EXIT, SVC_YIELD, TrapFrame, mmu};
use crate::exclusive::Exclusive;
use crate::heap;

pub use sched::{Counters, IDLE};
#[cfg(feature = "selftest-thread-overflow")]
pub use selftest::canary_intact;
pub use selftest::selftest;

const STACK_PAGES: usize = (THREAD_STACK_SIZE / PAGE_SIZE) as usize;
// Every slot of the table has its stack inside the window, and the per-slot
// page count fits its byte.
const _: () = assert!(
    thread_stack(MAX_THREADS - 1).end
        <= kernelvm::THREAD_STACK_BASE + kernelvm::THREAD_STACK_WINDOW
);
const _: () = assert!(STACK_PAGES <= u8::MAX as usize);

/// A thread's entry: it receives the argument it was spawned with and ends the
/// thread by returning.
pub type Entry = extern "C" fn(usize);

#[derive(Debug, PartialEq, Eq)]
pub enum SpawnError {
    /// Every entry of the thread table is in use.
    TableFull,
    /// No frame left for the thread's stack.
    NoStack,
}

impl core::fmt::Display for SpawnError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::TableFull => "the thread table is full",
            Self::NoStack => "no frame is left for the thread's stack",
        })
    }
}

struct Scheduler {
    core: Core,
    frames: [TrapFrame; MAX_THREADS],
    /// `None` until `init`: a tick before then is not the scheduler's.
    policy: Option<Box<dyn Policy>>,
    /// How many pages of each slot's stack are mapped, counted from the bottom.
    /// They are never unmapped: a slot is reused by the next thread that gets its
    /// index, and a slot that was only partly mapped when frames ran out is
    /// finished by the next spawn.
    stack_pages: [u8; MAX_THREADS],
}

static SCHEDULER: Exclusive<Scheduler> = Exclusive::new(
    "the scheduler",
    Scheduler {
        core: Core::new(),
        frames: [TrapFrame::ZERO; MAX_THREADS],
        policy: None,
        stack_pages: [0; MAX_THREADS],
    },
);

/// The index of the running thread, for the panic report, which cannot take the
/// scheduler.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// The running thread's index.
pub fn current_index() -> ThreadIndex {
    CURRENT.load(Ordering::Relaxed)
}

/// Whether IRQs are masked while the scheduler's state is held (ADR 0037).
pub fn state_masks_interrupts() -> bool {
    SCHEDULER.with(|_| arch::irqs_masked())
}

pub fn counters() -> Counters {
    SCHEDULER.with(|scheduler| scheduler.core.counters())
}

/// Starts the scheduler with `policy` and the idle thread. The running code
/// becomes thread 0.
pub fn init(policy: Box<dyn Policy>) {
    assert!(
        arch::current_el() == 1,
        "threads: the kernel runs at EL1 once the boot code has dropped there"
    );
    // The idle thread's frame first: once the policy is installed a tick may
    // switch to it.
    let idle = prepare_frame(IDLE, idle_main, 0).expect("a stack for the idle thread");
    SCHEDULER.with(|scheduler| {
        assert!(scheduler.policy.is_none(), "the scheduler started twice");
        scheduler.frames[IDLE] = idle;
        scheduler.policy = Some(policy);
    });
}

/// What the idle thread does when nothing is ready.
extern "C" fn idle_main(_: usize) {
    // With the tick stopped nothing wakes this thread on purpose: IRQs are masked,
    // as `halt` masks them, so an interrupt firmware left enabled cannot spin it.
    if !arch::timer::is_running() {
        arch::disable_interrupts();
    }
    selftest::idle_reached();
    loop {
        arch::wait_for_interrupt();
    }
}

/// Maps the stack of slot `index` if it is not yet, and builds the frame of a
/// thread that starts at `entry`.
fn prepare_frame(
    index: ThreadIndex,
    entry: Entry,
    argument: usize,
) -> Result<TrapFrame, SpawnError> {
    let stack = thread_stack(index);
    let have = SCHEDULER.with(|scheduler| usize::from(scheduler.stack_pages[index]));
    if have < STACK_PAGES {
        let next = stack.start + have as u64 * PAGE_SIZE;
        let added = heap::with_frames(|frames| mmu::map_pages(frames, next, STACK_PAGES - have));
        // Whatever was mapped stays mapped and is counted, so a later spawn
        // continues from there and does not run into its own pages.
        SCHEDULER.with(|scheduler| scheduler.stack_pages[index] = (have + added) as u8);
        if have + added < STACK_PAGES {
            return Err(SpawnError::NoStack);
        }
    }
    Ok(TrapFrame::new_thread(
        entry as usize,
        argument,
        stack.end,
        arch::exit_current_thread as *const () as usize,
    ))
}

/// Starts a thread at `entry(argument)`. It runs when the scheduler picks it.
pub fn spawn(entry: Entry, argument: usize) -> Result<ThreadId, SpawnError> {
    let id = SCHEDULER
        .with(|scheduler| scheduler.core.reserve())
        .ok_or(SpawnError::TableFull)?;
    match prepare_frame(id.index, entry, argument) {
        Ok(frame) => {
            SCHEDULER.with(|scheduler| {
                scheduler.frames[id.index] = frame;
                scheduler.core.start(id);
            });
            Ok(id)
        }
        Err(error) => {
            SCHEDULER.with(|scheduler| scheduler.core.release(id));
            Err(error)
        }
    }
}

/// Gives up the rest of the running thread's slice.
pub fn yield_now() {
    arch::yield_now();
}

pub fn is_finished(id: ThreadId) -> bool {
    SCHEDULER.with(|scheduler| scheduler.core.is_finished(id))
}

/// Saves the outgoing thread's context in its slot and loads the incoming one
/// into `frame`, which the exception return then restores.
fn apply(scheduler: &mut Scheduler, switch: Switch, frame: &mut TrapFrame) {
    if let Some(from) = switch.from {
        scheduler.frames[from] = *frame;
    }
    *frame = scheduler.frames[switch.to];
    CURRENT.store(switch.to, Ordering::Relaxed);
    // The lower half goes with the thread (ADR 0039).
    crate::process::activate(switch.from, switch.to);
}

/// The tick was taken and ended: counts it against the running thread's slice
/// and switches when the policy says so. Called by the IRQ handler, IRQs masked.
pub fn on_tick(frame: &mut TrapFrame) {
    SCHEDULER.with(|scheduler| {
        let Scheduler { core, policy, .. } = &mut *scheduler;
        let Some(policy) = policy.as_mut() else {
            return;
        };
        if let Some(switch) = core.on_tick(policy.as_mut(), crate::interrupts::ticks()) {
            apply(scheduler, switch, frame);
        }
    });
}

/// The running thread gives up the rest of its slice. Called with IRQs masked
/// by the handler of an SVC from the kernel or from a program (ADR 0039).
pub fn yield_from(frame: &mut TrapFrame) {
    SCHEDULER.with(|scheduler| {
        let Scheduler { core, policy, .. } = &mut *scheduler;
        let policy = policy
            .as_mut()
            .expect("a thread yielded before the scheduler started");
        if let Some(switch) = core.yield_now(policy.as_mut(), crate::interrupts::ticks()) {
            apply(scheduler, switch, frame);
        }
    });
}

/// The running thread ends, whether it returned, exited or was killed: its entry
/// is freed and `frame` becomes the next thread's. Called with IRQs masked.
pub fn end_current(frame: &mut TrapFrame) {
    SCHEDULER.with(|scheduler| {
        let Scheduler { core, policy, .. } = &mut *scheduler;
        let policy = policy
            .as_mut()
            .expect("a thread ended before the scheduler started");
        let switch = core.exit(policy.as_mut(), crate::interrupts::ticks());
        apply(scheduler, switch, frame);
    });
}

/// The running thread waits for something the kernel completes (ADR 0043): its
/// frame is saved, another thread's is loaded into `frame`, and the thread is not
/// ready again until `wake`. Called with IRQs masked by a system call handler.
pub fn block_from(frame: &mut TrapFrame) {
    SCHEDULER.with(|scheduler| {
        let Scheduler { core, policy, .. } = &mut *scheduler;
        let policy = policy
            .as_mut()
            .expect("a thread blocked before the scheduler started");
        let switch = core.block(policy.as_mut(), crate::interrupts::ticks());
        apply(scheduler, switch, frame);
    });
}

/// Makes the blocked thread at `index` ready. It runs when the policy picks it.
pub fn wake(index: ThreadIndex) {
    SCHEDULER.with(|scheduler| {
        let id = scheduler.core.id_of(index);
        assert!(scheduler.core.wake(id), "woke a thread that just ended");
    });
}

/// Edits the saved frame of a thread that is not running: how the kernel
/// completes the system call of a blocked thread (ADR 0043).
pub fn with_frame<R>(index: ThreadIndex, edit: impl FnOnce(&mut TrapFrame) -> R) -> R {
    SCHEDULER.with(|scheduler| {
        assert!(
            scheduler.core.current().index != index,
            "the frame of the running thread is not in the table"
        );
        edit(&mut scheduler.frames[index])
    })
}

/// Whether the thread `id` is blocked now.
pub fn is_blocked(id: ThreadId) -> bool {
    SCHEDULER.with(|scheduler| scheduler.core.is_blocked(id))
}

/// Ends a thread that is not running (ADR 0043).
pub fn terminate(id: ThreadId) -> Result<(), sched::TerminateError> {
    SCHEDULER.with(|scheduler| scheduler.core.terminate(id))
}

/// The SVCs the threads use. True when `immediate` was one of them; anything
/// else is not handled here.
pub fn handle_svc(immediate: u64, frame: &mut TrapFrame) -> bool {
    match immediate {
        SVC_YIELD => yield_from(frame),
        SVC_EXIT => end_current(frame),
        _ => return false,
    }
    true
}

/// Takes an entry of the thread table for a program, which needs no stack of its
/// own (ADR 0039): its state is its frame. It does not run until `start_user`.
pub fn reserve_user() -> Result<ThreadId, SpawnError> {
    SCHEDULER
        .with(|scheduler| scheduler.core.reserve())
        .ok_or(SpawnError::TableFull)
}

/// Makes a reserved program's thread ready, starting at `frame`.
pub fn start_user(id: ThreadId, frame: TrapFrame) {
    assert!(frame.is_user(), "a program must start at EL0");
    SCHEDULER.with(|scheduler| {
        scheduler.frames[id.index] = frame;
        scheduler.core.start(id);
    });
}

/// The end of the boot thread's work: it ends, and the idle thread keeps the
/// core. Nothing returns here.
pub fn retire_boot_thread() -> ! {
    arch::exit_current_thread()
}
