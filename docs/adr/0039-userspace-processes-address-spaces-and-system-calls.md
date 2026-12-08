---
title: "ADR 0039: Userspace: processes with their own lower half, a system call ABI, and a fault from EL0 that kills only the process"
type: adr
status: accepted
created: 2026-11-30
updated: 2026-11-30
tags: [kernel, userspace, el0, mmu, syscall, scheduler, safety]
---

# ADR 0039: Userspace: processes with their own lower half, a system call ABI, and a fault from EL0 that kills only the process

> **Amended by [ADR 0043](0043-ipc-endpoints-and-capabilities.md):** blocking exists from K9, system calls 3 to 9 are added, and `process::kill` is kernel-only.

## Context

K8 runs the first code below EL1. The criterion is two sentences: a user
program prints through a system call; an illegal access kills only that
program. Everything the kernel has built so far was shaped with this item in
mind, and this ADR only adds what is missing. What the code and the accepted
ADRs already fix (read, not assumed):

- **The upper half is the kernel's and stays so** (ADR 0019, 0033). Every
  descriptor in it has `AP[1]` clear and `UXN` set, so nothing in it is
  reachable from EL0, and `kernelvm::Leaf` already reports `user_accessible` and
  `user_executable` for the audit. The linear map holds all RAM, so the kernel
  can reach any frame by `arch::pointer_to`.
