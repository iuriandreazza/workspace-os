---
title: "Roadmap"
type: roadmap
status: active
created: 2026-11-15
updated: 2026-12-08
tags: [roadmap, planning, kernel, slm, drivers]
---

# Roadmap

Each item below is one development session: one branch, one pull request.
The decisions behind this plan are in `docs/adr/`; the rules for every session
are in `CLAUDE.md`.

## How to run a session

1. Start a session in this repository and name the item, for example:
   "Do session K1 from `docs/roadmap.md`."
2. Read `CLAUDE.md`, the ADRs the item lists, and the item itself.
3. Create a branch from `main`. If the item says "ADR first", write and agree
   the ADR before any code.
4. Implement it together with the gate addition the item names. A session is
   not done until `./scripts/check.sh` fails when the new behaviour is broken.
5. Run the local adversarial review until a round has no confirmed finding.
6. Open the pull request and record the review outcome in it. For a change
   to the kernel or the bootloader, also paste the serial output of a real
   boot (`CLAUDE.md`, "Showing that it runs"). The user merges.
7. Mark the item done here and update the notes that describe the files touched.

Status values: `done`, `in progress` (a session has taken it), `next` (ready to start), `blocked` (waiting on the items
listed), `later` (not designed yet).

## Tracks and order

| Track | What | Can start |
|---|---|---|
| K | Kernel and bootloader | the items of the current milestone, one at a time; K2e, K4e, K14 and K15 are outside it |
| B | Boot model | B3-1, B3-2 and B4 of the current milestone, in parallel with the kernel items |
| S | Intent shell with a local SLM | stopped until the current milestone closes |
| R | Research and articles | stopped until the current milestone closes |
| P | Policy plane (purpose-trained models) | P2, P3, P3b, P4 in phase 1 and P5, P6 in phase 3 of the current milestone |
| D | Drivers and packages | stopped until the current milestone closes |
| C | Compatibility with other systems | C1 in phase 2 of the current milestone; C2 onward stopped until it closes |
| H | A physical x86_64 PC as a target (ADR 0042) | stopped until the current milestone closes (ADR 0042 stays accepted) |
| T | Tooling and the gate | now, one item at a time |

K is sequential: each item builds on the previous one. S and R do not touch
kernel files, so they could run beside K, but they are stopped for now (see
"Current milestone").

## Current milestone

On 2026-12-08 the owner cut the scope: "o projeto esta em uma proporção enorme
e eu quero um micro-kernel funcional com IA no core para poder validar com
programas para provar que funciona e ocorre em todas suas funcoes (em modo de
teste e benchmark)". Earlier the same day: "vamos focar os proximos passos para
terminar o kernel depois vamos ver o restante, quero um kernel capaz de rodar
programas e tudo mais", and "precisa do boot funcionando para o kernel rodar
entao tem que terminar ele".

In short: the goal is one working microkernel with models in its core, shown
by programs that run in a test mode and in a benchmark mode. Until this
milestone closes, only sessions of items listed here are started. The
milestone has three phases, in this order, and the boot runs in parallel. Items
that touch kernel files run one at a time (one writer per set of files).

**Phase 1: the microkernel with the AI loop closed.** In this order:
K9, P2 (telemetry and the load programs in `user/`), P3, P3b, K10, P4.

**Phase 2: the complete kernel.** In this order: K9b (create processes), K12, K13, K8b, C1, and K11 last, because it
changes the exclusion that today covers the whole kernel.

**Phase 3: AI at one more kernel decision point.** P5, then P6.

**Boot, in parallel.** B3-1, B3-2 and B4 touch only the bootloader and
`bootinfo`. K4d touches kernel files, so it enters between two items of phase 1
and not beside them. K2e (the graphical menu) is outside the milestone.

**Stopped until the milestone closes:** track H (ADR 0042 stays accepted; the
sessions stop, not the decision), track S, track D, track R, C2 onward, K14 and
K15. The status of each of these items is unchanged below.

## Track K: kernel

