//! Jumps to an address that is not a multiple of four (ADR 0039). The kernel
//! must end this program and report why; reaching the last line means it did not.
//! (A misaligned `sp` is not tested: QEMU does not model that check.)

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to jump to a misaligned address\n");
    // SAFETY: the jump must fault on the misaligned program counter.
    unsafe { asm!("adr x0, 1f", "add x0, x0, #2", "br x0", "1:", out("x0") _) };
    write("SURVIVED\n");
    exit(0)
}
