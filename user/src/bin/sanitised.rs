//! What the kernel prints for `write` cannot forge a kernel line (ADR 0039): an
//! embedded newline, an escape byte and 0x7f print as `?`, and exactly 256 bytes
//! are accepted.

#![no_std]
#![no_main]

use user_programs::{exit, write, write_number};

static LONGEST: [u8; 256] = [b'a'; 256];

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    write("x\nforged line\x1b[0m\x7f");
    // SAFETY: the bytes are ASCII.
    let longest = unsafe { core::str::from_utf8_unchecked(&LONGEST) };
    write_number("exactly 256: ", write(longest));
    exit(0)
}