- **The lower half is empty** (ADR 0033, step 5): `TCR_EL1.EPD0` is set and
  `TTBR0_EL1` points at a zeroed root. ADR 0019 left room for K8 here ("K8 will
  add what it needs"). `kernelvm::Mapper` already builds a 48-bit, four-level
  table in any root, from frames the caller supplies; `kernelvm::translate`
  walks one in software.
- **`SCTLR_EL1.WXN` is set** (ADR 0019): it applies to the EL1&0 regime, so a
  writable user page is never executable either, whatever its descriptor says.
- **Exception entry** (ADR 0026, 0037, `exceptions.s`) saves a `TrapFrame` on a
  single exception stack, never on the interrupted stack, and restores whatever
  the frame holds. Its first lines tell a nested exception apart by the
  interrupted `SP`. That test cannot be used for an entry from EL0: `SP_EL1` is
  whatever the kernel left in it, which is the exception stack's own top, and
  the test would read it as nested. The vector table's lower-EL entries
  (indexes 8 to 11) are `unhandled` today.
- **Kernel threads** (ADR 0037): `svc #0x100` yields and `svc #0x101` exits,
  taken at the current EL (vector 4); `svc #0` stays unhandled at EL1 for
  `selftest-unhandled-class`. ADR 0037 already says an SVC from EL0 arrives on
  another vector. Every switch is a copy of a 304-byte `TrapFrame`; a thread
  has a slot in a static table of 64 and a kernel stack slot in a window of its
  own. IRQs are unmasked in a thread; exception entry masks them.
- **ADR 0037 left three things to this ADR**: what is cleared in memory a user
  program could read; per-process FP/SIMD state; and killing only the
  faulting program ("a panic is a kernel panic ... killing only the faulting
  program is K8's criterion, for user programs").
- **Nothing sets `CPACR_EL1`, `CNTKCTL_EL1` or the EL0 bits of `SCTLR_EL1`**
  (`rg CPACR` finds nothing; `boot.s` writes only the RES1 bits and `WXN` into
  `SCTLR_EL1`). After a drop from EL2 or EL3 their values are unknown; on the
  firmware path they are whatever the firmware left. Whether EL0 may read the
  counter, run cache maintenance, execute `wfi` or use FP depends on them, so
  K8 cannot rely on defaults.
- `bootinfo::elf` already parses ELF64 AArch64 executables for the bootloader
  (bounds-checked segments, entry inside a segment). It does not read segment
  flags and is not specific to kernels.
- ADR 0007: the kernel never learns what a user is. ADR 0002: the kernel holds
  mechanism; policy is outside. ADR 0005: new dependencies must be GPL-2.0
  compatible (this ADR adds none).
- Single core, soft-float kernel, tick of 10 ms, no blocking primitive until K9.

## Decision

### A process is an address space and one thread

A **process** is a `TTBR0` root (its own lower half) plus the frames that back
it, a name (for reports) and exactly **one thread of the ADR 0037 scheduler**.
The scheduler, the `Policy` trait, the ready set, the tick and the table of 64
threads do not change: a user thread is an ordinary entry of the thread table
whose saved frame happens to be an EL0 frame. `sched/` is not touched. Several
threads in one process, and processes that block, are K9 and later.

- The process table is a static array in the kernel (`kernel/src/process.rs`),
  indexed by thread-table index, so it needs no allocation and the handler can
  use it. A `Pid` is the `ThreadId` of its thread, generation included: a stale
  id never names a newer process.
- A user thread **does not use its kernel stack slot**: it never runs at EL1
  except inside an exception, which runs on the exception stack and keeps its
  state in the frame. The slot is unused (it may hold the mapped stack of an earlier kernel
  thread), a cost of the shared table that is accepted for K8 (62 processes at most: the scheduler hands out thread indexes 1 to 62).
- The kernel does not know users (ADR 0007): a process has no uid. K9's
  capabilities are what a process will hold.

### Address-space layout

| Half | Holds | Per process? |
|---|---|---|
| Upper (`TTBR1_EL1`) | the kernel, unchanged (ADR 0019, 0033, 0037) | no: one root for everyone, global entries, no EL0 access |
| Lower (`TTBR0_EL1`) | the program's segments, its stack | yes |

- **The lower half is 48 bits** (`T0SZ = 16`), the same shape as the upper one,
  so `kernelvm::Mapper` and `translate` build and read it unchanged. The user
  range a program may use is smaller and fixed: `USER_BASE = 0x1_0000` (the
  first 64 KiB never map, so a null or small pointer faults) up to
  `USER_END = 1 << 39` (512 GiB). The loader refuses a segment outside it.
- **The stack**: 8 pages (32 KiB) ending at `USER_END`, read and write, never
  executable, the page below it unmapped (guard). `SP_EL0` starts at `USER_END`.
  There is no heap, `brk` or `mmap` in K8.
- **Permissions** of a user page: text `AP[1]=1`, read only, `UXN` clear, `PXN`
  set; read-only data `AP[1]=1`, read only, `UXN` and `PXN` set; data, `.bss`
  and stack `AP[1]=1`, read and write, `UXN` and `PXN` set. `PXN` is set on all of
  them: the kernel never executes user memory. A segment that asks for write and
  execute is refused by the loader (W^X holds for users, and `WXN` says it
  again). Entries are `nG`, Normal, inner shareable, access flag set.
- **No ASID in K8.** `TCR_EL1.A1` is left as boot wrote it (0; the mask does not touch it, and no flush depends on it) and the ASID in `TTBR0_EL1` is always 0;
  every change of `TTBR0_EL1` is followed by `tlbi vmalle1`, `dsb ish`, `isb`.
  Correct by construction (nothing stale can survive a switch), costs a full
  TLB flush per process switch, and keeps a missing-`tlbi` bug out of reach of
  QEMU TCG, which does not model the TLB (ADR 0019, 0033). User pages are `nG`
  already, so ASIDs can be added later as a local change with their own ADR
  once a trace shows the flush costing something. The instruction cache is
  invalidated on a switch where `CTR_EL0.L1Ip` says it is VIVT and tagged with
  the ASID (all of them ASID 0 here); the other kinds cannot answer one
  process's fetch with another's line.
- **`T0SZ` is written with `EPD0` set**, before the first process starts, never
  with walks on (ADR 0033's reason for writing `T1SZ` in `boot.s`: the walker
  must never read a table of one shape with the size of the other). `TCR_EL1.TBI0`
  is clear (no tagged user pointers) and `TCR_EL1.AS` is clear.
- **When no process runs**, `TTBR0_EL1` points at the empty root of ADR 0033
  and `EPD0` is clear, so no lower address translates: the kernel threads see an
  empty lower half exactly as before. A process switch is:
  next thread's frame copied in, `TTBR0_EL1` set to the next thread's process
  root (or the empty root for a kernel thread), TLB flush, `eret`. It is part of
  the switch in the kernel's `threads` glue (`threads::apply` calls
  `process::activate`, which calls `mmu::switch_lower_half`); `ReadySet` and
  `Policy` do not see it, and `threads` and `process` know each other.
  This **amends ADR 0033's "no virtual address below the upper half translates"**:
  it holds while a kernel thread runs, not while a process does, and
  `mmu::verify`'s lower-half checks (EPD0 set, probes that fault) stay as they
  are and run once at boot, before the first process starts (`process::init`
  clears `EPD0`, so `verify` must not run again); once the boot test has ended every process,
  `lower_half_is_idle` checks the idle state again (empty root, every entry
  zero, the shape of the user half), without translation probes.
  The audit gains the check that no leaf of the upper half has `AP[1]` set or
  `UXN` clear (the audit already refused a user-reachable leaf), and that every
  leaf of a process root is inside `USER_BASE..USER_END`.
- Kernel pages stay mapped while EL0 runs (one `TTBR1`). Hardware that leaks
  kernel memory to EL0 by speculation (Meltdown-class) is not defended here;
  see the limits.

### How an entry from EL0 differs from the kernel's own

Vector indexes 8 (synchronous) and 9 (IRQ) of the lower-EL AArch64 group get
entries; 10, 11 (FIQ, SError) and 12 to 15 (AArch32: never supported) stay
`unhandled`, and the report names the index as today.

- Both use the same save and restore of the frame as the current-EL entries,
  **without the nested-exception test** (it is meaningless for an entry from
  EL0, as above). The macro is split in two: the part that arrives and the part
  that saves, calls and restores, shared. An entry from EL0 sets `SP` to the top
  of the exception stack and writes that top into the frame's `SP` slot, so
  that the `eret` back to EL0 leaves `SP_EL1` as the next entry expects it.
- **The handlers know where they came from by the vector, not by a guess**:
  `handle_user_sync(frame)` and `handle_user_irq(frame)` are different functions
  from `handle_sync_exception` and `handle_irq_exception`. The kernel's `svc
  #0x100` and `#0x101` are therefore taken only at EL1, and an EL0 `svc` with
  any immediate is never read as a yield or exit.
- `SPSR_EL1.M[4:0]` is also checked (`0` is AArch64 EL0t) when a program is
  first started (an assert in `threads::start_user`), so that its first frame is
  known to be a user frame; later switches do not re-check it, since nothing
  can alter a saved frame. The
  synthesised frame of a process has `SPSR = EL0t` with only IRQs unmasked
  (debug, SError and FIQ masked in PSTATE, as for kernel threads: ADR 0037; at
  EL0 that masks nothing, see the limits); PAN and the
  other PSTATE bits clear.
- **The IRQ from EL0** takes the tick like any other (`interrupts::handle_irq`
  is shared) and may switch frames: a spinning user program is preempted, which
  is what stops it from taking the machine.

### System call ABI

`svc #0` from EL0 is the only system call instruction.

- **Call number in `x8`, arguments in `x0`-`x5`, result in `x0`.** Every other
  register (`x1`-`x30`, `SP`, flags) is preserved across the call. Registers are
  not an ABI for FP, because there is none (below). The Linux personality (C1)
  maps Linux's own numbers onto kernel entry points in its own layer and does
  not constrain this table.
- **`svc` with an immediate other than 0 from EL0 kills the process** (reserved:
  a program that guesses at the kernel's own immediates gets nothing).
- **Result convention**: a result `>= 0` is a value; a result `< 0` is an
  error. K8's errors:

  | Value | Name | Meaning |
  |---|---|---|
  | `-1` | `UNKNOWN_CALL` | `x8` is not a call |
  | `-2` | `BAD_POINTER` | a buffer is not entirely inside the caller's user range, mapped, and user-accessible (and writable, for an output); a zero-length buffer is never checked and returns 0 |
  | `-3` | `TOO_LONG` | a length above the call's limit |

- **Calls in K8, the minimum for the criterion:**

  | `x8` | Name | Arguments | Does |
  |---|---|---|---|
  | 0 | `exit` | `x0` = status | ends the process; the kernel reports the status |
  | 1 | `write` | `x0` = pointer, `x1` = length (at most 256) | writes the bytes to the console, as one `klog!` line (IRQs masked for the whole write, ADR 0037; one trailing newline is dropped and any other prints as `?`), and returns the length it was given |
  | 2 | `yield` | none | gives the core to the next ready thread and returns 0; added while implementing, so that a program can show that its registers survive a switch it asks for (the `context` test) |

  The console line is `name[pid]: text`, one line per call (one trailing newline is dropped, any other prints as `?`), with every byte that is not printable ASCII or a tab replaced, so a program cannot forge a kernel line. The pid is the thread's index in the table of ADR 0037.

  No file descriptors: ADR 0014 says resources are path-free, and K9 gives
  processes capabilities, not integers. `write` is the console because the
  console is the only resource K8 has; it is replaced by a capability to the
  UART server in K10. No call blocks.
- **A system call that is refused returns an error and the process goes on.**
  An unknown number, a bad pointer or a length that is too long are mistakes
  that a correct program can report and handle (they are `ENOSYS` and `EFAULT`
  in other systems). **Only a fault kills** (below). A program whose syscall has
  a bad pointer and that then makes an illegal access is killed by the access.
  This is a decision, not the only reading of the criterion: it is stated in
  the pull request and the alternative is in the table below.
- Calls run with IRQs masked, as every handler does, and are bounded: no loop
  depends on user data except the copy, which is capped at 256 bytes.

### Validating a user pointer, and not trusting the user's tables to the CPU

The kernel **never dereferences a user pointer**. A buffer is read or written
as follows: each page it touches is looked up in the process's own table with
`kernelvm::translate` (a software walk, in the handler, with IRQs masked, so the
table cannot change); the leaf must exist, be `user_accessible`, readable (and
writable for an output) and inside `USER_BASE..USER_END`; then the bytes are
copied through the kernel's linear map. `ptr + len` is computed with a checked
add. Consequences:

- **A user pointer cannot fault at EL1**: there is no `ldtr` or exception-table
  fix-up to write, and an EL1 abort remains what it is today, a kernel bug that
  ends in the report.
- **No PAN dependence.** `FEAT_PAN` is not present on the CPU the gate runs
  (`cortex-a72`, ARMv8.0); where it exists the kernel will not need it. It is
  a defence in depth for later, not a mechanism the first version rests on.
- A process cannot name kernel memory through a syscall: an address in the upper
  half is outside `USER_END` and is refused before the walk.
- The walk cost (up to four loads per page of the buffer) is irrelevant at
  256 bytes.

### What happens on a fault from EL0

`handle_user_sync` reads `ESR_EL1`:

| `EC` | Meaning | Action |
|---|---|---|
| `0x15` | `svc` (AArch64) | immediate 0: a system call; any other: kill |
| any other value | data or instruction abort from EL0 (`0x24`, `0x20`), undefined or privileged instruction (`0x00`, `0x18`), `wfi`/`wfe` (`0x01`), FP/SIMD or SVE trap (`0x07`, `0x19`), `brk` (`0x3c`), SP or PC alignment (`0x26`, `0x22`), illegal state (`0x0e`), and the rest | **kill** |

**Killing** means: the thread is ended through the same path as `svc #0x101`
(`Switch` to another thread; the scheduler never sees the difference), the
kernel switches `TTBR0_EL1` away first (to the next thread's, or the empty
root), flushes the TLB, and only then tears the process down; the teardown
**walks the process's own tables** and frees every leaf frame and every table
frame through `heap::with_frames` (the process owns all of them: K8 shares
nothing between processes, so no reference count is needed); allocation-free,
so it can run in the handler (the heap's lock is never held when a handler runs,
ADR 0037). A line is printed before anything is freed, from the saved frame:

    process 3 "write-kernel-text" killed: data abort (permission, level 3) at 0xffffff8040200000, pc 0x10040, status ...

(exact text fixed in the implementation; it names the process, the reason, the
fault address and the program counter, never prints user memory), and a
counter of kills is kept in `process.rs`. The kernel, the other processes
and the other threads continue; nothing in the kernel's own state depends on
the dead process (no lock is ever held across an entry from EL0: the entry
comes from EL0, where the kernel holds nothing).

- **A fault at EL1 is still a kernel panic** (ADR 0037), including one in the
  middle of a system call: a user program cannot cause one, because user
  pointers are never dereferenced (above) and the handler's own accesses are
  to kernel memory. The two cases are told apart by the vector, not by the
  contents of `ESR`.
- A fault while handling a fault (the report itself faulting) is the nested
  case of ADR 0026, unchanged.
- **Exit**: `exit(status)` reports `process N "name" exited with status S` and
  tears down in the same way. A `Pid` stays queryable (`finished`) through the
  thread generation, so a kernel thread can wait by polling with
  `yield_now()` (there is no blocking until K9).
- No process is restarted, no signal is delivered, no core file is made.

### FP, SIMD, and the registers EL0 could use

- **FP and SIMD are off for everyone**: `CPACR_EL1` is written to `0` when user space is
  first initialised (`process::init`, on the first spawn) and read back
  (`verify_user_registers` fails the boot if not); a kernel that never spawns
  a process leaves it as the boot code found it. A user program that touches an FP register is killed (`EC 0x07`),
  which is the answer until a later ADR gives processes saved FP state and a
  lazy or eager switch; the kernel is soft-float, so there is no state to
  save today and no cost. User programs are built soft-float too.
- **`CNTKCTL_EL1` is written to `0`**: EL0 cannot read the counter or the
  timer, and cannot configure the event stream. Time for a user program is a
  system call, later.
- **`PMUSERENR_EL0` is written to `0`** where `ID_AA64DFR0_EL1.PMUVer` says
  there is a PMU, and read back by `verify`: EL0 cannot read the event or
  cycle counters.
- **`TPIDR_EL0` is part of a process's state, `TPIDRRO_EL0` is zero.** EL0
  writes `TPIDR_EL0` freely and the exception frame does not hold it, so the
  scheduler's switch saves it in the outgoing process and loads the incoming
  one's (zero for a new process and for a kernel thread). Without that it would
  be a channel between processes. The boot test has one program that keeps a
  value in it across ticks and yields, and another that fails if it ever sees
  that value.
- **Program text is cleaned to the point of unification** (`dc cvau` over each
  page the kernel writes, then `ic ialluis`) before the process runs, as the
  architecture needs where `CTR_EL0.IDC` is clear; QEMU's TCG has no caches, so
  no boot shows it.
- **A refused image leaves nothing behind**: the boot test loads an image that
  is not an ELF and one that needs more page tables than a program may have,
  and checks that no frame, no process and no thread was left.
- **`SCXTNUM_EL0` and `TPIDR2_EL0`**: where `ID_AA64PFR0_EL1.CSV2` is 2 or more (or 1 with `CSV2_frac` 2),
  `SCTLR_EL1.TSCXT` is set so that EL0 traps on `SCXTNUM_EL0`; where
  `ID_AA64PFR1_EL1.SME` is not 0, `EnTP2` is cleared so that EL0 traps on
  `TPIDR2_EL0`. No process state holds either, so neither may be reachable.
  `verify` asserts both.
- **The pointer authentication enables, `EnRCTX` and the EL0 tag checks** of
  `SCTLR_EL1` are cleared too, so no key or tag shared by every process is in
  use.
- **`SCTLR_EL1`** gets the EL0-related bits set explicitly: `SA0` set (stack
  alignment checked at EL0), `E0E` clear (little endian), and `UCT`, `UCI`,
  `DZE`, `UMA`, `nTWI`, `nTWE` clear (reading `CTR_EL0`, cache maintenance,
  `dc zva`, DAIF access, `wfi` and `wfe` all trap and kill). `verify` asserts each.
  These were never set before, so the defaults the kernel would have inherited
  after a drop from EL2 or EL3 are unknown, and the firmware path's are the
  firmware's (ADR 0026's reasoning for `TCR2_EL1`).
- **`MDSCR_EL1.TDCC` is set**, so EL0 traps on `DBGDTR_EL0` and the other
  registers of the debug communications channel; `verify` asserts it.
- **Nothing else is EL0-visible** that the kernel knows of: debug exceptions
  are masked in the synthesised frame (see the limits for what PSTATE does not
  mask at EL0). `AMUSERENR_EL0`, `POR_EL0` (FEAT_S1POE), `GCSPR_EL0` (FEAT_GCS) and the
  `SCTLR_EL1` bits of FEAT_LS64 are not handled: no CPU the gate or the
  project's boards use has them (QEMU's `-cpu max` has some, which the gate boots
  without a program using them). A kernel that meets one saves it per process or
  traps it before it runs programs there.

