//! A `write` whose bytes lie in two pages (ADR 0039): the kernel copies them piece
//! by piece and the line comes out whole.

#![no_std]
#![no_main]

use user_programs::{exit, write};

const TEXT: &[u8] = b"across two pages";
const START: usize = 4096 - 6;

#[repr(C, align(4096))]
struct Pages([u8; 8192]);

static PAGES: Pages = {
    let mut bytes = [0u8; 8192];
    let mut at = 0;
    while at < TEXT.len() {
        bytes[START + at] = TEXT[at];
        at += 1;
    }
    Pages(bytes)
};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    // SAFETY: the bytes are the ASCII of `TEXT`.
    let text = unsafe { core::str::from_utf8_unchecked(&PAGES.0[START..START + TEXT.len()]) };
    write(text);
    exit(0)
}
