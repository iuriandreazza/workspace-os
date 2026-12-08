//! Processes (ADR 0039): an address space for the lower half and one thread of
//! the scheduler. The process table, the loader of an ELF image into a new
//! address space, and the end of a process, by its own exit or by a fault.
//!
//! The scheduler core (`sched`, ADR 0037) does not know what a process is: a
//! program's thread is an entry of its table whose saved frame is an EL0 frame.
//! The kernel's `threads` glue calls `activate` on every switch, so it and this
//! module know each other (the lower half and `TPIDR_EL0` go with the thread).

pub mod messages;
mod messages_selftest;
mod selftest;

use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use bootinfo::elf::{self, ElfError, UserRange};
use ipc::CapTable;
use kernelvm::{PAGE_SIZE, Permissions, USER_BASE, USER_END, USER_STACK};
use sched::{MAX_THREADS, ThreadId, ThreadIndex};

use crate::arch::{self, TrapFrame, mmu};
use crate::exclusive::Exclusive;
use crate::log::klog;
use crate::{board, heap, threads};

pub use messages::Grant;
pub use messages_selftest::selftest as messages_selftest;
pub use selftest::selftest;

struct Process {
    /// The root of its lower half.
    root: u64,
    name: &'static str,
    /// `TPIDR_EL0`, which EL0 writes freely and the exception frame does not hold.
    thread_pointer: u64,
    /// Times a tick took this process off the core while it ran at EL0.
    preemptions: u64,
    /// What it may do to endpoints (ADR 0043).
    caps: CapTable,
    /// The arguments of the call it is blocked in, for the thread that completes it.
    parked: messages::Parked,
}

// The record is moved by value when a process ends, on the exception stack of
// 16 KiB, so it must stay small (ADR 0043: a table of 32 slots).
const _: () = assert!(core::mem::size_of::<Process>() <= 2048);

static PROCESSES: Exclusive<[Option<Process>; MAX_THREADS]> =
    Exclusive::new("the process table", [const { None }; MAX_THREADS]);

/// Set by `init`: a program must not start on registers and a lower half that
/// nobody locked down.
static INITIALISED: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicU64 = AtomicU64::new(0);
static EXITED: AtomicU64 = AtomicU64::new(0);
static KILLED: AtomicU64 = AtomicU64::new(0);
/// Programs taken off the core by the tick while they ran at EL0.
static PREEMPTED_AT_EL0: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counters {
    pub started: u64,
    pub exited: u64,
    pub killed: u64,
    pub preempted_at_el0: u64,
}

pub fn counters() -> Counters {
    Counters {
        started: STARTED.load(Ordering::Relaxed),
        exited: EXITED.load(Ordering::Relaxed),
        killed: KILLED.load(Ordering::Relaxed),
        preempted_at_el0: PREEMPTED_AT_EL0.load(Ordering::Relaxed),
    }
}

/// Sets what EL0 may do and gives the lower half its shape. Once, before the
/// first process (`spawn` does it on first use); the boot test checks the result.
pub fn init() {
    // Masked for the whole of it: a tick must not run a second `spawn` in the
    // middle, and `INITIALISED` says it is done, not that it started.
    let _masked = arch::IrqGuard::new();
    if INITIALISED.load(Ordering::Relaxed) {
        return;
    }
    arch::init_user_registers();
    mmu::enable_user_half();
    arch::verify_user_registers();
    INITIALISED.store(true, Ordering::Relaxed);
}

#[derive(Debug)]
pub enum SpawnError {
    Image(ElfError),
    Memory(mmu::UserSpaceError),
    Threads(threads::SpawnError),
}

impl fmt::Display for SpawnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Image(error) => write!(f, "the program is not loadable: {error}"),
            Self::Memory(error) => write!(f, "{error}"),
            Self::Threads(error) => write!(f, "{error}"),
        }
    }
}

/// The part of the user range a program's segments may use: everything below
/// its stack and the unmapped page under it.
const IMAGE_RANGE: UserRange = UserRange {
    start: USER_BASE,
    end: USER_STACK.start - PAGE_SIZE,
};

