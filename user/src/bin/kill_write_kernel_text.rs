//! Writes to the kernel's code (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to write the kernel's code\n");
    // SAFETY: the address is the kernel's, not this program's; the write must fault.
    unsafe { core::ptr::write_volatile(0xffff_ff80_4020_0000 as *mut u8, 0) };
    write("SURVIVED\n");
    exit(0)
}
