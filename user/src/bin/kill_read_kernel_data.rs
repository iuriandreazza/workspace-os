//! Reads kernel memory (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to read kernel memory\n");
    // SAFETY: the address is the kernel's; the read must fault.
    let _ = unsafe { core::ptr::read_volatile(0xffff_ff80_4020_0000 as *const u8) };
    write("SURVIVED\n");
    exit(0)
}