| Item | Session | Gate addition | Status |
|---|---|---|---|
| K0 | Boot on QEMU `virt`, serial banner, parked cores, vector table that panics, check script, hooks, CI | Three boots: ELF, raw image over dirtied `.bss`, four cores | done |
| K1 | Exception handling: save and restore context, decode the syndrome, report synchronous exceptions, enter EL1 when started at EL2 or EL3. Its adversarial review also covers what reached `main` without a clean round: the vector table, the raw and four-core boots, and the git hooks | A boot that takes a deliberate breakpoint and resumes; boots at EL2 and EL3 | done |
| K2 | Device tree: keep the pointer from the boot protocol or find the blob at the start of RAM, read memory size and the UART node, stop hard-coding them in `board.rs` | Boots with two different memory sizes and prints each. `boot.s` overwrites `x0`, the pointer from the boot protocol: save it first if it is wanted | done |
| K2b-1 | Own UEFI bootloader, part 1a (ADR 0008): research and the ADR for the handoff structure between bootloader and kernel. Result: `docs/k2b-bootloader-research.md` and ADR 0013 | Research with sources; ADR accepted | done |
| K2b-2 | Own UEFI bootloader, part 1b: a Rust UEFI application that loads the kernel from the EFI system partition, leaves boot services and jumps to it with the structure of ADR 0013, plus a bootable disk image. First, find out which tables (device tree, ACPI) each firmware publishes and whether VirtualBox's Arm serial port works (ADR 0013, "What is not yet known"). Edits `boot.s` and `board.rs`, which K3 also touches | The banner under QEMU with UEFI firmware, in the gate; the banner under VirtualBox on the ARM Mac, recorded by hand. Result: `bootloader/`, `bootinfo/`, `scripts/build-disk-image.sh`, `docs/booting-the-image.md` | done |
| K2b-3 | What K2b-2 left open: the bootloader's missing-file and busy-load-address refusals, the kernel's rejection of an invalid boot info, `rsdp`, and a directed reading of the cache, TLB and break-before-make code against ARMv8-A. Finishes the review that stopped at round 5 of PR 15 | Boots that end in the bootloader's error messages; host tests of the handoff checks; every new test confirmed by mutation | done |
| K2c | Own UEFI bootloader, part 2: the boot menu, with the normal entry and the recovery entry (ADR 0007) | Each menu entry reaches the kernel with a different boot mode, checked in the gate. Result: `bootinfo/src/menu.rs`, `bootloader/src/menu.rs`, the menu section of `docs/booting-the-image.md` | done |
| K2d | Loading other kernels, mechanism only (ADR 0008): Linux through its EFI entry with a command line and an initial ramdisk, and other systems by starting their own EFI loader. Entries written by hand for now | A Linux kernel started by our bootloader under QEMU prints its first lines. Result: `bootinfo/src/{config,pe,initrd}.rs`, `bootloader/src/other.rs`, ADR 0025, `docs/k2d-other-kernels.md` | done |
| K2e | Graphical boot menu: draw on the firmware framebuffer, with a background image, a font and a theme the installer can set. The text menu over the serial console stays, because the gate reads it | To be designed | later |
| K3 | Physical frame allocator fed by the device tree memory map | Allocate, free and reuse frames at boot; exhausting memory is reported, not a hang | done |
| K4 | MMU: kernel page tables, higher-half mapping, write-xor-execute | A write to kernel code and a jump into data each end in a reported fault. Result: `kernelvm/`, `kernel/src/arch/aarch64/{boot.s,link.ld,mmu.rs}`, `docs/adr/0019-kernel-address-space.md` | done |
| K4b | Hardening K4 left open (ADR 0019, "Known limits"): a separate exception stack so a stack overflow is reported and does not overwrite `.bss`; initialise `TCR2_EL1`/`SCTLR2_EL1` where FEAT_S1PIE exists; make the audit check each leaf's output address and memory type, and read the boot info, memory map and device tree through the lower window after the switch | A stack-overflow boot ends in a reported fault with `.bss` intact; the audit fails when a page maps the wrong frame or type. Result: `docs/adr/0026-kernel-address-space-hardening.md`, a 16 KiB exception stack in `link.ld`/`exceptions.s`, `Expectation` in `kernelvm` | done |
| K4c | Virtual pointers and a linear map: boot info, memory map, device tree and UART read through the upper half, the lower window dropped, BootloaderReclaimable memory handed to the allocator, 48-bit regime so RAM above 512 GiB boots. ADR first | A boot with the lower half empty after the switch; the reclaimed frames are allocated and used; a machine with more than 512 GiB boots. Result: `docs/adr/0033-linear-map-and-virtual-pointers.md`, the linear map, device window and 48-bit regime in `kernelvm/` and `mmu.rs`, `FrameAllocator::release`/`alloc_in`, a 48-bit identity map in `bootinfo::paging`; boots with 520 GiB, directly and through UEFI | done |
| K4d | Kernel placed anywhere in RAM: the bootloader (or the kernel) chooses the physical address, lifting the fixed `0x40200000` of ADR 0013 (a superseding ADR); VirtualBox boots with less than 2048 MiB | Boots with the image at two different physical addresses, direct and through the bootloader | next; in the milestone, between two items of phase 1 because it touches kernel files |
| K4e | Hardware evidence for K4: the bootloader path at EL2 and with the caches in an unknown state on real Arm hardware or KVM; record what TLB and cache maintenance showed | A written report in `docs/`; any defect found is a fix item | later |
| K5 | Kernel heap allocator | Boot-time allocation stress test; a boot where the heap runs out ends in a reported refusal. Result: `kernelheap/`, `kernel/src/heap.rs`, `docs/adr/0029-kernel-heap-allocator.md` | done |
| K6 | Interrupts: interrupt controller and generic timer | A boot that counts timer ticks. Result: `docs/adr/0035-interrupt-controller-and-timer-tick.md` (`accepted` 2026-11-27), `kernel/src/drivers/gicv2.rs` and `gicv3.rs`, `giclayout/` (the redistributor walk, host-tested), `kernel/src/interrupts.rs`, `kernel/src/arch/aarch64/timer.rs` and `gic_cpu.rs`, the IRQ vector in `exceptions.s`, an EL3 stand-in for the firmware's GIC setup in `boot.s`, `Fdt::find_device` in `devicetree/`; every boot of the gate counts ticks, takes one with its whole context live and checks it came back, each entry level is also booted on a GICv3 (QEMU `gic-version=3`, directly and through UEFI), and two boots check the refusals (a controller the kernel does not know, zero counter frequency). VirtualBox's GICv3 boots by hand (not in the gate) | done |
| K7 | Kernel threads, context switch, round-robin scheduler. Mechanism and policy kept apart (ADR 0002) | Two threads interleave output in a checked order. Result: `docs/adr/0037-kernel-threads-and-the-scheduler-policy-interface.md` (`accepted` 2026-11-27), the host-tested `sched/` crate (thread table, ready set, the `Policy` trait the kernel validates, `RoundRobin`), `kernel/src/threads.rs` and `threads/selftest.rs`, `kernelvm::thread_stack` and the stack window, `mmu::map_pages`, `IrqGuard` (the heap lock and a log line mask IRQs), the SVC yield and exit and `handle_irq_exception` switching frames in `exceptions.rs`, `interrupts::resume`; every boot of the gate checks the cooperative order `ABC` three times with the tick stopped, a baton passed by the tick with no yield, the context across a switch by a yield and by the tick, the stacks and their guards, and the idle thread; a boot ends in a reported thread panic (EL1) and two in a thread stack overflow (EL1 and EL2), each naming the thread | done |
| K8 | Userspace: EL0, one address space per process, system call entry, first user program | A user program prints through a system call; an illegal access kills only that program. ADR first: `docs/adr/0039-userspace-processes-address-spaces-and-system-calls.md` (`accepted` 2026-11-30). Result: `kernel/src/process.rs` and `process/selftest.rs`, `kernel/src/syscall.rs` (`svc #0`: `exit`, `write`, `yield`; a refused call returns an error), `kernel/src/exclusive.rs`, the EL0 entries in `exceptions.s` and `exceptions.rs`, the lower half and `UserBuilder` in `mmu.rs`, the user permissions and walks in `kernelvm/`, `bootinfo::elf::plan_user`, and the `user/` crate (the programs, built by `kernel/build.rs` and embedded in the image); every boot of the gate runs a program that prints through a system call, two programs that read their own cell at one address, the refused calls, 21 illegal programs killed one by one for the reason each must be killed for (the kernel and the next program go on), frames that come back zeroed, a console that a program cannot forge, a program preempted by the tick with its registers intact, and checks that every frame came back and the lower half is idle | done |
| K8b | FP/SIMD state per process and dynamic memory for user programs. ADR first, amending ADR 0039 on those two points (today FP is off for everyone and a program that touches it is killed, and there is no heap, `brk` or `mmap`) | A program that uses floating point and asks for memory runs; two processes do not see each other's FP state; the kernel is still soft-float | next. Phase 2 of the milestone |
| K9 | IPC and capabilities. ADR first: message model, capability representation, what the kernel checks, and how a server ties a capability to the user it was issued for (ADR 0007) | Two user programs exchange a message; a call without the capability is refused. ADR: `docs/adr/0043-ipc-endpoints-and-capabilities.md` (`accepted` 2026-12-08). Result: the host-tested `ipc/` crate (capability table with generations, the endpoint pool, the rendezvous and death state machine), `Blocked`, `block`, `wake` and `terminate` in `sched/`, `kernel/src/process/messages.rs` and `messages_selftest.rs` (`endpoint_create`, `cap_dup`, `cap_mint`, `cap_close`, `call`, `recv`, `reply`, and `process::kill` for kernel code), the `ipc_*` programs in `user/`; every boot of the gate runs a message and its reply with either side first, the refusals, each returning an error and let the program go on, badges granted, copied and minted, a capability moved in a message and refused by a full table without moving, five deaths (server with a caller waiting, caller after being received, caller queued, last receiver, last sender), and a blocked pair that takes no slice over five ticks and wakes once | done |
| K9b | Process creation, kill and wait from userspace by capability (ADR 0043: a `Spawner` capability, and `Process` capabilities with `KILL` and `WAIT` issued to the parent). ADR first | A user program starts another with granted capabilities, waits for it and kills a third it holds a capability for; a call without the capability is refused | next |
| K10 | Move the UART driver out of the kernel into a userspace server | The banner is printed by the server; killing the server does not stop the kernel | next |
| K11 | Multi-core bring-up through PSCI. Last item of phase 2 of the milestone, because it replaces the exclusion that covers the whole kernel (ADR 0039) | Four cores run threads | blocked: K9b, K12, K13, K8b, C1 (order of the milestone, not a technical need of each) |
| K12 | Filesystem server with an in-memory filesystem | A user program creates, reads and deletes a file through the server | blocked: K10 |
| K13 | Users and permissions in the Linux model (ADR 0007): users, groups, owner and permission bits enforced by the filesystem server, a root user with no direct login, `sudo`-style elevation for members of an administrators group, and a recovery mode from the boot menu that runs without the AI | A user is refused a file they have no permission for; an administrator gets it after confirming with their own password; a user outside the group cannot elevate; the kernel holds no notion of a user | blocked: K12, K9b |
| K14 | x86_64 parity with K8 to K10 (ADR 0042): ring 3, a `CR3` per process, `syscall` and `sysret` with a canonical-return check, IPC and capabilities, the console server for the framebuffer and the UART. The boot, console, exceptions, memory and context switch of the old K14 are H5 to H11 | Every boot of K8 to K10 passes on x86_64; the `sysret` case is reasoned from the Intel manual and run under KVM or on the machine, because TCG does not reproduce it | blocked: K10, H11 |
| K15 | x86_64 under VirtualBox on a PC, by hand | The banner in a VirtualBox x86_64 guest, recorded by hand. Can be done any time after H5 | blocked: H5 |

