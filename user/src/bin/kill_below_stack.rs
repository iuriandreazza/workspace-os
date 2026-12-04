//! Reads the page below its stack (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to read below its stack\n");
    // SAFETY: the page below the stack is never mapped; the read must fault.
    let _ = unsafe { core::ptr::read_volatile((0x80_0000_0000u64 - 8 * 4096 - 8) as *const u8) };
    write("SURVIVED\n");
    exit(0)
}
