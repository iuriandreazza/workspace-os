//! Does cache maintenance from EL0 (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to clean a cache line\n");
    // SAFETY: maintenance by address on this program's own stack, trapped; it must trap.
    unsafe { asm!("dc civac, x0", in("x0") 0x7fff_ffff_f000u64) };
    write("SURVIVED\n");
    exit(0)
}
