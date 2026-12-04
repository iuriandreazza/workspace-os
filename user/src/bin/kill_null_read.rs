//! Reads address zero (ADR 0039). The kernel must end this program and report why; reaching
//! the last line means it did not.

#![no_std]
#![no_main]

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("about to read address zero\n");
    // SAFETY: nothing is mapped at zero; the read must fault.
    let _ = unsafe { core::ptr::read_volatile(core::ptr::null::<u8>()) };
    write("SURVIVED\n");
    exit(0)
}
