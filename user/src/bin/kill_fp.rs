//! Uses a floating point register (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to use a floating point register\n");
    // SAFETY: floating point traps for every program; the encoding is `fmov d0, xzr`.
    unsafe { asm!(".inst 0x9e6703e0", out("x0") _) };
    write("SURVIVED\n");
    exit(0)
}
