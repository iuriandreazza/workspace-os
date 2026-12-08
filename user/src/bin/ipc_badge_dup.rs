//! Calls through a copy of its capability, which keeps the badge it was granted
//! (ADR 0043). Handle 0: `SEND` and `DUP`, badge 11.

#![no_std]
#![no_main]

use user_programs::{SEND, call_endpoint, cap_dup, exit, handle};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let copy = cap_dup(handle(0), SEND) as u64;
    call_endpoint(copy, b"copied", &mut [0u8; 8], 0);
    exit(0)
}