### Memory a user program can read

- **Every frame given to a process is zeroed when it is allocated for it** (a
  segment's tail and `.bss` and the stack are the zeroed part of a page; the
  file bytes are copied over the zeros). A frame freed by a process is not
  zeroed on free: it is zeroed on the next allocation, whoever gets it, so no
  user can read what a kernel structure or another process left in a frame.
  This answers ADR 0037's open question: the kernel stacks are never mapped
  into a process, so their stale contents are not reachable.
- The kernel's per-thread stack slot of a user thread is unused (above).
- Page tables of a process are frames of the kernel's allocator reached through
  the linear map; they are never user-accessible.

### How the first program is built and reaches memory

- **Format: an ELF64 AArch64 executable, `ET_EXEC`, statically linked.** It is
  the format of the first Linux program C1 must load, and it is the one
  `bootinfo::elf` already reads. That module is **generalised, not copied**: it
  gains the `p_flags` of each segment (read, write, execute) and the checks a
  user image needs (inside `USER_BASE..USER_END`, no write+execute segment, the
  entry inside an executable segment). The kernel's loader of segments and
  the host tests are in that module's crate, and the kernel only maps what it
  returns. It stays free of `unsafe` and of architecture code.
- **Programs are `no_std` Rust crates under `user/`**, one per program, each
  with its own linker script placing the image at `USER_BASE` rounded to 2 MiB
  and its own `_start`, built for the same `aarch64-unknown-none-softfloat`
  target. The kernel's `build.rs` builds them (a nested `cargo` with its own
  target directory, so it does not deadlock on the build lock and does not
  inherit the kernel's `-T` link argument) and the kernel includes the ELF files
  with `include_bytes!` in `.rodata`. `cargo run` therefore keeps booting a
  working system, and `scripts/check.sh` needs no extra step. If nested
  `cargo` proves too fragile in CI, `check.sh` builds `user/` first and
  `build.rs` only reads the result: the same layout, a different driver, not
  a new decision.
