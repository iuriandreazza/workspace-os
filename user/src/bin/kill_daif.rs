//! Masks interrupts from EL0 (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to change DAIF\n");
    // SAFETY: a write the kernel keeps for itself; it must trap.
    unsafe { asm!("msr daifset, #2") };
    write("SURVIVED\n");
    exit(0)
}