fn permissions_of(segment: &elf::Segment) -> Permissions {
    if segment.is_executable() {
        Permissions::UserText
    } else if segment.is_writable() {
        Permissions::UserReadWrite
    } else {
        Permissions::UserReadOnly
    }
}

/// The bytes of `image` that belong in the page starting at `page`, for a
/// segment: its file bytes that fall inside that page (the rest is zero).
fn page_contents<'a>(image: &'a [u8], segment: &elf::Segment, page: u64) -> &'a [u8] {
    let file_end = segment.address + segment.file_size;
    let (from, to) = (page.max(segment.address), (page + PAGE_SIZE).min(file_end));
    if from >= to {
        return &[];
    }
    let start = (segment.file_offset + (from - segment.address)) as usize;
    &image[start..start + (to - from) as usize]
}

/// Builds the lower half of a program from its ELF `image`: each segment page
/// zeroed and filled, its stack, nothing else. Returns the root and the entry.
fn load(image: &[u8]) -> Result<(u64, u64), SpawnError> {
    let plan = elf::plan_user(image, IMAGE_RANGE).map_err(SpawnError::Image)?;
    heap::with_frames(|frames| {
        let mut builder = mmu::UserBuilder::new(frames).map_err(SpawnError::Memory)?;
        let built = (|| {
            for segment in plan.segments() {
                let permissions = permissions_of(segment);
                for page in segment.pages().step_by(PAGE_SIZE as usize) {
                    builder.map_page(page, permissions, page_contents(image, segment, page))?;
                }
            }
            for page in USER_STACK.step_by(PAGE_SIZE as usize) {
                builder.map_page(page, Permissions::UserReadWrite, &[])?;
            }
            Ok(())
        })();
        match built {
            Ok(()) => {
                let root = builder.finish();
                let audit = mmu::audit_user_space(root);
                assert!(
                    audit.wrong.is_none(),
                    "user space: the tables of a new process break ADR 0039 at {:#x}",
                    audit.wrong.unwrap_or(0)
                );
                Ok((root, plan.entry))
            }
            Err(error) => {
                builder.abandon();
                Err(SpawnError::Memory(error))
            }
        }
    })
}

/// Starts a process from an ELF image: it runs when the scheduler picks it. The
/// image is copied into frames of its own, so it may be dropped.
pub fn spawn(name: &'static str, image: &[u8]) -> Result<ThreadId, SpawnError> {
    spawn_with(name, image, &[])
}

/// `spawn` with capabilities in the first slots of the new process's table, in
/// order (ADR 0043: the handles `0x100`, `0x101`, ...). Only the kernel can do
/// this in K9. The endpoints must outlive the gap before the process holds them.
pub fn spawn_with(
    name: &'static str,
    image: &[u8],
    grants: &[Grant],
) -> Result<ThreadId, SpawnError> {
    assert!(
        grants.len() <= ipc::MAX_SLOTS,
        "more capabilities granted than a table holds"
    );
    init();
    let (root, entry) = load(image)?;
    let id = match threads::reserve_user() {
        Ok(id) => id,
        Err(error) => {
            release(root);
            return Err(SpawnError::Threads(error));
        }
    };
    PROCESSES.with(|table| {
        table[id.index] = Some(Process {
            root,
            name,
            thread_pointer: 0,
            preemptions: 0,
            caps: CapTable::new(),
            parked: messages::Parked::None,
        });
        messages::grant(table[id.index].as_mut().expect("just inserted"), grants);
    });
    STARTED.fetch_add(1, Ordering::Relaxed);
    threads::start_user(id, TrapFrame::new_user(entry, USER_END));
    Ok(id)
}

fn release(root: u64) -> usize {
    heap::with_frames(|frames| mmu::release_user_space(frames, root))
}

