//! Every way a call that takes a handle is refused (ADR 0043): each returns its
//! error and the program goes on. The kernel hands it seven capabilities to one
//! endpoint: 0 all rights, 1 all rights, 2 `RECV`, 3 `SEND`, 4 `SEND` and `RECV`,
//! 5 `SEND` and `DUP`, 6 `SEND`, `DUP` and `MINT` with badge 5.

#![no_std]
#![no_main]

use user_programs::{
    ALL_RIGHTS, DUPLICATE, MINT, RECEIVE, SEND, TRANSFER, call_endpoint, cap_close, cap_dup,
    cap_mint, endpoint_create, exit, handle, recv_message, reply_message, write, write_number,
};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut answer = [0u8; 16];
    let message = [7u8; 300];
    let mut buffer = [0u8; 8];
    let own = handle(0);
    write_number("no capability: ", call_endpoint(0, b"x", &mut answer, 0).0);
    write_number(
        "empty slot: ",
        call_endpoint(handle(20), b"x", &mut answer, 0).0,
    );
    write_number(
        "forged handle: ",
        call_endpoint(0xdead_beef_0000_0100, b"x", &mut answer, 0).0,
    );
    write_number("closed: ", cap_close(handle(1)));
    write_number(
        "stale handle: ",
        call_endpoint(handle(1), b"x", &mut answer, 0).0,
    );
    // The slot is reused with a newer generation; the old handle stays stale.
    write_number(
        "slot reused: ",
        i64::from(cap_dup(own, ALL_RIGHTS) == 0x201),
    );
    write_number(
        "stale after reuse: ",
        call_endpoint(handle(1), b"x", &mut answer, 0).0,
    );
    write_number(
        "wrong generation: ",
        call_endpoint(0x300, b"x", &mut answer, 0).0,
    );
    write_number(
        "call without SEND: ",
        call_endpoint(handle(2), b"x", &mut answer, 0).0,
    );
    write_number(
        "recv without RECV: ",
        recv_message(handle(3), &mut buffer).0,
    );
    write_number("dup without DUP: ", cap_dup(handle(4), ALL_RIGHTS));
    write_number(
        "send without TRANSFER: ",
        call_endpoint(own, b"x", &mut answer, handle(4)).0,
    );
    let narrow = cap_dup(handle(5), ALL_RIGHTS);
    write_number("dup keeps its rights: ", i64::from(narrow > 0));
    write_number(
        "dup does not add RECV: ",
        recv_message(narrow as u64, &mut buffer).0,
    );
    write_number("undefined right: ", cap_dup(own, 0x20));
    write_number("reply without a caller: ", reply_message(b"x", 0));
    write_number(
        "message too long: ",
        call_endpoint(own, &message[..257], &mut answer, 0).0,
    );
    write_number(
        "bad pointer: ",
        syscall_call(own, 0, 16, answer.as_mut_ptr() as u64, 16, 0),
    );
    write_number(
        "bad reply buffer: ",
        syscall_call(own, b"x".as_ptr() as u64, 1, 0, 16, 0),
    );
    write_number(
        "reply capacity too long: ",
        call_endpoint(own, b"x", &mut [0u8; 257], 0).0,
    );
    write_number(
        "send the capability in use: ",
        call_endpoint(own, b"x", &mut answer, own).0,
    );
    write_number(
        "mint from a badged capability: ",
        cap_mint(handle(6), ALL_RIGHTS, 9),
    );
    write_number(
        "mint from an unbadged one: ",
        i64::from(cap_mint(own, SEND, 3) > 0),
    );
    let mut created = 0;
    while endpoint_create() > 0 {
        created += 1;
    }
    write_number("endpoints created before the quota: ", created);
    write_number("endpoint quota: ", endpoint_create());
    let _ = (DUPLICATE, MINT, RECEIVE, TRANSFER);
    write("done\n");
    exit(0)
}

/// `call` with the raw values, for the pointers a slice cannot hold.
fn syscall_call(
    endpoint: u64,
    pointer: u64,
    length: u64,
    reply: u64,
    capacity: u64,
    give: u64,
) -> i64 {
    user_programs::syscall(7, [endpoint, pointer, length, reply, capacity, give]).0
}
