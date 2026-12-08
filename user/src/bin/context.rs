//! Every register, the flags and `SP` keep their values across system calls and
//! across the tick (ADR 0039): it loads a pattern, yields, checks, and repeats,
//! so a tick that arrives anywhere in the loop has to give everything back. It
//! goes on until the kernel has seen the tick take it off the core.

#![no_std]
#![no_main]

use core::arch::asm;
use core::ptr::{addr_of, read_volatile};

use user_programs::{exit, write};

/// The kernel writes a one here, at the address the linker gave it, once the tick has
/// taken this program off the core as often as the test wants.
#[unsafe(no_mangle)]
pub static mut RELEASE: u8 = 0;
/// Kept in `TPIDR_EL0` all along: another program must never see it, and this one
/// must always get it back.
const THREAD_POINTER: u64 = 0xc0ff_ee00;

fn thread_pointer() -> u64 {
    let value: u64;
    // SAFETY: reads a register EL0 owns; no memory is touched.
    unsafe { asm!("mrs {}, tpidr_el0", out(reg) value, options(nomem, nostack, preserves_flags)) };
    value
}

/// Loads a pattern into x1-x7, x9-x17 and x20-x28 and the flags, yields, and counts how
/// many came back different.
fn round() -> u64 {
    let wrong: u64;
    // SAFETY: the registers are saved by the compiler through the clobber list,
    // restored by the code, and the system call preserves all but `x0`.
    unsafe {
        asm!(
            "movz x30, #0xa000, lsl #16",
            "msr nzcv, x30",
            "mov x1, #1",
            "mov x2, #2",
            "mov x3, #3",
            "mov x4, #4",
            "mov x5, #5",
            "mov x6, #6",
            "mov x7, #7",
            "mov x9, #9",
            "mov x10, #10",
            "mov x11, #11",
            "mov x12, #12",
            "mov x13, #13",
            "mov x14, #14",
            "mov x15, #15",
            "mov x16, #16",
            "mov x17, #17",
            "mov x20, #20",
            "mov x21, #21",
            "mov x22, #22",
            "mov x23, #23",
            "mov x24, #24",
            "mov x25, #25",
            "mov x26, #26",
            "mov x27, #27",
            "mov x28, #28",
            "mov x8, #2",
            "svc #0",
            "mov x0, xzr",
            "mrs x30, nzcv",
            "lsr x30, x30, #28",
            "cmp x30, #0xa",
            "cinc x0, x0, ne",
            "cmp x1, #1",
            "cinc x0, x0, ne",
            "cmp x2, #2",
            "cinc x0, x0, ne",
            "cmp x3, #3",
            "cinc x0, x0, ne",
            "cmp x4, #4",
            "cinc x0, x0, ne",
            "cmp x5, #5",
            "cinc x0, x0, ne",
            "cmp x6, #6",
            "cinc x0, x0, ne",
            "cmp x7, #7",
            "cinc x0, x0, ne",
            "cmp x9, #9",
            "cinc x0, x0, ne",
            "cmp x10, #10",
            "cinc x0, x0, ne",
            "cmp x11, #11",
            "cinc x0, x0, ne",
            "cmp x12, #12",
            "cinc x0, x0, ne",
            "cmp x13, #13",
            "cinc x0, x0, ne",
            "cmp x14, #14",
            "cinc x0, x0, ne",
            "cmp x15, #15",
            "cinc x0, x0, ne",
            "cmp x16, #16",
            "cinc x0, x0, ne",
            "cmp x17, #17",
            "cinc x0, x0, ne",
            "cmp x20, #20",
            "cinc x0, x0, ne",
            "cmp x21, #21",
            "cinc x0, x0, ne",
            "cmp x22, #22",
            "cinc x0, x0, ne",
            "cmp x23, #23",
            "cinc x0, x0, ne",
            "cmp x24, #24",
            "cinc x0, x0, ne",
            "cmp x25, #25",
            "cinc x0, x0, ne",
            "cmp x26, #26",
            "cinc x0, x0, ne",
            "cmp x27, #27",
            "cinc x0, x0, ne",
            "cmp x28, #28",
            "cinc x0, x0, ne",
            "cmp x8, #2",
            "cinc x0, x0, ne",
            out("x0") wrong,
            out("x1") _, out("x2") _, out("x3") _, out("x4") _, out("x5") _,
            out("x6") _, out("x7") _, out("x8") _, out("x9") _, out("x10") _,
            out("x11") _, out("x12") _, out("x13") _, out("x14") _, out("x15") _,
            out("x16") _, out("x17") _, out("x20") _, out("x21") _,
            out("x22") _, out("x23") _, out("x24") _, out("x25") _, out("x26") _,
            out("x27") _, out("x28") _, out("x30") _,
            options(nostack)
        );
    }
    wrong
}

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut wrong = 0;
    // SAFETY: `TPIDR_EL0` is the program's own register; no memory is touched.
    unsafe {
        asm!("msr tpidr_el0, {}", in(reg) THREAD_POINTER, options(nomem, nostack, preserves_flags))
    };
    // SAFETY: `RELEASE` is this program's own; the kernel is what changes it.
    while unsafe { read_volatile(addr_of!(RELEASE)) } == 0 {
        wrong += round();
        wrong += u64::from(thread_pointer() != THREAD_POINTER);
    }
    if wrong == 0 {
        write("context intact\n");
        exit(0)
    }
    write("context CHANGED\n");
    exit(1)
}
