//! Zeroes a block of memory by address from EL0 (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to execute dc zva\n");
    // SAFETY: a cache instruction EL0 has no right to; it must trap.
    unsafe { asm!("dc zva, x0", in("x0") 0x7fff_ffff_f000u64) };
    write("SURVIVED\n");
    exit(0)
}
