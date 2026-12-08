//! The first program (ADR 0039): prints a line through a system call and exits.

#![no_std]
#![no_main]

#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    user_programs::write("hello from user space\n");
    user_programs::exit(0)
}