- **Embedded, not loaded by the bootloader.** The first programs are part of
  the kernel image, so the existing boots (direct, UEFI, every entry level) all
  have them with no change to the boot protocol (ADR 0013) or to the
  bootloader. Programs that come from disk need a filesystem server (K10 and
  later) or the initrd handling of ADR 0025, which are other items; the
  kernel's `process::spawn(name, image)` takes any ELF in memory, so that day
  only the source changes.
- The first program, `user/hello`, writes `hello from user space` and exits 0.
  `user/` also holds the programs of the gate (below): each does one thing,
  in assembly inside Rust (`core::arch::asm!`) where the thing is a single
  instruction.

### Where the code lives

- `bootinfo::elf`: segment flags and the user-image checks (host-tested).
- `kernelvm`: the user permissions next to `Permissions`, `USER_BASE`,
  `USER_END`, the stack constants, the release walk of a root, and the
  translation and chunking that validate a buffer against a table, all
  host-tested with the same fake table memory the crate's tests already use.
- `kernel/src/arch/aarch64/`: the two entry variants in `exceptions.s`,
  `handle_user_sync` and `handle_user_irq` in
  `exceptions.rs`, `T0SZ` and the lower half (`UserBuilder`, `release_user_space`,
  `for_each_user_chunk`) in `mmu.rs`, `CPACR_EL1`, `CNTKCTL_EL1` and the
  `SCTLR_EL1` EL0 bits in `mod.rs` (`init_user_registers`, checked by
  `verify_user_registers`).
