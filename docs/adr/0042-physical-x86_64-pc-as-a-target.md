---
title: "ADR 0042: A physical x86_64 PC is a target, and the order that gets the system onto one"
type: adr
status: accepted
created: 2026-12-04
updated: 2026-12-08
tags: [architecture, x86_64, hardware, uefi, roadmap, planning, supersedes-0004]
---

# ADR 0042: A physical x86_64 PC is a target, and the order that gets the system onto one

## Status

`accepted` on 2026-12-08 by the project owner, with option (c) and the
answers recorded under "What the owner answered". The model of the physical PC
is still open: until the owner names one, the reference machine is QEMU `q35`
with OVMF and H2 does not start.

Still to do, in a separate documentation pull request:

- ADR 0004 gets a banner "Partly superseded by ADR 0042: the sentence
  'Physical hardware is not a target yet'". Its other decisions stand.
- `docs/roadmap.md` gets track H (below), K14 and K15 are rewritten as
  proposed here, and its "Open items" line "Physical hardware: not a target
  yet" is replaced.

This pull request changes neither file.

## Context

The owner decided to install and test the system on a physical PC, and the PC
is x86_64. The decisions taken so far do not allow it:

- ADR 0004 says "aarch64 first" and, in its update of 2026-11-15, "Physical
  hardware is not a target yet". x86_64 appears only as "on a PC, under
  VirtualBox and QEMU, after the x86_64 port (roadmap items K14 and K15)".
- The roadmap puts K14 after K10 "on purpose: porting earlier would make every
  item up to K10 cost two implementations".

The research is in `docs/h1-pc-hardware-research.md`. The facts that shape the
decision, with the section that has the evidence and how well it is backed:

1. **Much is already neutral.** The frame allocator, the heap, the scheduler
   core (`sched/`), the memory-map conversion, the entries file and the menu
   have no architecture in them. The kernel already reaches the architecture
   through one flat API in `kernel/src/arch/mod.rs`, which today re-exports a
   single `aarch64` module (research section 1).
2. **What is aarch64-specific is large but bounded:** about 2700 lines under
   `arch/aarch64/`, the interrupt controller and timer, the device-tree-only
   `board.rs`, `kernelvm`'s descriptors and constants, the handoff checks
   (`arch` and console), the bootloader's `cpu.rs` and device-tree console,
   and the gate (`check.sh`, `boot-smoke-test.sh`, CI) which requires
   `qemu-system-aarch64` (section 1).
3. **`kernelvm`'s address constants are not valid on x86_64.** `UPPER_BASE`
   is non-canonical under 4-level paging, and a 128 TiB linear map cannot
   fit in the 128 TiB upper half beside the kernel's windows. The code model
   of the `x86_64-unknown-none` target (top 2 GiB) does not match
   `KERNEL_OFFSET + 0x40200000` (section 6.2). This is a real cost of the
   port, found by reading, not a guess.
4. **A PC is ACPI-only, not device-tree.** ADR 0013 already records that the
   kernel cannot boot ACPI-only firmware until it has a reader. The tick, the
   first K6-equivalent, needs no ACPI (the local APIC is found through an
   MSR); the reader is needed for device interrupts, more than one core and
   PCIe (section 4.1, an inference from the Intel manual).
5. **A PC may have no serial port.** The bootloader's text reaches the screen
   through the firmware, but the kernel has no console after `ExitBootServices`
   except a UART, and ADR 0013 has no framebuffer yet. "The banner on the
   screen" needs a framebuffer console in the kernel and a gate check that can
   read a screen (section 3.3).
6. **Secure Boot will refuse an unsigned binary** (the code exists in edk2;
   the specification was not readable, so the exact behaviour is
   unverified). Microsoft's signing policy rules out a direct signature for
   this project. The owner has to switch Secure Boot off or enrol a key
   (section 2.2).
7. **Installing needs more than a kernel.** Everything a PC needs beyond the
   boot (a disk driver, a keyboard, a persistent filesystem, an installer)
   is absent from the roadmap or planned only for virtio (section 8.5).
