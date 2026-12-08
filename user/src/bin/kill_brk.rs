//! Executes brk (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to execute brk\n");
    // SAFETY: `brk` at EL0 must end the program.
    unsafe { asm!("brk #0") };
    write("SURVIVED\n");
    exit(0)
}
