//! Fills the memory it owns with a pattern and exits (ADR 0039), so that the
//! program that runs after it shows whether the frames came back zeroed.

#![no_std]
#![no_main]

use core::ptr::{addr_of_mut, write_volatile};

use user_programs::{STACK_BASE, exit, stack_pointer, write};

const PATTERN: u8 = 0xaa;
const BSS_BYTES: usize = 8192;
/// Room kept below `SP` for what this program's own calls use.
const STACK_MARGIN: u64 = 1024;

#[unsafe(no_mangle)]
pub static mut BSS: [u8; BSS_BYTES] = [0; BSS_BYTES];

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let bss = addr_of_mut!(BSS) as *mut u8;
    for at in 0..BSS_BYTES {
        // SAFETY: inside `BSS`, which this program owns.
        unsafe { write_volatile(bss.add(at), PATTERN) };
    }
    let mut at = STACK_BASE;
    while at < stack_pointer() - STACK_MARGIN {
        // SAFETY: the stack pages are mapped read and write, below the live part.
        unsafe { write_volatile(at as *mut u8, PATTERN) };
        at += 1;
    }
    write("dirtied\n");
    exit(0)
}
