//! Reads a register of the kernel (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to read TTBR1_EL1\n");
    // SAFETY: a privileged read; it must trap.
    unsafe { asm!("mrs x0, ttbr1_el1", out("x0") _) };
    write("SURVIVED\n");
    exit(0)
}
