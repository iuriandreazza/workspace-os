//! Never makes a system call (ADR 0039): it spins until the kernel changes a byte
//! of its memory, so only the tick can take the processor from it.

#![no_std]
#![no_main]

use core::ptr::{addr_of, read_volatile};

use user_programs::{exit, write};

/// The kernel writes a one here, at the address the linker gave it.
#[unsafe(no_mangle)]
pub static mut RELEASE: u8 = 0;

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    // SAFETY: `RELEASE` is this program's own; the kernel is what changes it.
    while unsafe { read_volatile(addr_of!(RELEASE)) } == 0 {
        core::hint::spin_loop();
    }
    write("released\n");
    exit(0)
}
