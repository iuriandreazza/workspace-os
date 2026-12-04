//! Waits for an interrupt (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to execute wfi\n");
    // SAFETY: `wfi` at EL0 must trap.
    unsafe { asm!("wfi") };
    write("SURVIVED\n");
    exit(0)
}
