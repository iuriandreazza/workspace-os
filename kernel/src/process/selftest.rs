//! The boot test of user space (ADR 0039). Nothing it checks depends on the
//! host's speed: programs run one after another with the tick stopped, two that
//! hand over by a system call run in an order the round robin fixes, and under
//! the tick a program that never calls the kernel is released by the kernel
//! when it has seen the tick take it off the core twice.

use core::fmt::Write;

use kernelvm::PAGE_SIZE;
use sched::ThreadId;

use super::{PROCESSES, SpawnError, counters, finished, init, preemptions_of, spawn};
use crate::arch::{self, mmu};
use crate::interrupts;
use crate::log::klog;
use crate::{heap, threads};

macro_rules! program {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!(
                env!("OUT_DIR"),
                "/user/aarch64-unknown-none-softfloat/release/",
                $name
            )) as &[u8],
        )
    };
}

pub(super) use program;

const HELLO: (&str, &[u8]) = program!("hello");
const SPACE_A: (&str, &[u8]) = program!("space_a");
const SPACE_B: (&str, &[u8]) = program!("space_b");
const REFUSED: (&str, &[u8]) = program!("refused");
const SPINNER: (&str, &[u8]) = program!("spinner");
const CONTEXT: (&str, &[u8]) = program!("context");
const TPIDR_CLEAN: (&str, &[u8]) = program!("tpidr_clean");
const WRITE_SPAN: (&str, &[u8]) = program!("write_span");
const SANITISED: (&str, &[u8]) = program!("sanitised");
const DIRTY: (&str, &[u8]) = program!("dirty");
const FRESH: (&str, &[u8]) = program!("fresh");

/// One program per illegal act. Each must end in a report and none may reach the
/// line that says it survived.
const KILLERS: [(&str, &[u8]); 21] = [
    program!("kill_write_kernel_text"),
    program!("kill_read_kernel_data"),
    program!("kill_read_linear"),
    program!("kill_jump_kernel"),
    program!("kill_null_read"),
    program!("kill_below_stack"),
    program!("kill_write_own_text"),
    program!("kill_jump_stack"),
    program!("kill_privileged"),
    program!("kill_wfi"),
    program!("kill_fp"),
    program!("kill_bad_pc"),
    program!("kill_brk"),
    program!("kill_svc_immediate"),
    program!("kill_daif"),
    program!("kill_counter"),
    program!("kill_ctr"),
    program!("kill_cache_maintenance"),
    program!("kill_dcc"),
    program!("kill_dzva"),
    program!("kill_pmu"),
];

/// Where `spinner` keeps the byte it waits on: the first page of its data, which
/// the linker script puts after the code page and the constants page. If it were
/// wrong the program would never be released and the phase would time out.
const SPINNER_RELEASE: u64 = 0x20_2000;
/// The same for `context`: the first page of its data.
const CONTEXT_RELEASE: u64 = 0x20_2000;
/// How long a phase may take before it is a hang, in seconds of the counter.
const PHASE_LIMIT_SECONDS: u64 = 10;
/// Preemptions of a program at EL0 the test waits to see before it releases it.
const PREEMPTIONS_WANTED: u64 = 2;

pub(super) fn start((name, image): (&'static str, &[u8])) -> ThreadId {
    spawn(name, image).unwrap_or_else(|error| panic!("user space: {name}: {error}"))
}

/// Yields until `done` holds, or the phase's time is up.
pub(super) fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = interrupts::deadline_in_seconds(PHASE_LIMIT_SECONDS);
    while !done() {
        assert!(
            !interrupts::reached(deadline),
            "user space: {what} did not happen within {PHASE_LIMIT_SECONDS} s"
        );
        threads::yield_now();
    }
}