K10 is the point where the system is a microkernel in practice (ADR 0001).

The x86_64 port is split by ADR 0042 (option (c)): track H brings forward the
minimal port up to threads (H2 to H13), and K14 is the x86_64 parity of K8 to
K10. K9 goes on now on aarch64 and does not wait for H7 to H11; when those
items, which touch kernel files, enter relative to K9b, K10, K12 and K13 is
open, with the rule of one writer per set of files. On the ARM development
machine x86_64 runs emulated, so its gate is slower.

## Track H: a physical x86_64 PC

Decided in [ADR 0042](adr/0042-physical-x86_64-pc-as-a-target.md); the research
is in `docs/h1-pc-hardware-research.md`. One item is one session, one branch and
one pull request, as in "How to run a session". H3, H14 and H17 start with an
ADR. Milestone M1 is the system on a PC showing the banner and the boot tests
on the screen (H13); M2 is the installed PC with a shell, files and users (H20).
Until the owner names a physical PC, the reference machine is QEMU `q35` with
OVMF and H13 and H20 wait. Secure Boot is off for M1. The console font is Punk
Mono (SIL OFL 1.1). K14 and K15 are in track K.

| Item | What | Done when | Status |
|---|---|---|---|
| H1 | Research and ADR 0042 | `docs/h1-pc-hardware-research.md` and ADR 0042 (`accepted` 2026-12-08) | done |
| H2 | Reference machine survey: a read-only script that collects the data of research section 10.2 and redacts serial numbers and addresses, run by the owner on the machine, and the report | `scripts/pc-survey.sh` and `docs/h2-reference-machine.md` answer every row (processor, firmware, Secure Boot and how to change it, disk controller mode, serial, keyboard, ACPI tables as files). It fixes the choices that depend on the machine: serial or none, NVMe or AHCI or a mode to change, PS/2 or USB keyboard, x2APIC and TSC-deadline present. Where the captured ACPI tables may be stored (they can carry serial numbers) is the owner's decision. No gate Until a PC is named, the reference machine is QEMU `q35` with OVMF. | next (the script); the run waits for a physical PC |
| H3 | ADR first: the x86_64 entry and build. Amends ADR 0013's "x86_64" section | ADR(s) accepted covering: the entry registers and CPU state (research section 2.1 lists what is read), the page-table rules (NX, write protect), `BootInfo` 1.1 with the framebuffer fields and the console kinds, the load address (higher-half link, physical placement chosen by the loader, not `0x40200000`), the target and toolchain (`x86_64-unknown-none`, `x86_64-unknown-uefi`, and the `code-model` question of research section 6.2), the `arch` selection, the ACPI reader (own crate against the `acpi` crate under MIT), the gate plan (`q35`, pflash, KVM probe with TCG fallback), the Secure Boot stance. The owner reads or supplies the UEFI and ACPI specifications for the points of research section 0.2. No gate | next |
| H4 | Gate groundwork on x86_64 | CI installs `qemu-system-x86` and OVMF (the Ubuntu 24.04 file list checked), `check.sh` requires them, the toolchain file adds the two targets, a minimal x86_64 UEFI application built by the gate boots under `q35` with pflash and prints a line on the serial line; `/dev/kvm` is probed and TCG is the fallback. The time added to the gate is measured on CI and on the Mac, under TCG and under KVM where available, and written in the pull request. Gate: the boot fails if the line is missing | blocked: H3 |
| H5 | x86_64 bootloader and kernel stub | The bootloader builds for `x86_64-unknown-uefi` and, as in K2b, leaves boot services and enters a kernel stub through the entry of H3: memory map to `BootInfo`, RSDP and GOP fields, `EM_X86_64` ELF, a PML4 made by a host-tested builder in `bootinfo` (mutation-checked), `bootinfo::handoff` accepting `ARCH_X86_64` and the 16550 console. The stub prints `booted on x86_64` on the 16550 and halts. Gate: the banner under `q35` and OVMF; the K2b-3 refusals on x86_64 (kernel missing, address busy, unknown boot-info version) end in the bootloader's messages | blocked: H3, H4 |
| H6 | Framebuffer console | The kernel draws its log on the GOP framebuffer with Punk Mono (SIL OFL 1.1, chosen by the owner, ADR 0042), rasterised to a bitmap atlas at build time or committed with its licence text, for both 32-bit pixel layouts and the bit-mask format; a mode with no linear framebuffer is refused by name before boot services end; a failure after boot services is drawn too, not only written to a UART. Gate: one boot with `-serial none` whose `screendump` is compared with a host-side rendering of the same text | blocked: H5 |
| H7 | `arch` selection and x86_64 exceptions | `arch/mod.rs` chooses the architecture by `cfg` (the aarch64 gate is run before and after, unchanged); on x86_64: GDT, IDT, TSS with IST stacks for `#DF` and NMI, a report of every exception with its error code, a breakpoint that resumes, a stack overflow reported with `.bss` intact. Gate: those boots on x86_64 | blocked: H5 |
| H8 | `kernelvm` split into a neutral walker and per-architecture descriptors | Tests first. The aarch64 boots, audits and host tests are unchanged and green; the walker, `Mapper` and `audit` have no descriptor format in them; the host tests run against a second, test-only descriptor set. No x86_64 behaviour yet | next |
| H9 | x86_64 kernel address space | A PML4 owned by the kernel with a canonical layout (new constants for the linear map, the windows and the image, per H3), NX on every data page, `CR0.WP`, a linear map and a device window, frames from `physmem`, the heap mapped. Gate: a write to code and a jump into data each end in a reported fault; the audit fails when a page maps the wrong frame or type; boots with two memory sizes and the image at two physical addresses (the x86_64 form of K4d) | blocked: H7, H8 |
| H10 | x86_64 interrupts and the tick | The local APIC (x2APIC when present, else xAPIC mapped uncached), the legacy PICs remapped and masked, the TSC frequency from CPUID leaf 15H or calibrated against the PIT, a 100 Hz tick by TSC-deadline or periodic mode, spurious interrupts counted; a machine with no usable reference is refused by name. No ACPI needed. Gate: every x86_64 boot counts ticks and takes one with its context live; one boot per refusal; under TCG and, where present, KVM | blocked: H9 |
| H11 | x86_64 threads (K7 parity) | The saved-state format with the x86 frame, `int`-based yield and exit, interrupt masking guard, the idle thread, thread stacks and guards; `sched/` untouched. Gate: the K7 checks (cooperative order, baton by the tick, context across a yield and a tick, stacks and guards, idle thread, a thread panic and a thread stack overflow each naming the thread) on x86_64 | blocked: H10 |
| H12 | ACPI reader | A host-tested reader (own crate, or the `acpi` crate under MIT, as H3 decides) for RSDP, XSDT, MADT, MCFG, FADT and HPET with every refusal tested (bad checksum, truncated table, a loop through the XSDT, a table past the mapped memory), run over tables captured by H2 and over QEMU's; the kernel prints what it finds. Gate: the host tests, mutation-checked, and a `q35` boot that lists the tables | blocked: H3, H5 |
| H13 | **M1** on the PC, by hand | The image is on a stick or an ESP as the owner decided; Secure Boot as decided; the banner and each boot-test line of H5 to H12 appear `ok` on the screen, photographed; `docs/h13-first-boot-on-a-pc.md` records the firmware, what worked, and each defect found as a new item. Not in the gate by nature, like K15 | blocked: H2, H6, H11, H12 (and a physical PC) |
| H14 | ADR first: PCI/PCIe, device interrupts and DMA | ADR accepted: ECAM through MCFG, BAR sizing, MSI and MSI-X against the I/O APIC with MADT overrides, who may map a BAR and who may start DMA (the IOMMU question), the device capabilities K9 hands out. Then the kernel and a server enumerate the devices of `q35` and print them. Gate: the list for a fixed `q35` command line | blocked: K9, H12 |
| H15 | NVMe server (AHCI only if H2 shows the machine needs it) | A userspace server on D1's driver API, polled, that reads and writes sectors. Gate: a `-device nvme` image is read and written through the server; a failing command is reported; killing the server does not stop the kernel; read and write by hand on the machine | blocked: H14, K10, D1 |
| H16 | Keyboard | A PS/2 server or an xHCI and HID boot-keyboard server, as H2 says. Gate: keys sent through the QEMU monitor reach a user program. By hand on the machine | blocked: H14, K10, D1 |
| H17 | ADR first, then a persistent filesystem on a block device | ADR accepted: the on-disk format, ownership and permission bits as ADR 0007 requires, what survives a crash. Then the K12 interface over H15's server. Gate: a file created, read and deleted survives a restart of QEMU on the same disk image; permissions persist | blocked: K12, K13, H15 |
| H18 | Installer v0 | From the boot stick: partitions the PC's disk (GPT, ESP, system), copies bootloader, kernel and entries file, sets the first user's password (ADR 0007). Disk encryption stays in the roadmap's open items. Gate: an install onto a blank `-device nvme` image that then boots | blocked: H17, K13, H6, H16 |
| H19 | Native shell on the console | A user program on the framebuffer and the keyboard that speaks the deterministic command syntax of ADR 0022 against the file server, enforcing ADR 0007. Whether the S5 parser can be shared is **not known** (the intent shell is host code using `std`); the item starts by finding out and otherwise writes the smallest native subset. No model. Gate: scripted keystrokes create, list and delete files and show a permission refusal for a second user | blocked: K13, H6, H16, H17 |
| H20 | **M2** on the PC, by hand | Installed by H18 on the PC's disk and booted with the stick removed; the owner does what M2 says; `docs/h20-installed-pc.md` records it and the defects | blocked: H18, H19 |