- `kernel/src/process.rs` and `kernel/src/syscall.rs`: the process table, spawn,
  teardown, the call table; `kernel/src/process/selftest.rs`: the boot test.
- `user/*`: the programs.

### The gate

The boot test runs in **every boot that reaches the end** (direct, UEFI, EL1,
EL2, EL3, GICv2, GICv3, one core and four), after the scheduler's test, with
output the smoke test compares line by line. None of the order depends on time:
programs run to completion one after another from a kernel thread that polls
`finished` with `yield_now()`, with the tick stopped, except the preemption
phase, whose order the kernel fixes by releasing the programs with a byte in
their memory, as ADR 0037's baton does.

1. **`hello`** prints its line through `write` and exits 0; the kernel reports
   `exited with status 0`.
2. **Two address spaces**: two programs (`space_a` and `space_b`), linked at
   the same address, each store a distinct byte pattern at the same virtual
   address, `write` it back after the other has run (forced by order), and print
   what they read: each reads its own. A mutant that shares one table, or that
   forgets to switch `TTBR0_EL1`, fails.
3. **One killer per illegal act**, each a separate process, each ending in a
   report line, and the run ends with a normal program that prints, so the kernel is seen
   to go on: a write to kernel text (an upper-half address), a read of the first byte of the
   kernel image, a read through the linear map of a frame, a jump to a kernel
   address, a null read, a read just below the stack (the guard), a write to its
   own text, a jump into its own stack or data (W^X), a privileged instruction
   (`mrs` of an EL1 register), `wfi`, an FP instruction, a
   misaligned `PC` (see the limits for `SP`), `brk`, an `svc` with a non-zero immediate, `msr daifset`, a read of the counter, a read of `CTR_EL0`, `dc civac`, `dc zva`, a read of the PMU's cycle counter and the debug communications channel (each trapped by an EL0 bit of `SCTLR_EL1`, `CNTKCTL_EL1`, `PMUSERENR_EL0` or `MDSCR_EL1`). The report gives
   the exception class and syndrome of each.
