//! Fills its capability table, then receives a message that carries a capability
//! (ADR 0043): nothing may move. Handle 0: the endpoint, `RECV` and `DUP`.

#![no_std]
#![no_main]

use user_programs::{DUPLICATE, RECEIVE, cap_dup, exit, handle, recv_message, write_number};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    while cap_dup(handle(0), RECEIVE | DUPLICATE) >= 0 {}
    write_number("table full: ", cap_dup(handle(0), RECEIVE));
    let mut message = [0u8; 16];
    write_number(
        "recv into a full table: ",
        recv_message(handle(0), &mut message).0,
    );
    exit(0)
}