## Track B: boot model

A small model in the bootloader that detects kernels and decides how to load
them (ADR 0009). It builds on the bootloader items of track K.

| Item | Session | Done when | Status |
|---|---|---|---|
| B1-1 | Research, documentation only: language model or purpose-trained classifier and its size; the inputs it can read from a disk and the typed decision it returns; how inference can run in the UEFI environment (memory, floating point, no operating system); licences of candidate models and runtimes (ADR 0005, ADR 0017). Touches no code, so it runs in parallel with track K | Every claim has a source that was actually read; what could not be verified is listed. Result: `docs/b1-boot-model-research.md` | done |
| B1-2 | ADR from the research of B1-1, with inference time measured in the UEFI environment under QEMU | ADR accepted, with the measured estimate and the exact commands | done |
| B2 | Corpus and training, offline: disk layouts and kernel images from several systems, the training run, and an evaluation harness on the host | Accuracy on a held-out part of the corpus, recorded in `docs/`. Result: `docs/b2-boot-model-corpus-and-training.md`, `boot-model/`, ADR 0034 (`accepted` 2026-11-26: the group output is a property of the disk, not of a candidate). On held-out releases: family 98.7 %, protocol 97.2 %, role 96.3 %, no data file called a kernel and none of our kernels missed with ordinary names, against synthetic negatives only (with decoy names about 13 % of the decoys are called kernels); on distributions never seen in training only 69.5 % of candidates are fully right and 4.8 % of the non-kernels are called kernels; weights not released (ADR 0027, section 6), so the weights-fetch script and its gate check of ADR 0027 section 7 are not built and wait for the owner's licence decision | done |
| B2b | Measurements on the boot model before B3 trains or loads anything, host only: the group baselines on a generator whose entry text names the disk's files, leave-one-family-out folds with three seeds, format augmentation, name against bytes, mixed names, the margin and its calibration, the size and neighbour-name inputs | Each step answered with measured evidence and seed spread in `docs/`. Result: `docs/b2b-boot-model-measurements.md`, `boot-model/` (`b2b.py`, `assembly.py`, `formats.py`, ...). Gains against the negatives they were measured on: format augmentation raises initrd recall on the B2 fold from 4.4 ± 4.2 % to 36.9 ± 17.1 % and kernel recall in distribution from 86.7 to 98.8 % (the bare-gzip format was added after reading which failed: tuned to this split), but not pooled over five families (kernel 69.7 → 70.6 %), not Alpine's gzip initrds (0 → 2 %) and not the bare-gzip kernels per seed (ranges overlap); its means for Fedora's PE kernels are lower (88.4 → 76.1 %, ranges overlap). Bytes alone find unseen kernels better than name and bytes (69.7 → 89.4 %) and almost no initrds (35.7 → 7.4 %). Not improved: false kernels of the held-out family (`debian` 10.1 ± 1.7 %; mixed names raise it to 47.2 %, outlier exposure to 19.7 %, augmentation to 16.0 % within the spread), the margin (it removes false kernels only by losing 34–47 % of the real ones, its scale differs between trainings, and a temperature is not shown to transfer), the size (within the spread) and neighbour-name inputs (no gain). ADR 0034's assembly on generated text: 78.9 % of disks entirely right with true roles, 51.6 ± 10.5 % with the roles of the baseline model and 77.5 ± 2.4 % with those of the augmented one. Synthetic negatives and generated layouts only; ADR 0034 was `proposed` when this was measured and is now `accepted` | done |
| B3-1 | The mechanism with synthetic weights: read `\WSOS.MDL` from the ESP, assemble the entries by code from the model's labels (ADR 0034), keep the decisions with the disk's fingerprint (ADR 0030), keep the last good decisions as the fallback, and check the format before the jump | With synthetic weights: a disk with no hand-written entries yields the entries the weights say; without the model our kernel still boots; a deliberately wrong decision ends in an error on the menu; a changed disk fingerprint discards the stored decisions | blocked: ADR 0030 accepted (`proposed` today). Boot, in parallel, in the milestone |
| B3-2 | The criterion with the real model: Linux and our kernel are found on a disk with no hand-written entries | Both are found with the real weights, on the disks B2 and B2b measured, with the result in `docs/` | blocked: B3-1 and the owner's licence decision on the weights (ADR 0027, section 6; not released today). Boot, in parallel, in the milestone |
| B4 | Integrity of the model's weights at boot | Replaced weights are refused | blocked: B3-1. Boot, in parallel, in the milestone |