fn run(program: (&'static str, &[u8])) {
    let id = start(program);
    wait_until(program.0, || finished(id));
}

/// Writes one byte into the memory of the process `id`, through its own tables.
fn poke(id: ThreadId, address: u64, byte: u8) {
    let root = PROCESSES
        .with(|table| table[id.index].as_ref().map(|process| process.root))
        .expect("poke at a process that ended");
    let mut done = false;
    mmu::user_chunks(root, address, 1, true, |physical, _| {
        // SAFETY: `user_chunks` found the byte inside a writable page of this
        // process, a frame of RAM that the linear map covers at `pointer_to`.
        unsafe { (arch::pointer_to(physical) as *mut u8).write_volatile(byte) };
        done = true;
    })
    .unwrap_or_else(|error| panic!("user space: the spinner's byte is not writable: {error:?}"));
    assert!(done, "user space: nothing was written");
}

pub(super) fn free_frames() -> usize {
    heap::with_frames(|frames| frames.free_frames())
}

/// An image whose eight segments each sit in a gigabyte of their own: with its
/// stack they need more page tables than a program may have, so loading fails
/// half way, after pages and tables were taken.
fn scattered_image() -> [u8; 64 + 56 * 8] {
    const SEGMENTS: usize = 8;
    let mut file = [0u8; 64 + 56 * SEGMENTS];
    file[..4].copy_from_slice(b"\x7fELF");
    file[4] = 2;
    file[5] = 1;
    file[6] = 1;
    file[16..18].copy_from_slice(&2u16.to_le_bytes());
    file[18..20].copy_from_slice(&183u16.to_le_bytes());
    file[24..32].copy_from_slice(&(1u64 << 30).to_le_bytes());
    file[32..40].copy_from_slice(&64u64.to_le_bytes());
    file[54..56].copy_from_slice(&56u16.to_le_bytes());
    file[56..58].copy_from_slice(&(SEGMENTS as u16).to_le_bytes());
    for index in 0..SEGMENTS {
        let at = 64 + 56 * index;
        let address = (index as u64 + 1) << 30;
        file[at..at + 4].copy_from_slice(&1u32.to_le_bytes());
        // Readable and executable, so the entry point is in an executable segment.
        file[at + 4..at + 8].copy_from_slice(&5u32.to_le_bytes());
        file[at + 16..at + 24].copy_from_slice(&address.to_le_bytes());
        file[at + 24..at + 32].copy_from_slice(&address.to_le_bytes());
        file[at + 40..at + 48].copy_from_slice(&0x1000u64.to_le_bytes());
    }
    file
}

/// Images the kernel must refuse: nothing is left behind, no frame and no thread.
fn refused_images(mut out: impl Write) {
    let frames_before = free_frames();
    let started = counters().started;
    assert!(
        matches!(spawn("empty", &[]), Err(SpawnError::Image(_))),
        "user space: an empty image was not refused as an image"
    );
    let image = scattered_image();
    let refusal = spawn("scattered", &image);
    assert!(
        matches!(refusal, Err(SpawnError::Memory(_))),
        "user space: an image that needs too many page tables was not refused for memory: {refusal:?}"
    );
    assert!(
        free_frames() == frames_before && counters().started == started,
        "user space: a refused image left {} frames and {} processes behind",
        frames_before - free_frames(),
        counters().started - started
    );
    assert!(
        mmu::lower_half_is_idle(),
        "user space: the lower half is not idle after a refused image"
    );
    klog!(
        Ok,
        out,
        "user space: 2 images refused, one that is not an ELF and one that needs more page tables than a program may have, and nothing was left behind"
    );
}

pub fn selftest(mut out: impl Write) {
    assert!(
        !arch::timer::is_running(),
        "user space: the timer runs where the ordered phases need the tick stopped"
    );
    init();
    assert!(
        mmu::lower_half_is_idle(),
        "user space: the lower half is not idle before the first program"
    );
    klog!(
        Ok,
        out,
        "user space: EL0 locked down (FP, SIMD, counters and wfi trap, stack alignment checked), lower half of 48 bits, idle at the empty root"
    );
    let frames_before = free_frames();
    let ticks = interrupts::ticks();

    run(HELLO);
    let (a, b) = (start(SPACE_A), start(SPACE_B));
    wait_until("the two programs", || finished(a) && finished(b));
    run(REFUSED);
    run(WRITE_SPAN);
    run(SANITISED);
    run(DIRTY);
    run(FRESH);
    let before = counters();
    for killer in KILLERS {
        run(killer);
    }
    run(HELLO);
    let after = counters();
    assert!(
        after.killed - before.killed == KILLERS.len() as u64,
        "user space: {} of {} illegal programs were killed",
        after.killed - before.killed,
        KILLERS.len()
    );
    assert!(
        interrupts::ticks() == ticks,
        "user space: a tick arrived while the ordered phases ran with the tick stopped"
    );
    klog!(
        Ok,
        out,
        "user space: {} illegal programs killed one by one, each reported, the kernel and the next program went on",
        KILLERS.len()
    );

    refused_images(&mut out);

    // Under the tick: a program that never calls the kernel, and one that checks
    // its registers across the calls it makes and the ticks that arrive.
    interrupts::resume();
    let spinner = start(SPINNER);
    let context = start(CONTEXT);
    let started = counters().preempted_at_el0;
    wait_until(
        "the tick taking the program that never calls the kernel off the core",
        || preemptions_of(spinner) >= PREEMPTIONS_WANTED,
    );
    poke(spinner, SPINNER_RELEASE, 1);
    wait_until("the program that waits for the kernel", || {
        finished(spinner)
    });
    // The program that checks its registers goes on until a tick has taken it off
    // the core in the middle of its loop, as often as the test wants.
    wait_until(
        "the tick taking the program that checks its registers off the core",
        || preemptions_of(context) >= PREEMPTIONS_WANTED,
    );
    poke(context, CONTEXT_RELEASE, 1);
    wait_until("the program that checks its registers", || {
        finished(context)
    });
    interrupts::stop();
    // Both are gone: a program that starts now has none of their `TPIDR_EL0`.
    run(TPIDR_CLEAN);
    let preempted = counters().preempted_at_el0 - started;
    klog!(
        Ok,
        out,
        "user space: {preempted} preemptions of a program at EL0 by the tick, registers intact across them"
    );

    let totals = counters();
    assert!(
        totals.started == totals.exited + totals.killed,
        "user space: {} programs started, {} exited, {} killed",
        totals.started,
        totals.exited,
        totals.killed
    );
    assert!(
        free_frames() == frames_before,
        "user space: {} frames free before the programs, {} after",
        frames_before,
        free_frames()
    );
    assert!(
        mmu::lower_half_is_idle(),
        "user space: the lower half is not idle after the last program"
    );
    klog!(
        Ok,
        out,
        "user space: {} programs started, {} exited, {} killed, every frame came back ({} frames of {PAGE_SIZE} bytes), lower half idle",
        totals.started,
        totals.exited,
        totals.killed,
        frames_before
    );
}
