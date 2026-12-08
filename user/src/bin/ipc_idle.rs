//! Holds a capability (handle 0) and does nothing with it until the kernel ends
//! it (ADR 0043): what the death of the last holder of a right does.

#![no_std]
#![no_main]

use user_programs::yield_now;

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    loop {
        yield_now();
    }
}