## Track S: intent shell with a local SLM

The model is Bonsai 8B from PrismML (see "Model notes"). This track starts on
the development machine, outside the kernel: the kernel cannot host a model
runtime before it has userspace, memory management and a filesystem.

| Item | Session | Done when | Status |
|---|---|---|---|
| S1 | Run Bonsai 8B locally with `llama.cpp` (`llama-server`). Measure tokens per second, time to first token and memory at 8k and 32k context. Record one tool call end to end | Numbers and the tool-call transcript recorded in `docs/s1-bonsai-8b-local-run.md`, with the exact commands | done |
| S2 | Action plan format. ADR first: the structured actions the model may emit (including proposing a SOUL change, ADR 0006), the capability each one needs, which ones need root and so a per-action confirmation (ADR 0007), and how output is constrained to the format | ADR accepted; a schema file exists | done |
| S3 | Shell prototype on the host: natural language to plan, deterministic capability broker that validates it against the user's permissions and the action's capability, never more than both allow (ADR 0007), dry-run and confirmation, a log of every model decision (ADR 0002) | A session can turn "list the largest files here" into a validated plan and run it. Report: `docs/s3-intent-shell-prototype.md` | done |
| S3b | Terminal screen and path-free resources. ADR first, superseding the path-based parts of ADR 0011: the person never navigates the filesystem and does not see userspace or system space. The model names things by description or query, a deterministic resolver turns them into concrete resources before the broker, and the broker still checks real resources. The default view shows names; the real paths sit behind a details view that stays mandatory before any root confirmation (ADR 0007). Then the screen: header with user, model and log, a per-step table with the verdict and capability of each action, notes on incomplete results, a summary line, a separate panel for each root action | The same intents as S4 give the same validated actions with no path in the default view; a root confirmation still shows the exact action; the ADR is accepted. Report: `docs/s3b-path-free-shell.md` | done |
| S3c | Conversational terminal interface with `ratatui`, in the style of a chat session: input line at the bottom, progress while the model generates, the plan as a growing block, confirmations and the choice of an ambiguous reference by selection, a scrollable history. ADR first: the library and its licence (ADR 0005), what stays text-only so the deterministic shell (S5) and the recovery mode (ADR 0007) work without it, and how the screens of ADR 0014 map onto it. Only the terminal adapter changes: `screen.rs`, the resolver and the broker stay as they are | The same plans, choices and root confirmations as S3b, driven through the new interface; the screen content is still tested as text; the ADR is accepted. Report: `docs/s3c-conversational-interface.md` | done |
| S3e | Directories, navigation and the tree view in the intent shell (ADR 0018): paths as one more reference next to `place`, `name`+`in` and `from_step`, `everywhere` renamed `under_home`, plan schema version 3, the current directory as session state, `session.cd`, locations shown relative to it or to `~`, and listings, largest-file results and ambiguity choices shown as a tree with the `system` mark. The broker stays the only gate | A path, a relative path and `~` resolve to the right resource; escapes by `..`, links or system space are decided and shown by the broker; `cd` changes the next resolution and does not leak between sessions; the tree honours depth, line limit, hidden entries and order; a version 2 plan is refused; a root action on a path shows the exact absolute location. Mutation-checked tests in the gate and a live test with the real model. Report: `docs/s3e-directories-and-tree.md` | done |
| S3f | Tree view at the full width of the terminal (follow-up of ADR 0018, decision 3): the name on the left, and size, owner and creation date in columns flush with the right edge, in `--plain` and in the interface | A line is as wide as the terminal; a name too long is cut with `…`; a column nobody has a value for is not drawn; text a file or note brought cannot pass for a column. Mutation-checked tests in the gate. Report: `docs/s3e-directories-and-tree.md`, section "Full-width layout" | done |
| S3d | Colour and header of the interface, and `/commands`. Colour: a small palette for verdicts (ok, held, refused, root), the tree marks and the reply, with a no-colour fallback for `NO_COLOR` and `--plain`. Header (the ratatui interface, plain text in `--plain`): the model's name (read from the server, not `host:port`), the machine name (ADR 0006), the kernel version, battery percentage when the host has one, CPU and memory usage as small bars refreshed every few seconds. `/command` input in the interface (for example `/help`, `/clear`, `/model`, `/tree`, and later `/soul` for S9 and S10), parsed by code and never sent to the model; unknown commands say so. ADR first: what the header reads on each host, refresh cost, and which `/commands` exist | Header and palette snapshot-tested with `TestBackend`; a `/command` never reaches the planner; no battery on a desktop shows no battery; colour off with `NO_COLOR` | later |
| S4 | Evaluation set: intents with expected plans. Measure Bonsai 8B, and compare with at least one alternative that has native tool calling | Accuracy table in `docs/`; decision to keep or change the model. Applies from plan schema version 3 (S3e): the intents use paths, `under_home` and `session.cd`. Report: `docs/s4-model-evaluation.md` | done |
| S5 | Deterministic fallback shell: the same actions typed as commands, with no model loaded. Syntax in ADR 0022 | Every action in the format is reachable without the model, through the same resolver, broker, dry run, confirmation and log. Report: `docs/s5-deterministic-shell.md` | done |
| S4b | Native tool calls to produce the plan (ADR 0024, proposed): the conversion of calls to the plan document in Rust, the tools generated from the schema, a per-model setting, a smaller tool definition and the shared fixtures. Only the planner changes | On the S4 set the chosen model beats its constrained mode by 7 exact plans with no more overreach; the same fixtures pass in Python and in Rust; the first request is measured on the 8 GB M1 | blocked: ADR 0024 accepted |
| S6 | Bridge into the OS: the shell runs on the host and talks to the kernel over a virtual serial channel | A plan produced on the host is executed by a user program in the OS | blocked: S5, K10 |
| S7 | Run inference inside the OS | To be designed | later |
| S8 | SOUL format, presets and per-user personality (ADR 0006): what the single SOUL file holds, the four ready-made profiles, how a user's personality (tone, voice, language, level of detail, name) layers on the SOUL without contradicting it, and the shell loading both. The broker reads neither | The same evaluation intents produce the same validated actions under every preset and personality; a personality that contradicts the SOUL is rejected | done |
| S8a | Voice of the answers (ADR 0021): after each outcome the model writes a short reply in the tone of the SOUL, which in this item is one of the four presets read from a file; the table, verdicts, tree and root panel stay deterministic text | A scripted pipeline gives identical actions, verdicts and decision log under all four presets, with the reply on and off; no model, an error or a timeout shows the output as it is today; a live test with a real reply | done |
| S9 | Guided interview that builds a SOUL from the user's answers; preset path with no model loaded | A SOUL produced by the interview loads in the shell; the preset path works with the model off | done. Report: `docs/s9-soul-interview.md` |
| S10 | SOUL evolution: the AI proposes a change as an action in the plan format; it applies only after a user with root authority approves the full diff; history and undo | A proposed change is refused without approval and when approved by a user without root authority, applied with a root approval, and undone from the history | done. Report: `docs/s10-soul-evolution.md`, ADR 0036 |
| S11-1 | Research and ADR for speech on the host: local recognition and synthesis, their licences (ADR 0005), how a voice is named in a personality, and the safety boundary. Documentation only | Every claim has a source that was actually read; what could not be verified is listed. Result: `docs/s11-speech-research.md` and ADR 0031 (accepted): whisper.cpp with Whisper `small` to listen and Piper to speak, each a separate local process; a closed list of four voices checked file by file; `voice` as format 2 of the personality; a transcript that waits for Enter and typed confirmations. Not measured: any synthesis speed (the Piper and sherpa-onnx runs failed on the M1, documented), real-microphone accuracy | done |
| S11-2 | Speech on the host, from ADR 0031: the transcriber and speaker ports with loopback adapters, push-to-talk capture and playback, `voice` in the personality (format 2) with its contradiction rule, `--listen` and `--speak`. First task: run one Piper voice and one `whisper-server` request on the development machine and measure both | A spoken request becomes a validated plan and the answer is spoken back, with no network; two users get two different voices; with speech off the output is unchanged | done, pending the acceptance of ADR 0038 (five decisions: capture without a crate, the voice not choosing the recogniser's language, no `--auto-send`, loopback IP addresses only, a stricter shared HTTP client). Report: `docs/s11-2-speech.md`. Piper and `whisper-server` run on the M1 and fit beside Bonsai in 8 GB (measured); Piper fails when the path to its data directory is 160 bytes or more (measured), the likely cause of its failure in the research. Not done: `--auto-send`, audio on Linux, a hand test with a real microphone (the report says how) |
| S11b-1 | Research and ADR for voice confirmation of root actions (ADR 0007): local speaker-verification models, their error rates and licences (ADR 0005), how they would run beside Bonsai, Whisper and Piper, the attacks and what each defence covers, and how a voiceprint is kept. Documentation only | Every claim has a source that was actually read; what could not be verified is listed. Result: `docs/s11b-voice-confirmation-research.md` and ADR 0041 (proposed): CAM++ in a separate loopback process that returns only an embedding, a single-use four-word challenge on the same recording, the password last, and an honest claim: voice adds no security guarantee while typed confirmation is always available, and never stops a cloned voice. Not measured: any error rate for Portuguese or a real microphone, any attack against the model | done. ADR 0041 accepted 2026-12-04 (six decisions, all as proposed) |
| S11b-2 | Voice confirmation from ADR 0041: the speaker-embedding port and loopback adapter, the `PasswordVerifier` port (the typed root confirmation gains the password), enrolment, the challenge, the checks and thresholds (first task: measure same- and different-speaker scores on real people and set the two constants), the voiceprint file, `--forget-voice` | A root action is refused for the wrong speaker, for a replayed recording, for audio the system itself is playing, and without the second factor; it passes with all three; typed confirmation with the password always works | ready: ADR 0041 is accepted. First tasks: run the official CAM++ file and measure thresholds on real people; check how the macOS password and Keychain can be used safely |
| S12 | First-boot flow inside the OS that runs the interview (S9) as part of the installation, with the installer's root authority (ADR 0032) | To be designed; needs an installer, userspace, storage and audio drivers | later |

Host-side code must not be built for the bare-metal target. It lives in the
`intent-shell` crate, built with `--target "$host_target"` like `devicetree`
and left out of the workspace's `default-members` (S3,
`docs/s3-intent-shell-prototype.md`).