8. **x86_64 cannot be fully tested in the gate.** QEMU `q35` with OVMF runs on
   the Mac under TCG and, probably, under KVM in CI; the firmware itself
   starts about as fast as aarch64's under TCG (8 s against 12 s, one sample
   each). Several hazards are invisible to QEMU, among them `sysret` with a
   non-canonical return address (sections 9.2 to 9.4).
9. **The specifications for UEFI and ACPI could not be read** (HTTP 403),
   and the AHCI and xHCI specifications are behind a licence. The research
   says which claims depend on them (sections 0.2 and 12). The decisions below
   do not depend on any of them; the items of track H that do are marked "ADR
   first" so that the specification gets read, by the owner or a mirror,
   before code is written.

## Decision

### 1. What this ADR supersedes, and nothing else

It replaces one sentence of ADR 0004: "Physical hardware is not a target yet."

**A physical x86_64 PC with 64-bit UEFI becomes a target**, in addition to the
virtual machines of ADR 0004. aarch64 stays the first architecture: every
other decision of ADR 0004 stands, and so do ADRs 0001, 0002, 0007, 0008,
0013, 0019, 0026, 0033, 0035, 0037 and 0039. Where x86_64 needs a mechanism
those ADRs fixed for aarch64 (the entry registers of ADR 0013, the address
space of ADRs 0019 and 0033, the interrupt controller of 0035, the
saved-state format and system calls of 0037 and 0039), the item of track H
that builds it opens with an ADR of its own, as the roadmap already does for
K4c, K6 and K7. This ADR amends none of them.

### 2. The order (proposed: option (c) below)

Reach **x86_64 parity with K7** early (boot, console, exceptions, address
space, tick, threads), run the system on the owner's PC at that point, then
keep the x86_64 port at K7 parity while K8 to K10 proceed on aarch64. K14 is
reduced to catching x86_64 up with K8 to K10 once. The options, their costs,
and why (c) is recommended are in the next section.

### 3. Track H

The items, their done criteria and their dependencies are in "Track H" below.
Two milestones close the track.

- **M1: the system on a PC shows the banner and the boot tests on the
  screen.** "Installed" here means the image written to a USB stick, or to
  the EFI system partition of the PC's disk, by hand with the procedure of
  `docs/booting-the-image.md` (changed for x86_64): there is no installer yet.
  The banner and every line of the boot tests that K0 to K7 print on the
  serial line today (memory, heap, ticks, threads) appear on the framebuffer.
  Recorded by hand (a photograph and a report), like K15.
- **M2: an installed PC with a shell, files and users.** The system was
  installed on the PC's disk by an installer from a boot stick, boots from the
  disk with the stick removed, and the owner logs in as a user, creates and
  lists files, is refused another user's file, becomes an administrator with
  their own password (ADR 0007), restarts, and the files are still there.
  The model is **not** part of M2: ADR 0002 requires the system to work
  without one, and running inference in the OS is S7 (`later`).

## Options

The three options differ in order, in what the owner can test and when, and
in what they add to the gate. They do **not** differ much in total x86_64
work: the x86_64 halves of K8 to K10 are written once in every option
(inside K8 to K10 in (b), inside K14 in (a) and (c)). What changes is when
the work is paid, how much of it is redone when shared code moves, and when
the owner meets real hardware. (This is an inference from the roadmap, not a
measurement.)

### (a) Keep K14 after K10, prepare only what does not touch the kernel

