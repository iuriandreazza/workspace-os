//! A server that holds its endpoint and does not receive for a while, so that
//! callers queue (ADR 0043). It lets other programs run by yielding, then serves
//! one call as `ipc_server` does.

#![no_std]
#![no_main]

use user_programs::{
    exit, handle, recv_message, reply_message, write_number, write_with, yield_now,
};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    for _ in 0..2000 {
        yield_now();
    }
    let mut message = [0u8; 64];
    let (length, badge, _) = recv_message(handle(0), &mut message);
    if length < 0 {
        write_number("error: ", length);
        exit(0)
    }
    write_with("got ", &message[..length as usize]);
    write_number("badge: ", badge as i64);
    reply_message(b"pong", 0);
    exit(0)
}