## Track R: research and articles

| Item | Session | Done when | Status |
|---|---|---|---|
| R1 | Prior-art survey with verified references: learned policies in kernels, LLM-as-OS proposals, reuse of Linux drivers on other kernels, models in boot. Result: `docs/prior-art.md` | An annotated list where every claim has a source that was actually read | done |
| R2 | Article 1: booting a Rust microkernel, and what two rounds of adversarial review found in 60 lines of boot code | Draft reviewed by the user | next |
| R3 | Article 2: models as a control plane over a deterministic core. Result: `docs/articles/02-models-as-control-plane.md` | Draft reviewed by the user | next |

## Track P: policy plane

| Item | Session | Status |
|---|---|---|
| P1 | ADR: telemetry the kernel exports and the bounded interface a policy may use. Starts from the `Policy` trait and the counters of ADR 0037 | done |
| P2 | Trace collection under QEMU for scheduling decisions. It also delivers the load programs in `user/` (CPU use, message exchange, mixed) that P3, P4 and the benchmark mode use. Done when a boot runs each load and records its trace | blocked: K9 (phase 1 of the milestone) |
| P3 | First purpose-trained model, trained offline on the traces, for one scheduler decision; fixed heuristic as fallback with a watchdog | blocked: P2 |
| P3b | Policy server in userspace. The model runs inside the system with integer arithmetic only (EL0 has no floating point, ADR 0039), reads the telemetry through the read capability and installs parameters through the scheduler control capability described by ADRs 0040 and 0043; the kernel validates, and the watchdog and the fall back to round-robin still apply. Done when one boot shows the parameters changing by the server's decision, and killing the server leaves the system on round-robin | blocked: K9, P3 |
| P4 | Benchmark mode: a boot (or boot mode) that runs the loads of P2 with round-robin and with the model and prints the comparison; the result is recorded in `docs/`, whatever the measured effect is. Done when the boot prints the comparison and the document exists | blocked: P3b, K10 |
| P5 | Second kernel decision point driven by a model. ADR first: the decision (for example the service order in IPC, or memory), its telemetry and its bounded interface. Done when the ADR is accepted | blocked: P4 and phase 2 of the milestone |
| P6 | Implementation and benchmark of P5, in the same test and benchmark modes. Done when a boot shows the decisions of P5 changing, with the fall back on failure, and the comparison is recorded in `docs/` | blocked: P5 |

