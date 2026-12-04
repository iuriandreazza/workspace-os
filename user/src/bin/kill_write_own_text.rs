//! Writes to its own code (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to write its own code\n");
    // SAFETY: the code is mapped read only; the write must fault.
    unsafe { core::ptr::write_volatile(_start as *const () as *mut u8, 0) };
    write("SURVIVED\n");
    exit(0)
}