3b. **Frames come back zeroed and the console cannot be forged**: a program
   fills its `.bss` and its stack with a pattern and exits, and the next program
   reads its own `.bss`, the tail of a file-backed page and its stack and finds
   zeros; a program writes a text with an embedded newline, an escape byte and
   `0x7f`, which print as `?`, and exactly 256 bytes, which are accepted.
4. **Syscalls that are refused do not kill**: an unknown number returns `-1`; a
   `write` with a bad pointer (null, kernel address, a range that wraps, a
   range that ends in an unmapped page) returns `-2`; a length of 257 returns `-3`;
   the program prints each result itself and exits.
5. **Preemption of EL0**: with the tick running (`interrupts::resume`), one
   process spins until the kernel changes a byte of its own memory, so only the
   tick can take the core from it: the kernel waits for at least two tick-driven
   switches from EL0, releases it, and it ends. A second process checks its
   registers (item 6) and goes on until the tick has taken it off the core
   twice too, and is then released. The programs end in that order.
6. **The frame across EL0**: a user program that fills `x1`-`x7`, `x9`-`x17`,
   `x20`-`x28`, the flags and `TPIDR_EL0` with a pattern (the compiler keeps `x0`,
   `x8`, `x18`, `x19` and `x29` for itself), takes a syscall and the ticks, and
   checks that every one came back. `x18`, `x19`, `x29` and `SP_EL0` go through the
   same save and restore as the others, and ADR 0037's `context_selftest` covers
   them at EL1.
7. **The state after a death**: after the last killer, the frame allocator's
   count of free frames equals the count before the boot test started
   (teardown frees what spawn took, including tables), and `lower_half_is_idle`
   holds again: the empty root in `TTBR0_EL1` with no entry, the walks on, the
   shape of the user half.