## Track D: drivers and packages

| Item | Session | Status |
|---|---|---|
| D1 | ADR: native driver API and driver server skeleton | blocked: K10 |
| D2 | Hand-written reference drivers for the generic classes: virtio block and virtio network | blocked: D1 |
| D3 | Conversion pipeline prototype, offline: one simple Linux driver through model translation, build and differential test in QEMU (ADR 0003) | blocked: D2 |
| D3b | Evaluate a discriminative model (Jev) for the decisions around the translation, on the registry side only: triaging which path a driver takes (translate, shim or virtual machine), and answering a checklist of typed questions about a converted driver before publication. It does not write the driver; the translation in D3 still needs a generative model. Matching hardware to its Linux driver needs no model: Linux drivers declare the identifiers they support | blocked: D3; only worth it once many drivers are converted |
| D4 | Package format and registry: signature, provenance, trust level; local conversions marked unverified | blocked: D3 |
| D5 | Registry-side conversion service | later |
| D6 | Driver hot swap from generic to converted | blocked: D4 |

## Track C: compatibility

| Item | Session | Status |
|---|---|---|
| C1 | Linux personality: load a static aarch64 Linux "hello world" and serve the system calls it makes (phase 2 of the milestone) | blocked: K8b |
| C2 | Wider system call coverage, driven by a static BusyBox | blocked: C1, K13 |
| C3 | Lightweight virtual machine as fallback | later |
| C4 | Binary translation, to run programs built for the other architecture | blocked: K14 |

