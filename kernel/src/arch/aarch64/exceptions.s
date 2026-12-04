// Exception vector table for EL1.
//
// A synchronous exception or an IRQ taken from the kernel itself (current EL,
// SP_ELx) saves the whole processor context, calls the Rust handler and
// returns to the code whose context is in the frame then: the interrupted
// thread, or another one the scheduler put there (ADR 0037). The synchronous exception and the IRQ from
// EL0 have entries of their own (ADR 0039); every other entry (FIQ and SError from
// EL0, the AArch32 ones) is not handled and ends in a kernel panic that names the entry.
//
// Both run on their own stack (ADR 0026), never on the one they interrupted,
// so an overflow of the boot stack is reported and writes nothing below the
// guard page. The interrupted SP is saved in the frame. An IRQ cannot arrive
// while a handler runs: the exception masks IRQs and no handler unmasks them,
// so the one exception stack is enough (ADR 0035).

// Layout of `TrapFrame` in exceptions.rs, checked there with const asserts.
.equ FRAME_SIZE, 304
.equ FRAME_SP_EL0, 248
.equ FRAME_ELR, 256
.equ FRAME_SPSR, 264
.equ FRAME_ESR, 272
.equ FRAME_FAR, 280
.equ FRAME_SP, 288
// Size of .exception_stack in link.ld.
.equ EXCEPTION_STACK_SIZE, 0x4000

.macro unhandled index
    mov  x0, #\index
    b    unhandled_exception_entry
    .balign 0x80
.endm

.section .text
.balign 0x800
.global exception_vectors
exception_vectors:
    // Current EL with SP_EL0: the kernel does not run on SP_EL0.
    unhandled 0
    unhandled 1
    unhandled 2
    unhandled 3
    // Current EL with SP_ELx.
    b    sync_exception_entry
    .balign 0x80
    b    irq_exception_entry
    .balign 0x80
    unhandled 6
    unhandled 7
    // Lower EL, AArch64: a program in user space (ADR 0039).
    b    user_sync_exception_entry
    .balign 0x80
    b    user_irq_exception_entry
    .balign 0x80
    unhandled 10
    unhandled 11
    // Lower EL, AArch32: never supported.
    unhandled 12
    unhandled 13
    unhandled 14
    unhandled 15