/// Moves what EL0 owns outside the frame from thread `from` to thread `to`:
/// points the lower half at the process of `to`, or at nothing for a kernel
/// thread, and swaps `TPIDR_EL0`. Called by the scheduler's switch, with IRQs
/// masked.
pub fn activate(from: Option<ThreadIndex>, to: ThreadIndex) {
    let root = PROCESSES.with(|table| {
        if let Some(process) = from.and_then(|index| table[index].as_mut()) {
            process.thread_pointer = arch::thread_pointer();
        }
        let incoming = table[to].as_ref();
        arch::set_thread_pointer(incoming.map_or(0, |process| process.thread_pointer));
        incoming.map(|process| process.root)
    });
    mmu::switch_lower_half(root);
}

pub fn finished(id: ThreadId) -> bool {
    threads::is_finished(id)
}

/// The root and name of the process that is running, for a system call.
pub fn current() -> (u64, &'static str, ThreadIndex) {
    let index = threads::current_index();
    PROCESSES.with(|table| {
        let process = table[index]
            .as_ref()
            .expect("a system call from a thread that is not a process");
        (process.root, process.name, index)
    })
}

/// Ends the running process: the thread ends and `frame` becomes the next
/// thread's, the lower half moves to the next thread's, and only then are the
/// process's frames given back, so no walk can reach a freed table.
fn end_current(frame: &mut TrapFrame, mut process: Process) {
    messages::process_ended(threads::current_index(), &mut process.caps);
    threads::end_current(frame);
    release(process.root);
}

fn take_current() -> (ThreadIndex, Process) {
    let index = threads::current_index();
    let process = PROCESSES
        .with(|table| table[index].take())
        .expect("an exception from EL0 in a thread that is not a process");
    (index, process)
}

/// `exit`: the program ends on its own.
pub fn exit_current(frame: &mut TrapFrame, status: u64) {
    let (index, process) = take_current();
    let mut console = board::console();
    klog!(
        Info,
        console,
        "process {index} \"{}\" exited with status {status}",
        process.name
    );
    EXITED.fetch_add(1, Ordering::Relaxed);
    end_current(frame, process);
}

/// A fault from EL0, or something no program may do: the process ends, the
/// kernel reports why, and nothing else is touched.
pub fn kill_current(frame: &mut TrapFrame, reason: fmt::Arguments) {
    let (index, process) = take_current();
    let mut console = board::console();
    klog!(
        Error,
        console,
        "process {index} \"{}\" killed: {reason}, pc {:#x}",
        process.name,
        frame.pc()
    );
    KILLED.fetch_add(1, Ordering::Relaxed);
    end_current(frame, process);
}

/// A tick took the program of thread `from` off the core.
pub fn count_preemption_at_el0(from: ThreadIndex) {
    PREEMPTED_AT_EL0.fetch_add(1, Ordering::Relaxed);
    PROCESSES.with(|table| {
        if let Some(process) = table[from].as_mut() {
            process.preemptions += 1;
        }
    });
}

/// How many times a tick took the process of thread `id` off the core.
pub fn preemptions_of(id: ThreadId) -> u64 {
    PROCESSES.with(|table| {
        table[id.index]
            .as_ref()
            .map_or(0, |process| process.preemptions)
    })
}

/// Ends the process of thread `id` from outside, which only kernel code can do in
/// K9 (ADR 0043): it leaves every queue and pending slot, its capabilities close
/// (waking what that wakes), its thread ends, and only then are its frames freed.
/// False when `id` is not a process any more.
pub fn kill(id: ThreadId) -> bool {
    // Masked for the whole of it: a tick between taking the process and ending its
    // thread would run a thread that has no process.
    let _masked = arch::IrqGuard::new();
    assert!(
        id.index != threads::current_index(),
        "a thread cannot kill its own process: it exits"
    );
    if threads::is_finished(id) {
        return false;
    }
    let Some(mut process) = PROCESSES.with(|table| table[id.index].take()) else {
        return false;
    };
    let mut console = board::console();
    klog!(
        Info,
        console,
        "process {} \"{}\" killed by the kernel",
        id.index,
        process.name
    );
    messages::process_ended(id.index, &mut process.caps);
    threads::terminate(id).expect("the victim of a kill is a thread that is not running");
    KILLED.fetch_add(1, Ordering::Relaxed);
    release(process.root);
    true
}
