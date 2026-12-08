//! A server that receives a call and answers it only after a while (ADR 0043),
//! long enough for the kernel to end the caller or the server itself.

#![no_std]
#![no_main]

use user_programs::{
    exit, handle, recv_message, reply_message, write_number, write_with, yield_now,
};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut message = [0u8; 64];
    let (length, _, _) = recv_message(handle(0), &mut message);
    if length < 0 {
        write_number("error: ", length);
        exit(0)
    }
    write_with("got ", &message[..length as usize]);
    for _ in 0..2000 {
        yield_now();
    }
    write_number("reply after the caller died: ", reply_message(b"late", 0));
    exit(0)
}