8. **Host tests**: the loader (every refusal: segment outside the user range,
   write and execute, overlap, entry outside text, a file shorter than its
   segment), `kernelvm`'s user mappings and walk, the pointer check (wrap,
   boundary of a page, an unmapped page in the middle, an upper-half address,
   a read-only page as output) and the release walk (every frame returned once, none
   twice).
9. **The boot fails** if `verify_user_registers` finds `CPACR_EL1`, `CNTKCTL_EL1`,
   `MDSCR_EL1`, `PMUSERENR_EL0` or the EL0 bits of `SCTLR_EL1` other than this
   ADR says; if `lower_half_is_idle` finds the shape of the user half (`T0SZ`
   16, walks on) or the empty root wrong; if a switch leaves `TTBR0_EL1` on a
   root that is not the next thread's (asserted in `switch_lower_half`); or if
   the audit of a process's tables finds an upper-half leaf that is
   user-accessible or user-executable.

Each check is confirmed by mutation before the pull request: stop switching
`TTBR0_EL1`, set `AP[1]` on a kernel leaf, skip the pointer check, skip a
register restore on the EL0 path, drop the teardown, kill on a refused syscall,
let an `svc #0x100` from EL0 yield, remove `CPACR_EL1`, and see the gate fail.
The existing boots stay unchanged except for the lines this ADR adds.

## Consequences

- The kernel has one more mode in the frame (EL0t) and two more vector entries;
  every other mechanism of ADR 0037 is reused as it was. A process switch costs
  a full TLB flush. A syscall costs an exception entry and the save and restore of the frame (no switch, no copy).
- At most 62 processes and, being threads too, 62 in total with kernel threads.
  Each program is at most `USER_END`'s span, no heap, no growth, no sharing.
- Memory a process owns returns to the allocator when it ends, by walking its
  own tables; nothing outlives it.
- **ADR 0029 and ADR 0037 renamed**: the heap's lock (`Locked`, `Locked::with`) is
  now `Exclusive` (`kernel/src/exclusive.rs`), shared by the heap, the
  scheduler's state and the process table; what those ADRs say about it holds.
