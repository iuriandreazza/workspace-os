//! Receives two calls and prints the badge and the message of each (ADR 0043).
//! Handle 0 is the endpoint, with `RECV`.

#![no_std]
#![no_main]

use user_programs::{exit, handle, recv_message, reply_message, write_number, write_with};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    for _ in 0..2 {
        let mut message = [0u8; 16];
        let (length, badge, _) = recv_message(handle(0), &mut message);
        write_number("badge: ", badge as i64);
        write_with("message: ", &message[..length.max(0) as usize]);
        reply_message(b"ok", 0);
    }
    exit(0)
}
