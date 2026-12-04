//! Reads the cycle counter of the PMU from EL0 (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to read the cycle counter\n");
    // SAFETY: a read of a counter EL0 has no right to; it must trap.
    unsafe { asm!("mrs x0, pmccntr_el0", out("x0") _) };
    write("SURVIVED\n");
    exit(0)
}
