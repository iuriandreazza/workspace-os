//! A server that receives one call and answers it (ADR 0043). Handle 0 is the
//! endpoint, with `RECV`. It receives again before it replies, to show that a
//! server with a call pending is told it is busy.

#![no_std]
#![no_main]

use user_programs::{exit, handle, recv_message, reply_message, write_number, write_with};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    // A buffer larger than any message is accepted: its capacity counts as 256.
    let mut message = [0u8; 1024];
    let (length, badge, _) = recv_message(handle(0), &mut message);
    if length < 0 {
        write_number("error: ", length);
        exit(0)
    }
    write_with("got ", &message[..length as usize]);
    write_number("badge: ", badge as i64);
    let mut again = [0u8; 8];
    write_number(
        "recv while a call is pending: ",
        recv_message(handle(0), &mut again).0,
    );
    reply_message(b"pong", 0);
    exit(0)
}
