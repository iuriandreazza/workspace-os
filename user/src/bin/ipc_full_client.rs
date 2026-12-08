//! Sends a capability to a server whose table is full and keeps it (ADR 0043).
//! Handle 0: the endpoint (`SEND`); 1: a spare capability (`SEND`, `TRANSFER`).

#![no_std]
#![no_main]

use user_programs::{call_endpoint, cap_close, exit, handle, write_number};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut answer = [0u8; 8];
    write_number(
        "call with a capability: ",
        call_endpoint(handle(0), b"gift", &mut answer, handle(1)).0,
    );
    // Still held: closing it works. Had it moved, the handle would be stale.
    write_number("capability still held: ", cap_close(handle(1)));
    exit(0)
}
