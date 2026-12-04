//! `TPIDR_EL0` is zero when a process starts (ADR 0039), whatever the processes
//! before it left in it.

#![no_std]
#![no_main]

use core::arch::asm;

use user_programs::{exit, write};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let value: u64;
    // SAFETY: reads a register EL0 owns; no memory is touched.
    unsafe { asm!("mrs {}, tpidr_el0", out(reg) value, options(nomem, nostack, preserves_flags)) };
    if value != 0 {
        write("thread pointer of an earlier program\n");
        exit(1)
    }
    write("thread pointer clean\n");
    exit(0)
}
