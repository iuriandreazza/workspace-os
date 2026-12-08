//! Executes svc with an immediate other than zero (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to execute svc #0x100\n");
    // SAFETY: the immediates are the kernel's own; from EL0 they must end the program.
    unsafe { asm!("svc #0x100") };
    write("SURVIVED\n");
    exit(0)
}
