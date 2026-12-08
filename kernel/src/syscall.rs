//! The system calls (ADR 0039): `svc #0` from EL0, the number in `x8`, the
//! arguments in `x0`-`x5`, the result in `x0`, every other register preserved.
//! A refused call returns an error and the program goes on; only a fault ends it.

use core::fmt;

use crate::arch::{TrapFrame, mmu, pointer_to};
use crate::log::klog;
use crate::{board, process, threads};

pub const EXIT: u64 = 0;
pub const WRITE: u64 = 1;
pub const YIELD: u64 = 2;
pub const ENDPOINT_CREATE: u64 = 3;
pub const CAP_DUP: u64 = 4;
pub const CAP_MINT: u64 = 5;
pub const CAP_CLOSE: u64 = 6;
pub const CALL: u64 = 7;
pub const RECV: u64 = 8;
pub const REPLY: u64 = 9;

pub const UNKNOWN_CALL: i64 = -1;
pub const BAD_POINTER: i64 = -2;
pub const TOO_LONG: i64 = -3;

/// The most `write` takes at once: a refused length is `TOO_LONG`.
pub const MAX_WRITE: u64 = 256;

pub fn handle(frame: &mut TrapFrame) {
    let (first, second) = (frame.register(0), frame.register(1));
    let result = match frame.syscall_number() {
        EXIT => return process::exit_current(frame, first),
        WRITE => write(first, second),
        YIELD => {
            // The result is set first: the frame is the next thread's after this.
            frame.set_register(0, 0);
            return threads::yield_from(frame);
        }
        // These write their own results: some return in `x1` and `x2` too, and a
        // call that blocks returns when it wakes (ADR 0043).
        ENDPOINT_CREATE => return process::messages::endpoint_create(frame),
        CAP_DUP => return process::messages::derive(frame, false),
        CAP_MINT => return process::messages::derive(frame, true),
        CAP_CLOSE => return process::messages::close(frame),
        CALL => return process::messages::call(frame),
        RECV => return process::messages::recv(frame),
        REPLY => return process::messages::reply(frame),
        _ => UNKNOWN_CALL,
    };
    frame.set_register(0, result as u64);
}

/// The text of a program, made safe for the console: printable ASCII and tabs,
/// anything else (escape codes included) shown as `?`.
struct Printable<'a>(&'a [u8]);

impl fmt::Display for Printable<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &byte in self.0 {
            let shown = if byte == b'\t' || (0x20..0x7f).contains(&byte) {
                char::from(byte)
            } else {
                '?'
            };
            fmt::Write::write_char(f, shown)?;
        }
        Ok(())
    }
}

/// `write(pointer, length)`: the text is one console line, `name[pid]: text`.
/// Returns the length.
fn write(pointer: u64, length: u64) -> i64 {
    if length > MAX_WRITE {
        return TOO_LONG;
    }
    let (root, name, pid) = process::current();
    let mut text = [0u8; MAX_WRITE as usize];
    let mut copied = 0;
    let read = mmu::user_chunks(root, pointer, length, false, |physical, count| {
        // SAFETY: `user_chunks` found `physical..physical + count` inside one
        // user page of this process, a frame of RAM that the linear map covers
        // at `pointer_to`, and `copied + count` is at most `length`, which fits
        // `text`. Nothing else writes `text`.
        unsafe {
            core::ptr::copy_nonoverlapping(
                pointer_to(physical) as *const u8,
                text[copied..].as_mut_ptr(),
                count,
            );
        }
        copied += count;
    });
    if read.is_err() {
        return BAD_POINTER;
    }
    let text = &text[..copied];
    let text = text.strip_suffix(b"\n").unwrap_or(text);
    if length > 0 {
        let mut console = board::console();
        // One line however many newlines the text has (they print as `?`), so the
        // time with IRQs masked is bounded by the 256 bytes and not by a count of lines.
        klog!(Info, console, "{name}[{pid}]: {}", Printable(text));
    }
    length as i64
}
