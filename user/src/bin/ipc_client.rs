//! A client that calls its endpoint (handle 0, with `SEND`) and prints the reply
//! or the error it got (ADR 0043).

#![no_std]
#![no_main]

use user_programs::{call_endpoint, exit, handle, write_number, write_with};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut answer = [0u8; 16];
    let (result, _) = call_endpoint(handle(0), b"ping", &mut answer, 0);
    if result < 0 {
        write_number("error: ", result);
    } else {
        write_with("reply ", &answer[..result as usize]);
    }
    exit(0)
}
