//! Mints a capability with a badge of its own and calls through it (ADR 0043).
//! Handle 0: `SEND` and `MINT`, badge 0.

#![no_std]
#![no_main]

use user_programs::{SEND, call_endpoint, cap_mint, exit, handle};

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let minted = cap_mint(handle(0), SEND, 22) as u64;
    call_endpoint(minted, b"minted", &mut [0u8; 8], 0);
    exit(0)
}
