//! Jumps into its own stack (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to jump into its own stack\n");
    // SAFETY: the stack is never executable; the fetch must fault.
    unsafe { asm!("mov x0, sp", "sub x0, x0, #64", "br x0") };
    write("SURVIVED\n");
    exit(0)
}
