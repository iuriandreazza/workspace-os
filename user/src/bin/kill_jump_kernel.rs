//! Jumps into the kernel (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to jump into the kernel\n");
    // SAFETY: the jump must fault on the first instruction fetch.
    unsafe { asm!("br {}", in(reg) 0xffff_ff80_4020_0000u64) };
    write("SURVIVED\n");
    exit(0)
}
