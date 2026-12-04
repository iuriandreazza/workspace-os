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