.macro exception_entry name, handler
\name:
    // There is no stack to save a register on yet. x0 is parked in TPIDR_EL1,
    // which nothing else uses, and exchanged with SP by three instructions
    // that need no third register: afterwards SP is the top of the exception
    // stack and x0 the interrupted SP.
    msr  tpidr_el1, x0
    adrp x0, __exception_stack_top
    add  x0, x0, :lo12:__exception_stack_top
    add  sp, sp, x0
    sub  x0, sp, x0
    sub  sp, sp, x0
    // An exception taken on the exception stack itself (the handler or the
    // report faulted) must not reuse it: the interrupted SP is within one
    // stack size below the top, or in the guard page below that (the handler
    // overflowed it). SP exactly at the bottom of the guard page is the empty
    // boot stack, not an overflow.
    sub  x0, sp, x0
    cmp  x0, #(EXCEPTION_STACK_SIZE + 0x1000)
    b.lo nested_exception_entry
    sub  x0, sp, x0
    sub  sp, sp, #FRAME_SIZE
    str  x0, [sp, #FRAME_SP]
    mrs  x0, tpidr_el1
    exception_context \handler
.endm

// The entry from EL0 (ADR 0039). SP_EL1 is whatever the last return to EL0 left
// in it, which is the top of the exception stack: the nested-exception test
// above would read that as a nested exception, and there is nothing to test, an
// entry from EL0 cannot be nested. The frame's SP slot holds the top, so the
// return to EL0 leaves SP_EL1 where the next entry expects it.
.macro user_exception_entry name, handler
\name:
    msr  tpidr_el1, x0
    adrp x0, __exception_stack_top
    add  x0, x0, :lo12:__exception_stack_top
    mov  sp, x0
    sub  sp, sp, #FRAME_SIZE
    str  x0, [sp, #FRAME_SP]
    mrs  x0, tpidr_el1
    exception_context \handler
.endm

// Saves the context into the frame at SP, calls `handler` with it, and returns
// into whatever the frame holds then.
.macro exception_context handler
    stp  x0, x1, [sp, #0]
    stp  x2, x3, [sp, #16]
    stp  x4, x5, [sp, #32]
    stp  x6, x7, [sp, #48]
    stp  x8, x9, [sp, #64]
    stp  x10, x11, [sp, #80]
    stp  x12, x13, [sp, #96]
    stp  x14, x15, [sp, #112]
    stp  x16, x17, [sp, #128]
    stp  x18, x19, [sp, #144]
    stp  x20, x21, [sp, #160]
    stp  x22, x23, [sp, #176]
    stp  x24, x25, [sp, #192]
    stp  x26, x27, [sp, #208]
    stp  x28, x29, [sp, #224]
    str  x30, [sp, #240]
    mrs  x0, sp_el0
    mrs  x1, elr_el1
    stp  x0, x1, [sp, #FRAME_SP_EL0]
    mrs  x0, spsr_el1
    mrs  x1, esr_el1
    stp  x0, x1, [sp, #FRAME_SPSR]
    mrs  x0, far_el1
    str  x0, [sp, #FRAME_FAR]

    // Scrub everything the frame holds, so that the restore below is the only
    // source of the interrupted values and a missing restore cannot go unseen.
    mov  x0, sp
.irp n, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29
    mov  x\n, xzr
.endr
    msr  sp_el0, xzr
    msr  spsr_el1, xzr
    msr  elr_el1, xzr
    bl   \handler

    // ELR and SPSR first: they need scratch registers that are reloaded after.
    ldp  x0, x1, [sp, #FRAME_SP_EL0]
    msr  sp_el0, x0
    msr  elr_el1, x1
    ldr  x0, [sp, #FRAME_SPSR]
    msr  spsr_el1, x0
    ldp  x2, x3, [sp, #16]
    ldp  x4, x5, [sp, #32]
    ldp  x6, x7, [sp, #48]
    ldp  x8, x9, [sp, #64]
    ldp  x10, x11, [sp, #80]
    ldp  x12, x13, [sp, #96]
    ldp  x14, x15, [sp, #112]
    ldp  x16, x17, [sp, #128]
    ldp  x18, x19, [sp, #144]
    ldp  x20, x21, [sp, #160]
    ldp  x22, x23, [sp, #176]
    ldp  x24, x25, [sp, #192]
    ldp  x26, x27, [sp, #208]
    ldp  x28, x29, [sp, #224]
    ldr  x30, [sp, #240]
    // x0 and x1 are the last to come back, x0 through TPIDR_EL1, once SP is
    // the interrupted one again.
    ldr  x0, [sp, #0]
    msr  tpidr_el1, x0
    ldr  x1, [sp, #8]
    ldr  x0, [sp, #FRAME_SP]
    mov  sp, x0
    mrs  x0, tpidr_el1
    eret
.endm

exception_entry sync_exception_entry, handle_sync_exception
exception_entry irq_exception_entry, handle_irq_exception
user_exception_entry user_sync_exception_entry, handle_user_sync
user_exception_entry user_irq_exception_entry, handle_user_irq

nested_exception_entry:
    mov  x0, #16
unhandled_exception_entry:
    // The interrupted stack may be what faulted, and this path never returns,
    // so start again from the top of the exception stack. x0 holds the entry
    // index.
    adrp x4, __exception_stack_top
    add  x4, x4, :lo12:__exception_stack_top
    mov  sp, x4

    mrs  x1, esr_el1
    mrs  x2, elr_el1
    mrs  x3, far_el1
    b    unhandled_exception

// Bytes below SP that the self-tests fill with a pattern: more than a saved
// frame, so a handler that used the interrupted stack overwrites some of it.
.equ SELFTEST_BELOW_SP, 512

// Runs `trigger` (a macro whose instructions take an exception the kernel
// resumes from) with distinct values in x0 to x30, in the flags and below SP,
// then checks that every one came back, with SP and SP_EL0. Returns 0 on
// success.
.macro context_selftest name, trigger, seed=0x0123456789abcdef, spel0=0x0badc0ffee0ddf00, pattern=0x5e1f7e57c0de0000
.global \name
\name:
    stp  x18, x19, [sp, #-112]!
    stp  x20, x21, [sp, #16]
    stp  x22, x23, [sp, #32]
    stp  x24, x25, [sp, #48]
    stp  x26, x27, [sp, #64]
    stp  x28, x29, [sp, #80]
    str  x30, [sp, #96]
    mrs  x0, sp_el0
    str  x0, [sp, #104]

    // The pattern the exception stack must leave alone (ADR 0026).
    sub  x0, sp, #SELFTEST_BELOW_SP
    mov  x1, sp
    ldr  x2, =\pattern
1:
    str  x2, [x0], #8
    add  x2, x2, #1
    cmp  x0, x1
    b.lo 1b

    // N and C set, Z and V clear: no flag keeps its reset value by chance.
    movz x30, #0xa000, lsl #16
    msr  nzcv, x30
.irp n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28
    ldr  x\n, =(\seed + \n * 0x1111111)
.endr
    mov  x29, sp
    ldr  x30, =\spel0
    msr  sp_el0, x30
    add  x30, sp, #16
    \trigger

    // Branches on the flags need no scratch register, so check them first.
    b.pl \name\()_failed
    b.cc \name\()_failed
    b.eq \name\()_failed
    b.vs \name\()_failed
    add  x29, x29, #16
    cmp  x30, x29
    b.ne \name\()_failed
    sub  x29, x29, #16
    mov  x30, sp
    cmp  x30, x29
    b.ne \name\()_failed
    mrs  x30, sp_el0
    ldr  x29, =\spel0
    cmp  x30, x29
    b.ne \name\()_failed
.irp n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28
    ldr  x30, =(\seed + \n * 0x1111111)
    cmp  x\n, x30
    b.ne \name\()_failed
.endr
    sub  x0, sp, #SELFTEST_BELOW_SP
    mov  x1, sp
    ldr  x2, =\pattern
2:
    ldr  x3, [x0], #8
    cmp  x3, x2
    b.ne \name\()_failed
    add  x2, x2, #1
    cmp  x0, x1
    b.lo 2b
    mov  x0, #0
    b    \name\()_done
\name\()_failed:
    mov  x0, #1
\name\()_done:
    mov  x1, x0
    ldr  x0, [sp, #104]
    msr  sp_el0, x0
    mov  x0, x1
    ldp  x20, x21, [sp, #16]
    ldp  x22, x23, [sp, #32]
    ldp  x24, x25, [sp, #48]
    ldp  x26, x27, [sp, #64]
    ldp  x28, x29, [sp, #80]
    ldr  x30, [sp, #96]
    ldp  x18, x19, [sp], #112
    ret
.endm

// The resumable breakpoint.
.macro take_breakpoint
    brk  #0x800
.endm

// Unmasks IRQs and waits for one: the timer's tick (which the caller has seen
// arrive) is taken with the whole context live, and IRQs are masked again.
.macro take_interrupt
    msr  daifclr, #2
    wfi
    msr  daifset, #2
.endm

// Gives the processor to another thread and waits to get it back (ADR 0037).
.macro take_yield
    svc  #0x100
.endm

context_selftest exception_selftest, take_breakpoint
context_selftest interrupt_selftest, take_interrupt

// The context test again, across a switch to another thread. Each side runs it
// with values of its own, so a frame that was not saved or not restored shows as
// the other thread's values coming back. The first of each pair is run by the
// boot thread, the second by the thread it switches to, which loops on it.
context_selftest yield_selftest, take_yield
context_selftest yield_selftest_other, take_yield, seed=0x7a11c0de00000000, spel0=0x0ddba11feedface0, pattern=0x7e57ab1e0000f000
context_selftest tick_switch_selftest, take_interrupt
context_selftest tick_switch_selftest_other, take_interrupt, seed=0x7a11c0de00000000, spel0=0x0ddba11feedface0, pattern=0x7e57ab1e0000f000
