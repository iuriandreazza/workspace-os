//! Never makes a system call (ADR 0039): it spins until the kernel changes a byte
//! of its memory, so only the tick can take the processor from it.

#![no_std]
#![no_main]

use core::arch::asm;
use core::ptr::{addr_of, read_volatile};

use user_programs::{exit, write};

/// The kernel writes a one here, at the address the linker gave it.
#[unsafe(no_mangle)]
pub static mut RELEASE: u8 = 0;

fn thread_pointer() -> u64 {
    let value: u64;
    // SAFETY: reads a register EL0 owns; no memory is touched.
    unsafe { asm!("mrs {}, tpidr_el0", out(reg) value, options(nomem, nostack, preserves_flags)) };
    value
}

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    // SAFETY: `RELEASE` is this program's own; the kernel is what changes it.
    while unsafe { read_volatile(addr_of!(RELEASE)) } == 0 {
        // The program that checks its registers sets this one to a value of its
        // own: seeing it here would mean the kernel lets it cross processes.
        if thread_pointer() != 0 {
            write("thread pointer of another program\n");
            exit(1)
        }
        core::hint::spin_loop();
    }
    write("released\n");
    exit(0)
}
