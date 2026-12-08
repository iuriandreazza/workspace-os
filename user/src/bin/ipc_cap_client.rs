//! Sends a capability in a call and then shows it is no longer its own (ADR 0043).
//! Handle 0: the service (`SEND`); 1: the other endpoint (`SEND`, `TRANSFER`);
//! 2: the same endpoint with `RECV`, where the server's call arrives.

#![no_std]
#![no_main]

use user_programs::{
    call_endpoint, exit, handle, recv_message, reply_message, write_number, write_with,
};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut answer = [0u8; 16];
    let (result, _) = call_endpoint(handle(0), b"here", &mut answer, handle(1));
    write_number("call with a capability: ", i64::from(result >= 0));
    write_number(
        "the moved handle is gone: ",
        call_endpoint(handle(1), b"x", &mut answer, 0).0,
    );
    let mut message = [0u8; 32];
    let (length, _, _) = recv_message(handle(2), &mut message);
    write_with(
        "through the moved capability: ",
        &message[..length.max(0) as usize],
    );
    reply_message(b"ack", 0);
    let (_, received) = call_endpoint(handle(0), b"again", &mut answer, 0);
    write_number("capability in a reply: ", i64::from(received != 0));
    exit(0)
}
