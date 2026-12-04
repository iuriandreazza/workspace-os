//! Reads the memory it owns and wants zeros (ADR 0039): the frames of a program
//! that ended are zeroed again before the next program gets them.

#![no_std]
#![no_main]

use core::ptr::{addr_of, read_volatile};

use user_programs::{STACK_BASE, exit, stack_pointer, write};

const BSS_BYTES: usize = 8192;
const STACK_MARGIN: u64 = 1024;

#[unsafe(no_mangle)]
pub static mut BSS: [u8; BSS_BYTES] = [0; BSS_BYTES];
/// A file-backed page whose file bytes stop long before its end.
#[unsafe(no_mangle)]
pub static mut SEED: [u8; 16] = [1; 16];

fn is_zero(from: u64, to: u64) -> bool {
    let mut at = from;
    while at < to {
        // SAFETY: the range is in pages this program owns and can read.
        if unsafe { read_volatile(at as *const u8) } != 0 {
            return false;
        }
        at += 1;
    }
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let bss = addr_of!(BSS) as u64;
    let seed_end = addr_of!(SEED) as u64 + 16;
    let page_end = (seed_end + 4095) & !4095;
    if is_zero(bss, bss + BSS_BYTES as u64)
        && is_zero(seed_end, page_end)
        && is_zero(STACK_BASE, stack_pointer() - STACK_MARGIN)
    {
        write("memory is zero\n");
        exit(0)
    }
    write("memory kept what an earlier program wrote\n");
    exit(1)
}