## Track T: tooling and the gate

| Item | Session | Gate addition | Status |
|---|---|---|---|
| T1 | Automatic licence check of the third-party crates (ADR 0005, ADR 0017) | `scripts/check-licences.py` with unit tests: a crate with a refused licence, no licence, or an MPL-2.0 crate or version not in the ADR 0017 table fails the gate | done |
| T2 | Make the three flaky `intent-shell` tests deterministic: the SOUL lock kept by a forked child (`soul_change_tests`), the port race of `model::tests::nothing_listening_is_an_error_at_once`, and the creation minute in `tests/reply_session.rs` | A test (`soul_files.rs`) for the lock released while a copy of its descriptor is open; no test of the crate depends on a bound-then-dropped port or on the clock minute | done |

## Model notes: Bonsai 8B

Facts as published by PrismML and checked on 2026-11-15; the benchmark figures
are the vendor's own.

- 1-bit weights, 8.2 billion parameters, about 1.15 GB as a GGUF file.
- Runs on upstream `llama.cpp` (CPU, Metal, CUDA, Vulkan). MLX on Apple
  Silicon needs PrismML's fork until their change is merged.
- Context window of 65,536 tokens. Published memory estimates including the
  context cache: about 2.5 GB at 8k tokens, 5.9 GB at 32k, 10.5 GB at 64k.
- Weights under Apache-2.0. They are data shipped next to the OS, not code
  linked into it; `llama.cpp` is MIT. Confirm with the licence review that
  ADR 0005 already asks for.
- Tool calling: the project owner reports that Bonsai 8B does it. The pages
  read on 2026-11-15 did not state it, so S1 records a working tool call.
  PrismML's newer Bonsai 2 family advertises native tool calling; S4 compares
  against it.

Sources: [PrismML announcement](https://prismml.com/news/bonsai-8b),
[model card](https://huggingface.co/prism-ml/Bonsai-8B-gguf),
[PrismML docs](https://docs.prismml.com/models/bonsai-8b.md),
[run guide](https://github.com/PrismML-Eng/Bonsai-demo/blob/main/Bonsai1_README.md).

## Model notes: Jev

From the Wikipedia article read on 2026-11-15; performance figures are the
vendor's own and nothing here was tested.

- Discriminative model from TypeSafe AI, in limited early access since
  September 2026. It answers typed questions (classification, regression)
  with a probability estimate and does not generate text or code.
- Proprietary, not open weights. The article does not say whether it can run
  locally; it describes an API with a limit of 64k tokens per input.
- Questions in one request are answered independently; a question that
  depends on another answer needs a second request.

What follows for this project:

- It fits the rule "the model proposes, deterministic code decides"
  (ADR 0002): a typed answer with a probability can be gated by a threshold.
- It cannot convert a driver, because conversion is code generation.
- Being proprietary and remote, it can sit in the registry-side conversion
  service (ADR 0003) but not in the OS image, which must work offline and
  without any model.

Source: [Jev (AI model)](https://en.wikipedia.org/wiki/Jev_(AI_model)).

## Open items outside the sessions

- Legal review of the licence boundary for converted drivers and model
  weights (ADR 0005), and of the reading of MPL-2.0 that lets `ucs2` be linked
  into the bootloader (ADR 0017).
- Disk encryption is optional at installation (ADR 0007). It has no roadmap
  item yet: it needs a block device driver and the installer first.
- Physical hardware: a UEFI x86_64 PC is a target (ADR 0042, track H); the
  physical machine is not named yet and until then the system runs in QEMU and
  VirtualBox.
