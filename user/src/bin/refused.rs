//! System calls the kernel refuses (ADR 0039): each returns an error, and the
//! program carries on to print them all and exit.

#![no_std]
#![no_main]

use user_programs::{call, exit, write, write_number};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write_number("unknown call: ", call(999, 0, 0));
    write_number("null pointer: ", call(1, 0, 16));
    write_number("kernel address: ", call(1, 0xffff_ff80_4020_0000, 16));
    write_number("linear map address: ", call(1, 0xffff_0000_4000_0000, 16));
    write_number("wrapping range: ", call(1, u64::MAX - 7, 16));
    write_number("past the user range: ", call(1, (1 << 39) - 8, 16));
    // The page below the stack is never mapped.
    write_number("unmapped page: ", call(1, (1u64 << 39) - 8 * 4096 - 8, 16));
    // The data page is the last one of the program: the page after it is not mapped.
    write_number("into an unmapped page: ", call(1, 0x203000 - 8, 16));
    write_number("too long: ", call(1, 0x200000, 257));
    write_number("nothing: ", call(1, 0, 0));
    write_number("a line: ", write("a line\n"));
    exit(0)
}