- **ADR 0019 amended**: "nothing is reachable from EL0, and K8 will add what it
  needs" is now the `user_*` builders and the per-process lower half; the kernel
  leaves stay unreachable and the audit enforces it. **ADR 0033 amended**: the
  lower half is the user half and an empty root is its idle state (not "EPD0
  set"). **ADR 0035**: the tick is taken from EL0 too, and the IRQ entry has an
  EL0 variant. **ADR 0037**: its "K8 decides that for anything a user program
  could read" and "killing only the faulting program" are answered here; its
  `svc #0x100/#0x101` stay EL1-only. `docs/roadmap.md` and `README.md` are
  updated when the item ends.
- The criterion's "illegal access" is a fault; refused syscalls return errors
  (see the table of alternatives for the other reading).
- K9 will add a blocking state and capabilities; it will need the process
  table's index to mean "a thread of this process" and not "the thread".
  That is a change of this table, not of the scheduler.
- C1 (Linux personality) gets what it needs from this item: an ELF in memory,
  a process with its own lower half, `svc #0` with numbers in `x8` and results
  in `x0`. It still needs a larger user range use, `brk`/`mmap`, and the
  Linux error numbers, which are its own layer.

## Known limits

- **One core.** The process table and the switch rely on IRQs masked in the
  handler (ADR 0037); K11 changes this with everything else.
- **TCG models neither the TLB nor caches** (ADR 0019, 0033): the `tlbi` after
  every `TTBR0_EL1` write is read against the architecture, not shown by a
  boot. Instruction-cache maintenance is needed when the kernel writes
  program text into a new page (`dc cvau`, `ic ialluis`, `dsb`, `isb` before the
  first run); on QEMU TCG a missing one does not fail, and the code carries the
  maintenance for the hardware it will meet.
- **Speculative leaks (Meltdown, Spectre classes) are not mitigated**: the
  kernel stays mapped (global) while EL0 runs, with no KPTI and no
  branch-predictor flush. The CPU the gate runs on is not vulnerable to the
  first, and the gate cannot show either. A later ADR if the system ever runs
  untrusted code on such a core.
- **Exceptions that no PSTATE bit masks at EL0.** An SError or a FIQ pending when
  the first `eret` to EL0 happens is taken from EL0 whatever `A` and `F` say, and
  reaches vector slots 10 and 11, which are unhandled: a kernel panic. Nothing
  the boot's hardware raises these; a kernel that meets such hardware gives them
  handlers (K10 and the interrupt work). The same holds for a debug exception
  from a breakpoint the firmware left armed, which kills the program instead.
- **`PMUSERENR_EL0` and `MDSCR_EL1` are written**, which assumes that
  `MDCR_EL3` (`TPM`, `TDA`) does not trap them to a monitor that has no handler:
  the EL2 path sets `MDCR_EL2`, the EL3 path does not touch `MDCR_EL3`. Not met
  on QEMU.
- **QEMU TCG does not model the `SP` alignment check** (`SCTLR_EL1.SA0`): the kernel sets it and verifies the register, but no boot can show a misaligned `SP` killing a program, so the gate's killer for alignment is a misaligned `PC`.
- **No FP/SIMD for user programs** and no per-process FP state.
- **No PAN, no UAO, no BTI, no pointer authentication** for user or kernel;
  none exists on the gate's CPU and none is assumed.
- **A user program that never issues a system call and spins is preempted only
  while the tick runs**; the tick is stopped at the end of the boot test (ADR
  0037), after which the boot's own programs have already finished.
- **Loading a process runs with IRQs masked** for the whole build (every page is
  zeroed and its cache lines maintained), bounded by the 16 tables a program may
  have, about 5000 pages. Only images embedded in the kernel are loaded, so
  nothing outside the kernel chooses the size; it is chunked before images can
  come from elsewhere.
- **A process's thread slot is unused and may hold the mapped stack of an earlier kernel thread** (above).
- **A process cannot be killed from outside** in K8 (no `kill`, no
  supervisor): only its own faults and its own exit end it. K9's capabilities
  decide who may.
- **A write to the console masks IRQs for the whole call** (up to 256 bytes,
  up to about 22 ms at 115200 baud on a real UART): the same trade as ADR 0037's
  `klog!` lines, with the same answer (K10).
- Programs come from the kernel image only.

## Alternatives considered

### The address-space identifier

| Option | For | Against |
|---|---|---|
| None; flush on every switch (chosen) | Nothing stale can survive; no ASID allocator or generation to get wrong; a bug the TCG would hide cannot exist | A full flush per switch (kernel entries too, as they are global) |
| 16-bit ASIDs from the slot index | No flush on switch | An allocator, reuse after exit needing `tlbi aside1is`, and nothing in the gate can show a missing flush |

### How a syscall reaches user memory

| Option | For | Against |
|---|---|---|
| Software walk of the process's table, copy through the linear map (chosen) | The kernel never dereferences a user pointer; no EL1 abort path to repair; no PAN needed; works on any CPU | A walk per page |
| Access through `TTBR0` with `ldtr`/`sttr` and a fault fix-up table | Fast, normal in other kernels | An exception-table mechanism, EL1 aborts that are no longer bugs (the report's meaning changes), and one more thing the review must prove sound |
| Enable PAN and use the above | Hardware enforcement | `FEAT_PAN` is absent on the CPU the gate runs |

### Refused syscalls: error or kill

| Option | For | Against |
|---|---|---|
| Return an error, only a fault kills (chosen) | A correct program can handle it; one rule for "killed" | A program that ignores the error carries on |
| Kill on a bad pointer or unknown number | Simplest report; stricter | A mistake that other systems return as an error ends the program; the Linux personality (C1) must return errors for these and would have to undo it |

If the user prefers the second reading the change is local to `syscall.rs`
and the gate's item 4; it is raised in the pull request description.

### The format and the source of the first program

| Option | For | Against |
|---|---|---|
| ELF64 embedded in the kernel image (chosen) | C1's format; the parser exists; no bootloader or protocol change; every boot has it | Programs change with the kernel build |
| A flat binary with a fixed header | Trivial loader | A second format that C1 must replace |
| Loaded by the bootloader from the ESP (ADR 0025) | The program is not part of the kernel | Changes the handoff (ADR 0013), the direct boot has no ESP, and the gate's boots would differ |

### Process and thread

| Option | For | Against |
|---|---|---|
| One thread per process, a process is an address space on a thread (chosen) | `sched` unchanged; ADR 0037 and its gate stand | K9 and a threads-in-process design must widen the table |
| A separate process scheduler | Room for process-level policy | The state exists twice (ADR 0037 rejected this for the policy's queue) |

### The width of the user half

| Option | For | Against |
|---|---|---|
| `T0SZ = 16`, 48 bits (chosen) | `Mapper` and `translate` used as they are; same shape as the upper half | The loader still limits programs to 512 GiB |
| `T0SZ = 25`, 39 bits, level 1 root | Smaller tables | `Mapper` roots at level 0; a second root shape in the crate for no use |

### Where the kernel stack of a user thread lives

| Option | For | Against |
|---|---|---|
| None: all of the thread's kernel state is the frame on the exception stack (chosen) | Reuses ADR 0026's property: nothing writes on a stack a process controls | The table slot's stack stays mapped unused |
| A kernel stack per process, switched to on entry | Handlers could block (K9) | A third stack discipline; K9 can add it when blocking exists |
