//! Waits at a gate and then calls (ADR 0043): it blocks in `recv` on the gate
//! (handle 1, `RECV`), which opens with an error when the last holder of `SEND` on
//! it ends, and then calls the service (handle 0, `SEND`).

#![no_std]
#![no_main]

use user_programs::{call_endpoint, exit, handle, recv_message, write_number, write_with};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut gate = [0u8; 8];
    write_number("gate: ", recv_message(handle(1), &mut gate).0);
    let mut answer = [0u8; 16];
    let (result, _) = call_endpoint(handle(0), b"ping", &mut answer, 0);
    if result < 0 {
        write_number("error: ", result);
    } else {
        write_with("reply ", &answer[..result as usize]);
    }
    exit(0)
}
