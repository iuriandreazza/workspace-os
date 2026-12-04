//! The other of two programs linked at the same addresses, each holding its own value
//! in the same variable (ADR 0039). It stores its value, lets the other one run
//! and stores its own, and prints what it reads: if the two shared an address
//! space it would read the other's.

#![no_std]
#![no_main]

use core::ptr::{addr_of_mut, read_volatile, write_volatile};

use user_programs::{exit, write, write_number, yield_now};

const MINE: i64 = 0xbbbb;
static mut CELL: i64 = 0;

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    // SAFETY: `CELL` is this program's own and nothing else in it uses it.
    unsafe { write_volatile(addr_of_mut!(CELL), MINE) };
    yield_now();
    // SAFETY: as above.
    write_number("cell reads ", unsafe { read_volatile(addr_of_mut!(CELL)) });
    write("done\n");
    exit(0)
}
