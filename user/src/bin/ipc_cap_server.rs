//! Receives a capability in a message, answers, and calls through the capability
//! (ADR 0043), then answers a second call with a capability of its own. Handle 0: the service endpoint (`RECV`).

#![no_std]
#![no_main]

use user_programs::{
    call_endpoint, endpoint_create, exit, handle, recv_message, reply_message, write_number,
    write_with,
};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut message = [0u8; 16];
    let (_, _, received) = recv_message(handle(0), &mut message);
    write_number("received a capability: ", i64::from(received != 0));
    reply_message(b"ok", 0);
    let mut answer = [0u8; 16];
    let (length, _) = call_endpoint(received, b"via the capability", &mut answer, 0);
    write_with("acknowledged: ", &answer[..length.max(0) as usize]);
    recv_message(handle(0), &mut message);
    let created = endpoint_create();
    reply_message(b"here is one", created as u64);
    exit(0)
}
