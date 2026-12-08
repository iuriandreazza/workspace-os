//! What every program of ADR 0039 shares: the system calls and a panic that ends
//! the program.

#![no_std]

use core::arch::asm;

const EXIT: u64 = 0;
const WRITE: u64 = 1;
const YIELD: u64 = 2;

/// `svc #0` with the number in `x8` and two arguments; the result is `x0`.
pub fn call(number: u64, first: u64, second: u64) -> i64 {
    let result: i64;
    // SAFETY: a system call preserves every register except `x0`, which it
    // returns, and reads only memory the program names, which the kernel checks.
    unsafe {
        asm!(
            "svc #0",
            inlateout("x0") first as i64 => result,
            in("x1") second,
            in("x8") number,
            options(nostack)
        );
    }
    result
}

const ENDPOINT_CREATE: u64 = 3;
const CAP_DUP: u64 = 4;
const CAP_MINT: u64 = 5;
const CAP_CLOSE: u64 = 6;
const CALL: u64 = 7;
const RECV: u64 = 8;
const REPLY: u64 = 9;

/// The rights of ADR 0043.
pub const SEND: u64 = 1;
pub const RECEIVE: u64 = 2;
pub const DUPLICATE: u64 = 4;
pub const MINT: u64 = 8;
pub const TRANSFER: u64 = 16;
pub const ALL_RIGHTS: u64 = 31;

/// The handle of the capability in slot `slot` as the kernel first hands it out:
/// generation 1 (ADR 0043).
pub const fn handle(slot: u64) -> u64 {
    0x100 | slot
}

/// `svc #0` with six arguments; returns `x0`, `x1` and `x2`, which the calls of
/// ADR 0043 use for their results (a call that does not set `x1` and `x2` leaves them as given).
pub fn syscall(number: u64, arguments: [u64; 6]) -> (i64, u64, u64) {
    let (first, second, third): (i64, u64, u64);
    // SAFETY: a system call preserves every register except the results it
    // lists, which are `x0`, `x1` and `x2` here, and reads or writes only
    // memory the program names, which the kernel checks.
    unsafe {
        asm!(
            "svc #0",
            inlateout("x0") arguments[0] as i64 => first,
            inlateout("x1") arguments[1] => second,
            inlateout("x2") arguments[2] => third,
            in("x3") arguments[3],
            in("x4") arguments[4],
            in("x5") arguments[5],
            in("x8") number,
            options(nostack)
        );
    }
    (first, second, third)
}

pub fn endpoint_create() -> i64 {
    syscall(ENDPOINT_CREATE, [0; 6]).0
}

pub fn cap_dup(handle: u64, rights: u64) -> i64 {
    syscall(CAP_DUP, [handle, rights, 0, 0, 0, 0]).0
}

pub fn cap_mint(handle: u64, rights: u64, badge: u64) -> i64 {
    syscall(CAP_MINT, [handle, rights, badge, 0, 0, 0]).0
}

pub fn cap_close(handle: u64) -> i64 {
    syscall(CAP_CLOSE, [handle, 0, 0, 0, 0, 0]).0
}

/// `call` with `send` bytes and the capability `give` (0 for none); the reply goes
/// into `answer`. Returns the length (or an error) and the handle received.
pub fn call_endpoint(endpoint: u64, send: &[u8], answer: &mut [u8], give: u64) -> (i64, u64) {
    let (result, received, _) = syscall(
        CALL,
        [
            endpoint,
            send.as_ptr() as u64,
            send.len() as u64,
            answer.as_mut_ptr() as u64,
            answer.len() as u64,
            give,
        ],
    );
    (result, received)
}

/// `recv`: returns the length (or an error), the badge and the handle received.
pub fn recv_message(endpoint: u64, buffer: &mut [u8]) -> (i64, u64, u64) {
    syscall(
        RECV,
        [
            endpoint,
            buffer.as_mut_ptr() as u64,
            buffer.len() as u64,
            0,
            0,
            0,
        ],
    )
}

pub fn reply_message(message: &[u8], give: u64) -> i64 {
    syscall(
        REPLY,
        [message.as_ptr() as u64, message.len() as u64, give, 0, 0, 0],
    )
    .0
}

/// Writes `prefix` and then `body`, as one line.
pub fn write_with(prefix: &str, body: &[u8]) {
    let mut line = [0u8; 96];
    let mut at = prefix.len();
    line[..at].copy_from_slice(prefix.as_bytes());
    let count = body.len().min(line.len() - at);
    line[at..at + count].copy_from_slice(&body[..count]);
    at += count;
    call(WRITE, line.as_ptr() as u64, at as u64);
}

/// Writes `prefix`, the number and a line break.
pub fn write_unsigned(prefix: &str, value: u64) {
    write_number(prefix, value as i64);
}

/// Ends the program with `status`.
pub fn exit(status: u64) -> ! {
    call(EXIT, status, 0);
    // The kernel never returns to a program that exited.
    loop {
        core::hint::spin_loop();
    }
}

/// Writes `text`, which the kernel prints as lines tagged with the program's name.
pub fn write(text: &str) -> i64 {
    call(WRITE, text.as_ptr() as u64, text.len() as u64)
}

/// Where the stack's pages start: eight pages end at the top of the user range
/// (ADR 0039).
pub const STACK_BASE: u64 = (1 << 39) - 8 * 4096;

/// The stack pointer now.
pub fn stack_pointer() -> u64 {
    let value: u64;
    // SAFETY: reads a register; no memory is touched.
    unsafe { asm!("mov {}, sp", out(reg) value, options(nomem, nostack, preserves_flags)) };
    value
}

/// Gives the processor to another program or thread; returns when it is this
/// program's turn again.
pub fn yield_now() {
    call(YIELD, 0, 0);
}

/// Writes `prefix`, then `value` in decimal, as one line.
pub fn write_number(prefix: &str, value: i64) {
    let mut line = [0u8; 96];
    let mut at = prefix.len();
    line[..at].copy_from_slice(prefix.as_bytes());
    if value < 0 {
        line[at] = b'-';
        at += 1;
    }
    let mut magnitude = value.unsigned_abs();
    let mut digits = [0u8; 20];
    let mut count = 0;
    loop {
        digits[count] = b'0' + (magnitude % 10) as u8;
        count += 1;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    for digit in digits[..count].iter().rev() {
        line[at] = *digit;
        at += 1;
    }
    line[at] = b'\n';
    at += 1;
    call(WRITE, line.as_ptr() as u64, at as u64);
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    exit(101)
}