x86_64 work is limited to H2 to H6 and H12: the machine survey, the ADR for
the x86_64 entry, the gate groundwork, an x86_64 bootloader that loads a small
stand-alone probe and not `kernel/`, the framebuffer drawing of that probe
(not the kernel's), and the ACPI reader. The kernel port (H7 to H11) is K14,
after K10.

| | |
|---|---|
| What the owner can test, and when | Early (after H5): the bootloader's menu and a survey screen on the physical PC (memory map, ACPI tables found, graphics modes, CPUID, PCI devices through MCFG), and chainloading a Linux live image through the existing K2d path, which gives the owner's own survey. **No line of the kernel runs on the PC until K14**, after K8, K9 and K10 are done. |
| Cost in the gate | The smallest: an x86_64 build of the bootloader, one x86_64 boot of bootloader and probe under `q35` and OVMF, CI packages. K8 to K10 pull requests are untouched. |
| For | The roadmap's reason stands: K8 to K10 are designed and built once. The x86 port is made once against the settled shared code, so the least rework. The owner still gets the information that decides the hardware questions (NVMe or AHCI, serial or not, keyboard) early. |
| Against | The kernel is first tried on real hardware after the longest stretch of unverified assumptions about x86_64 (the constants of `kernelvm`, the code model, calibration of the clock, ACPI on a real machine). The owner's goal, to run the system on the PC, waits for three kernel items that do not advance it. The H5 probe is throw-away work. |

### (b) Bring forward a minimal x86_64 port and pay two implementations from K8 to K10

H2 to H13 are done now; from then on every item of K8, K9 and K10 also
delivers its x86_64 half in the same pull request, and K14 disappears.

| | |
|---|---|
| What the owner can test, and when | M1 after H13. After K8, K9 and K10 each, the matching userspace step runs on the PC too: ring 3, a system call, a message, the console server. |
| Cost in the gate | The largest, and recurring: from H11 every pull request of K8 to K10 must pass the x86_64 boots on top of aarch64's, under TCG on the Mac and in CI. Every x86_64 boot goes through OVMF (nothing in this study shows an x86_64 equivalent of the aarch64 direct ELF load that makes the fast boots of ADR 0008 cheap; not verified), so each is slower than the aarch64 boot it matches. Not measured: H4 measures it. |
| For | The designs of K8 to K10 are checked against two architectures when they are made, so no aarch64 assumption (ADR 0039 is already aarch64-shaped: `TTBR0` per process, `svc #0`, `x8`) is found late. The owner sees userspace on hardware as it arrives. No catch-up item. |
| Against | Each K8 to K10 session is longer and more intricate, and K8 is already in progress with an accepted aarch64 ADR. The x86_64 hazards QEMU cannot show (`sysret`, real ACPI) are met while the owner has no more evidence than in (c). It is the option the roadmap rejected, for the reason the roadmap gave. |

### (c) Middle: x86_64 to K7 parity now, frozen there until K10, K14 reduced to a catch-up

H2 to H13 are done now. K8 to K10 then proceed on aarch64 only, with one
rule added to their pull requests: **the shared code keeps building for both
architectures and the x86_64 boots of K0 to K7 parity stay green.** K14 shrinks
to the x86_64 halves of K8 to K10 (ring 3, `syscall`, IPC, the console
server), done once, after K10.

| | |
|---|---|
| What the owner can test, and when | M1 after H13: the banner and the boot tests of K0 to K7 on the PC's screen. Userspace on the PC waits for the reduced K14. |
| Cost in the gate | After H11, the x86_64 boots of K0 to K7 parity run on every pull request (a subset of (b)'s cost, not measured), and K8 to K10 pull requests must compile for both targets. No x86_64 ring-3 boots until K14. |
| For | The owner meets real hardware at the earliest point where it is meaningful, and the hard unknowns of the PC (firmware, ACPI, clock calibration, framebuffer, Secure Boot) are exposed while the kernel is small. K8 to K10 are not doubled: their x86_64 halves wait, as the roadmap wanted. Rework is limited by the rule above, not eliminated. |
| Against | H7 to H11 touch files K8 to K10 also touch (`threads.rs`, `memory.rs`, `board.rs`, `kernelvm`, `main.rs`), so by the roadmap's own rule (one writer per set of files) K9 waits for them, unless the owner prefers to interleave. Rework risk remains for the shared code that K8 to K10 change after the port. The rule costs every later pull request a second build. |

### Recommendation: (c)

The owner's goal is to see the system on a physical PC. (c) gets there at the
same distance as (b) and without (b)'s doubling of K8 to K10, and it exposes
the unknown parts of a real PC while the kernel is small. (a) is the cheapest
and the safest for the shared code, and is the right choice if the owner
prefers not to delay K9 for the port; its cost is that the first kernel line
on the PC comes after the longest stretch of work. If (a) is chosen, track H
below stops after H6 and H12 and H7 to H13 move after K10.

**What the owner decides when accepting:** (1) the option; (2) that the one
sentence of ADR 0004 is replaced; (3) Secure Boot off for M1 (later an
enrolled key, which is an H item if wanted); (4) the font and its licence (the owner chose Punk Mono, an Iosevka build, stated to be OFL; see "Not decided here");
(5) the reference machine and its data (research section 10); (6) whether
"installed" for M1 may mean copied to a stick or an ESP by hand; (7) whether
K9 may wait for H7 to H11 or the two interleave.

**What the owner answered (2026-12-08), when accepting:**
(1) option (c); (2) ADR 0004 loses only the sentence "Physical hardware is
not a target yet"; (3) Secure Boot off for M1; (4) Punk Mono as the font, with
its OFL licence judged compatible by the owner; (6) "installed" for M1 may mean
copied by hand to a stick or an ESP; (7) first answered "K9 waits for H7 to
H11", then **revised by the owner the same day**: K9 goes on now in track K on
aarch64 and does not wait for H7 to H11 (the owner wants the kernel able to run
programs first and the rest after); when the H items that touch kernel files
come in is open, see "Order and what runs beside what"; (5) the reference machine is QEMU `q35` with OVMF for
now, so M1 on a physical PC waits until the owner names one, and H2 starts when
there is one. The owner said the PC has a serial port or an adapter, so the
16550 console of ADR 0013 is kept as a second console beside the framebuffer.
Not yet answered: the model of the physical PC and the data research section 10
asks for.

## Track H

One item is one session, one branch and one pull request, with the rules of
`docs/roadmap.md` ("How to run a session"). "Gate" is what `scripts/check.sh`
must start to fail on. H3, H14 and H17 start with an ADR agreed before code.
**None of this goes into `docs/roadmap.md` until this ADR is accepted.**

| Item | Session | Done when (and gate addition) | Depends on |
|---|---|---|---|
| H1 | Research and this ADR | `docs/h1-pc-hardware-research.md` and ADR 0042 accepted | none |
| H2 | Reference machine survey: a read-only script that collects the data of research section 10.2 and redacts serial numbers and addresses, run by the owner on the machine, and the report | `scripts/pc-survey.sh` and `docs/h2-reference-machine.md` answer every row (processor, firmware, Secure Boot and how to change it, disk controller mode, serial, keyboard, ACPI tables as files). It fixes the choices that depend on the machine: serial or none, NVMe or AHCI or a mode to change, PS/2 or USB keyboard, x2APIC and TSC-deadline present. Where the captured ACPI tables may be stored (they can carry serial numbers) is the owner's decision. No gate | H1 (the script can start sooner) |
| H3 | ADR first: the x86_64 entry and build. Amends ADR 0013's "x86_64" section | ADR(s) accepted covering: the entry registers and CPU state (research section 2.1 lists what is read), the page-table rules (NX, write protect), `BootInfo` 1.1 with the framebuffer fields and the console kinds, the load address (higher-half link, physical placement chosen by the loader, not `0x40200000`), the target and toolchain (`x86_64-unknown-none`, `x86_64-unknown-uefi`, and the `code-model` question of research section 6.2), the `arch` selection, the ACPI reader (own crate against the `acpi` crate under MIT), the gate plan (`q35`, pflash, KVM probe with TCG fallback), the Secure Boot stance. The owner reads or supplies the UEFI and ACPI specifications for the points of research section 0.2. No gate | H1, H2 |
| H4 | Gate groundwork on x86_64 | CI installs `qemu-system-x86` and OVMF (the Ubuntu 24.04 file list checked), `check.sh` requires them, the toolchain file adds the two targets, a minimal x86_64 UEFI application built by the gate boots under `q35` with pflash and prints a line on the serial line; `/dev/kvm` is probed and TCG is the fallback. The time added to the gate is measured on CI and on the Mac, under TCG and under KVM where available, and written in the pull request. Gate: the boot fails if the line is missing | H3 |
| H5 | x86_64 bootloader and kernel stub | The bootloader builds for `x86_64-unknown-uefi` and, as in K2b, leaves boot services and enters a kernel stub through the entry of H3: memory map to `BootInfo`, RSDP and GOP fields, `EM_X86_64` ELF, a PML4 made by a host-tested builder in `bootinfo` (mutation-checked), `bootinfo::handoff` accepting `ARCH_X86_64` and the 16550 console. The stub prints `booted on x86_64` on the 16550 and halts. Gate: the banner under `q35` and OVMF; the K2b-3 refusals on x86_64 (kernel missing, address busy, unknown boot-info version) end in the bootloader's messages | H3, H4 |
| H6 | Framebuffer console | The kernel draws its log on the GOP framebuffer with the font the owner chose, for both 32-bit pixel layouts and the bit-mask format; a mode with no linear framebuffer is refused by name before boot services end; a failure after boot services is drawn too, not only written to a UART. Gate: one boot with `-serial none` whose `screendump` is compared with a host-side rendering of the same text | H5, the font decision |
| H7 | `arch` selection and x86_64 exceptions | `arch/mod.rs` chooses the architecture by `cfg` (the aarch64 gate is run before and after, unchanged); on x86_64: GDT, IDT, TSS with IST stacks for `#DF` and NMI, a report of every exception with its error code, a breakpoint that resumes, a stack overflow reported with `.bss` intact. Gate: those boots on x86_64 | H5, K8 merged |
| H8 | `kernelvm` split into a neutral walker and per-architecture descriptors | Tests first. The aarch64 boots, audits and host tests are unchanged and green; the walker, `Mapper` and `audit` have no descriptor format in them; the host tests run against a second, test-only descriptor set. No x86_64 behaviour yet | K8 merged (K8 touches `mmu.rs` and `kernelvm`, ADR 0039) |
| H9 | x86_64 kernel address space | A PML4 owned by the kernel with a canonical layout (new constants for the linear map, the windows and the image, per H3), NX on every data page, `CR0.WP`, a linear map and a device window, frames from `physmem`, the heap mapped. Gate: a write to code and a jump into data each end in a reported fault; the audit fails when a page maps the wrong frame or type; boots with two memory sizes and the image at two physical addresses (the x86_64 form of K4d) | H7, H8 |
| H10 | x86_64 interrupts and the tick | The local APIC (x2APIC when present, else xAPIC mapped uncached), the legacy PICs remapped and masked, the TSC frequency from CPUID leaf 15H or calibrated against the PIT, a 100 Hz tick by TSC-deadline or periodic mode, spurious interrupts counted; a machine with no usable reference is refused by name. No ACPI needed. Gate: every x86_64 boot counts ticks and takes one with its context live; one boot per refusal; under TCG and, where present, KVM | H9 |
| H11 | x86_64 threads (K7 parity) | The saved-state format with the x86 frame, `int`-based yield and exit, interrupt masking guard, the idle thread, thread stacks and guards; `sched/` untouched. Gate: the K7 checks (cooperative order, baton by the tick, context across a yield and a tick, stacks and guards, idle thread, a thread panic and a thread stack overflow each naming the thread) on x86_64 | H10 |
| H12 | ACPI reader | A host-tested reader (own crate, or the `acpi` crate under MIT, as H3 decides) for RSDP, XSDT, MADT, MCFG, FADT and HPET with every refusal tested (bad checksum, truncated table, a loop through the XSDT, a table past the mapped memory), run over tables captured by H2 and over QEMU's; the kernel prints what it finds. Gate: the host tests, mutation-checked, and a `q35` boot that lists the tables | H3; H5 for the kernel part |
| H13 | **M1** on the PC, by hand | The image is on a stick or an ESP as the owner decided; Secure Boot as decided; the banner and each boot-test line of H5 to H12 appear `ok` on the screen, photographed; `docs/h13-first-boot-on-a-pc.md` records the firmware, what worked, and each defect found as a new item. Not in the gate by nature, like K15 | H2, H6, H11, H12 |
| K14 | (rewritten) x86_64 parity with K8 to K10: ring 3, a `CR3` per process, `syscall` and `sysret` with a canonical-return check, IPC and capabilities, the console server for the framebuffer and the UART. Replaces "boot, serial console, exceptions, memory management and context switch" of today's K14, which H5 to H11 do | Every boot of K8 to K10 passes on x86_64; the `sysret` case is reasoned from the Intel manual and run under KVM or on the machine, because TCG does not reproduce it | K10, H11 |
| K15 | (unchanged) x86_64 under VirtualBox on a PC | The banner in a VirtualBox x86_64 guest, by hand. Can be done any time after H5 | H5 |
| H14 | ADR first: PCI/PCIe, device interrupts and DMA | ADR accepted: ECAM through MCFG, BAR sizing, MSI and MSI-X against the I/O APIC with MADT overrides, who may map a BAR and who may start DMA (the IOMMU question), the device capabilities K9 hands out. Then the kernel and a server enumerate the devices of `q35` and print them. Gate: the list for a fixed `q35` command line | K9, H12 |
| H15 | NVMe server (AHCI only if H2 shows the machine needs it) | A userspace server on D1's driver API, polled, that reads and writes sectors. Gate: a `-device nvme` image is read and written through the server; a failing command is reported; killing the server does not stop the kernel; read and write by hand on the machine | H14, K10, D1 |
| H16 | Keyboard | A PS/2 server or an xHCI and HID boot-keyboard server, as H2 says. Gate: keys sent through the QEMU monitor reach a user program. By hand on the machine | H14, K10, D1 |
| H17 | ADR first, then a persistent filesystem on a block device | ADR accepted: the on-disk format, ownership and permission bits as ADR 0007 requires, what survives a crash. Then the K12 interface over H15's server. Gate: a file created, read and deleted survives a restart of QEMU on the same disk image; permissions persist | K12, K13, H15 |
| H18 | Installer v0 | From the boot stick: partitions the PC's disk (GPT, ESP, system), copies bootloader, kernel and entries file, sets the first user's password (ADR 0007). Disk encryption stays in the roadmap's open items. Gate: an install onto a blank `-device nvme` image that then boots | H17, K13, H6, H16 |
| H19 | Native shell on the console | A user program on the framebuffer and the keyboard that speaks the deterministic command syntax of ADR 0022 against the file server, enforcing ADR 0007. Whether the S5 parser can be shared is **not known** (the intent shell is host code using `std`); the item starts by finding out and otherwise writes the smallest native subset. No model. Gate: scripted keystrokes create, list and delete files and show a permission refusal for a second user | K13, H6, H16, H17 |
| H20 | **M2** on the PC, by hand | Installed by H18 on the PC's disk and booted with the stick removed; the owner does what M2 says; `docs/h20-installed-pc.md` records it and the defects | H18, H19 |

### Order and what runs beside what

- **Now, beside K8:** H2, H3 and H12's host part touch only documents, scripts
  and a new crate. H4 touches the gate (one writer in the tooling at a time).
  H5 and H6 touch the bootloader, `bootinfo` and new kernel files only.
- **H7, H8, H9, H10, H11, in that order,** because they touch `threads.rs`,
  `memory.rs`, `board.rs`, `main.rs` and `kernelvm`. They do **not** block K9:
  the owner decided that K9 goes on now on aarch64. **Open:** where they enter
  relative to K9b, K10, K12 and K13, which touch some of the same files. The
  rule of the roadmap applies (one writer per set of files, so no two of these
  run at the same time), and the order is the owner's to set when K9 is done;
  it is not decided here.
- **Between H11 and H13:** H12's kernel part and the hand test.
- **After M1:** K9 and K10 resume on aarch64 with the rule of option (c);
  K14, then H14 to H20, as their dependencies allow. M2 needs K8 to K13 as
  well; track D (D1) gives H15 and H16 their driver API.

## Consequences

- **A second architecture lives in the tree from H4 on.** `scripts/check.sh`
  requires `qemu-system-x86_64` and OVMF, CI installs them, the toolchain file
  gains two targets, and the gate gains x86_64 boots. The single definition of
  "acceptable" (`CLAUDE.md`) stays `check.sh`. How long the gate takes after
  H4 and after H11 is **not known** and is measured, not assumed; if CI nears
  its 30-minute limit the answer is a decision of its own, not a quiet
  removal of a boot.
- **Every pull request after H11 builds for two targets**, under option (c);
  for K8 to K10 that is the cost the roadmap wanted to avoid, reduced to a
  compile and a subset of boots instead of a full port.
- **A cost nobody planned: `kernelvm` is split (H8).** It is the most
  invasive refactor of the track and is done with tests first.
- **The gate cannot prove everything.** Real ACPI, the clock on real
  silicon, `sysret`, Secure Boot with real keys, a controller in RAID mode and
  the framebuffer's real formats appear only on the PC. M1 and M2 are hand
  tests, recorded like K15, and each defect they find is a new item. This is
  also what K4e asks of aarch64.
- **Secure Boot is the owner's step, not ours:** switch it off on the
  reference machine, or enrol a key (a later item), with the risks of research
  section 2.2 in view. The owner should use a machine, or a disk, whose other
  contents they can lose.
- **The owner has to supply a machine and its data (H2),** and probably the
  two specifications the research could not read (H3).
- **ADR 0013 is amended, not replaced,** by H3, in the "Update, when K14
  starts" section it already has. `BootInfo` grows to minor version 1.1; the
  kernel's rule that a field past `size` is absent keeps older bootloaders
  working.
- **New dependencies stay GPL-2.0 compatible (ADR 0005).** Every crate named
  in the research is dual-licensed with MIT as one option, except
  `acpi_tables` (Apache-2.0 only, not usable). The font is the open
  question.

## Not decided here

These belong to the item named, so that this ADR reopens nothing:

| Question | Where |
|---|---|
| The x86_64 entry registers, page-table rules, `BootInfo` 1.1 fields, the load address and the code model | H3 |
| Own ACPI reader or the `acpi` crate under MIT; power-off by an AML scan or an interpreter | H3 (reader), a later ADR (power-off) |
| The font: the owner chose Punk Mono (Fontesk, designed by AnzenKodo and Belleve Invis, a custom build of Iosevka, a vector font) and stated that it is OFL. The upstream repository `AnzenKodo/punk`, directory `mono`, carries the SIL OFL 1.1 text (read) but no copyright line and no Reserved Font Name; the Fontesk zip itself could not be fetched (its download link redirects to an advertisement). The owner reviewed the licence and decided that OFL is compatible with this project (their decision, not verified by the author of this ADR against an outside source). H6 must vendor the OFL text next to the font and the font stays under it; the vector font is rasterised to a bitmap atlas at build time or the atlas is committed. | H6 |
| x2APIC against xAPIC, TSC-deadline against periodic, the calibration reference | H3 and H10 |
| NVMe against AHCI, PS/2 against xHCI, a serial console at all | H2's answers, then H15 and H16 |
| The on-disk filesystem format | H17 |
| An enrolled Secure Boot key or a signed Shim chain | a later item, if the owner wants it |
| Disk encryption, audio, native video, a network card | outside M1 and M2 (the roadmap's open items; D track for NICs) |
| K4d for aarch64 | unchanged; x86_64 does not wait for it |

## Open questions

- When H7 to H11 enter relative to K9b, K10, K12 and K13 (see "Order and what
  runs beside what"). The cost of waiting is the rework the options section
  describes: each kernel item done on aarch64 only is later ported by H7 to H11
  and K14.
- Which machine, and its answers (H2). The reference class of research
  section 10.1 is a hypothesis.
- Whether `/dev/kvm` is available on CI's standard runners (the sources do not
  say so outright); H4 probes it.
- Whether the default static PIE of `x86_64-unknown-none` lets a higher-half
  kernel link as the code model needs (research section 6.2, not built).
- Whether a UEFI machine may offer only `PixelBltOnly` graphics, which would
  leave it with no framebuffer console at all (research section 3.2).
