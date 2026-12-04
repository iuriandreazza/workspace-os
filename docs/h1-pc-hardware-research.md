---
title: "H1 research: a physical x86_64 PC as a target"
type: research
status: draft
created: 2026-12-04
updated: 2026-12-04
tags: [research, x86_64, hardware, uefi, acpi, apic, pci, nvme, secure-boot, testing]
---

# H1 research: a physical x86_64 PC as a target

Input to ADR 0042. Documentation only: no code was changed. The project
owner decided to install and test the system on a physical x86_64 PC, which
ADR 0004 ("Physical hardware is not a target yet") and the roadmap (K14 after
K10) did not plan. This document says, point by point, what a PC with UEFI
needs, what the repository already has, what is missing, and how much of it
could be checked against a source.

Base commit: `a0a483c` (`main`). Everything about the repository was read in
this session; everything about the outside world was read on 2026-12-04.

## 0. How to read this document, and what could not be read

### 0.1 Evidence tags

Every external claim carries one tag, because the way a page was read decides
how far it can be trusted.

| Tag | Meaning |
|---|---|
| `[raw]` | The text was read as text: a PDF converted with `pdftotext`, or a source file fetched as is. |
| `[summary]` | Read through a fetch tool that returns a summary written by a small model, not the page. Wording and details may be wrong. Check before quoting. |
| `[secondary]` | Not the specification: reference code, a vendor or community page, a search-result excerpt. |
| `[inference]` | The author's reasoning from the cited text. The source does not say it. |
| `[measured]` | Measured on the development machine in this session (section 13). |
| `[repo]` | Read in this repository at `a0a483c`. |

Research was done by delegated readers; I read their reports and re-checked
the repository facts myself. The tags are theirs, kept as reported. A claim
tagged `[summary]` was not read by anyone as text.

### 0.2 What could not be read (the first limit of this study)

**The UEFI specification and the ACPI specification were not read.**
`uefi.org` answered HTTP 403 to every automated request (the fetch tool,
`curl`, the browser pane); one attempt through a web archive was refused by
the permission system and was not retried. So no sentence of either
specification was read. What each would settle:

| Specification | Claims that stay open without it |
|---|---|
| UEFI | the processor state when an x64 application starts and when `ExitBootServices` returns (long mode, identity-mapped paging, interrupts on or off, SSE state, stack size); whether the GOP framebuffer stays valid after `ExitBootServices`; what `FrameBufferBase` means for `PixelBltOnly`; that `LoadImage` returns `EFI_SECURITY_VIOLATION` for an unauthorised image; whether firmware in Setup Mode runs an unsigned binary; the removable-media default path and the FAT requirement; `SetVirtualAddressMap` constraints |
| ACPI | the checksum rules; ACPI Reclaim against NVS; that the OS need not parse AML for MADT, MCFG, HPET and FADT; the `LapicFlags` bits; the `ISA IRQ0 → GSI 2` convention; the PM timer width; the S5 sleep-type rules and `_PTS` |

Structure layouts were read instead from reference code: edk2 headers (the
UEFI and ACPI structures it implements) and the ACPICA headers (BSD-3-Clause
or GPL-2.0-only), both `[raw]`. They agree with what the specifications are
generally taken to say, but they are not the specification.

Other pages that were refused or timed out: `wiki.osdev.org` (403), the AMD
APM (an old third-party copy was read, and it is silent on the points that
matter), the Microsoft x64 ABI, SPCR and DBG2 pages, the PCI-SIG
specification (never attempted, paywalled), the AHCI and xHCI specifications
(behind an Intel licence agreement according to search results), and the FSF
licence list (so no licence compatibility below is the FSF's own statement).

The complete list is in section 12.

## 1. What is aarch64-specific and what is already neutral

This is the starting point of every other section. It was found by reading and
by `rg` over the files below; line counts are `wc -l` `[repo]`.

### 1.1 Already neutral (builds and tests on the host, no architecture words)

| Crate or file | What it is | Note |
|---|---|---|
| `physmem/` (827 lines) | bitmap frame allocator (ADR 0012) | fed by regions, not by the device tree |
| `kernelheap/` (837 lines, with its tests) | heap allocator (ADR 0029) | the kernel's `heap.rs` uses `arch::IrqGuard` and `arch::mmu` only to lock and map |
| `sched/` (618 lines) | thread table, ready set, `Policy`, `RoundRobin` (ADR 0037) | "no architecture code and no `unsafe`" |
| `devicetree/` (1519 lines) | device tree reader (ADR 0010) | not needed on a PC; stays for aarch64 |
| `bootinfo/src/{memmap,config,menu,initrd}.rs` | EFI memory map conversion (Limine's table), boot entries file, menu, initrd checks | `rg` found no aarch64 word in them; not read line by line |
| `intent-shell/`, `boot-model/`, `eval/` | host-side | no kernel involved |

### 1.2 aarch64-specific, with the x86_64 counterpart it needs

| Where | What is aarch64 | Counterpart on a PC |
|---|---|---|
| `kernel/src/arch/mod.rs` | `mod aarch64;` with no `cfg`: one flat re-exported API (`TrapFrame`, `IrqGuard`, `yield_now`, `mmu`, `timer`, …) | the seam already exists; it needs a `cfg` choice and a second module |
| `kernel/src/arch/aarch64/` (2712 lines: `boot.s` 569, `mmu.rs` 855, `exceptions.rs` 424, `exceptions.s` 290, `mod.rs` 290, `timer.rs` 91, `gic_cpu.rs` 102, `link.ld` 91) | EL entry and drops, MAIR/TCR/SCTLR, TTBR0/TTBR1, VBAR, GIC CPU interface, generic timer | an `arch/x86_64/` of comparable size: entry, GDT/IDT/TSS, paging, LAPIC, `syscall` |
| `kernel/src/drivers/` | PL011, GICv2, GICv3 | NS16550 over port I/O, LAPIC, IOAPIC |
| `kernel/src/interrupts.rs` (421) | GIC choice, timer PPI, tick at 100 Hz (ADR 0035) | LAPIC and a calibrated tick |
| `kernel/src/board.rs` (612) | everything is read from the device tree (`arm,pl011`, `arm,gic-v3`, `arm,armv8-timer`); console base stored as one `usize` | ACPI and `BootInfo` instead of a device tree; a framebuffer |
| `kernel/src/threads.rs` (268) | `TrapFrame`, `SVC_YIELD`/`SVC_EXIT`, asserts `current_el() == 1` | the same design with the x86 frame |
| `kernel/src/main.rs`, `log.rs` | `kernel_main(handoff, entered_by_bootloader, x2|x3, entered_at_el3)`; the banner and a log line print `aarch64` and `EL{n}` | a different entry signature and banner |
| `kernelvm/` (2414 lines) | descriptors in the aarch64 format (`VALID`, `AP`, `AttrIndx`, `UXN`/`PXN`, `TCR` values), `T0SZ`/`T1SZ`, two roots | a second descriptor format; the walker, `Mapper` and `audit` logic is generic in shape (inference: not read to the last line) |
| `kernelvm` constants | `UPPER_BASE = 0xffff_0000_0000_0000`, `LINEAR_SPAN = 128 TiB`, `KERNEL_OFFSET = 0xffff_ff80_0000_0000` | see section 6: these are not valid x86_64 addresses |
| `bootinfo/src/handoff.rs` | refuses any `arch` but aarch64 and any console but PL011 (`usable_console`) | accept `ARCH_X86_64`, `CONSOLE_NS16550_PORT` (3, already reserved by ADR 0013) and a framebuffer |
| `bootinfo/src/elf.rs`, `pe.rs`, `paging.rs` | `EM_AARCH64`; PE machine check for aarch64; the identity map in aarch64 descriptors | `EM_X86_64`, the x86 machine value (`pe.rs` already knows `0x8664` to refuse it), an x86 page-table builder |
| `bootloader/src/cpu.rs` (302) | `CurrentEL`, `MAIR_EL1`, `TCR_EL1`, cache maintenance, `eret` to EL1 | `CR0`/`CR3`/`CR4`/`EFER`, `lgdt`, a `jmp` |
| `bootloader/src/main.rs` (655), `ui.rs` | finds the console through the device tree (`PL011_COMPATIBLE`), prints "console PL011 at …", **stops on ACPI-only firmware**; after `ExitBootServices` the only voice left is `fail_on_uart` | on a PC the firmware is ACPI-only `[inference]`; a post-exit failure needs a framebuffer path as well |
| `.cargo/config.toml`, `rust-toolchain.toml` | default target `aarch64-unknown-none-softfloat`, runner `qemu-system-aarch64 -machine virt` | a second target, `x86_64-unknown-none`, and `x86_64-unknown-uefi` |
| `scripts/check.sh`, `scripts/boot-smoke-test.sh` (1896 lines), `.github/workflows/ci.yml` | require `qemu-system-aarch64`; CI installs `qemu-system-arm qemu-efi-aarch64`; every boot is `-machine virt` | `qemu-system-x86_64` and OVMF in the gate and in CI |
| ADR 0013 | the entry registers `x0`/`x1`, the EL1 state, the fixed `0x40200000` | its own "Update, when K14 starts" section: an amendment with the x86 registers and page-table rules |

### 1.3 What the handoff already anticipates for x86_64 `[repo]`

ADR 0013 reserves `arch = 2`, `console_kind = 3` (NS16550 over port I/O),
`boot_cpu` as the APIC ID, the `rsdp` pointer, and says "No framebuffer yet.
The structure grows by a minor version when K2e needs one." It also says the
x86_64 processor state is "not implemented now" and that K14 amends it. The
memory map kinds follow Limine's numbering, which is what a PC needs as well.

## 2. Entry: bootloader, Secure Boot, processor state, long mode

### 2.1 What a PC with UEFI needs

A UEFI 64-bit PC starts our code as a PE32+ application for the `x86_64`
machine type, in long mode, with the firmware's page tables.

- **Targets.** `x86_64-unknown-uefi` is Tier 2 (no host tools), `no_std`
  supported, produces `.efi` with the Windows ABI, so entry points need
  `extern "efiapi"` (`[summary]` rustc book). `x86_64-unknown-none` is Tier 2
  and its target spec was printed with the local `rustc` `[raw]`:
  `+soft-float` with SSE, AVX and MMX disabled, `disable-redzone`,
  `code-model = kernel`, `panic = abort`, inline stack probes, static PIE by
  default, `rust-lld`. The target exists in the pinned toolchain 1.100.0
  (`rustc --print target-list`) `[measured]`. This is the x86 form of the
  project rule "soft-float, no FP or SIMD in the kernel".
- **UEFI crates.** `uefi` 0.41.0 is `MIT OR Apache-2.0`; `r-efi` 7.2.0 is
  `MIT OR Apache-2.0 OR LGPL-2.1-or-later` (crates.io API, `[raw]`). Both are
  already in the aarch64 bootloader's dependency family (ADR 0013, "Findings
  of K2b-2").
- **State at application entry and after `ExitBootServices`.** Not read from
  the specification (section 0.2). What was read: Limine's protocol (the
  reference ADR 0008 names) states the state it gives a kernel on x86-64
  `[raw]`: `CR0` with PE, WP and PG; `CR4.PAE`; `EFER` with LME, LMA and NXE
  where NX exists; `IF` clear; its own GDT (`CS = 0x28`, data `0x30`); no
  usable IDT; a stack of at least 64 KiB; the kernel at or above
  `0xffffffff80000000`; the legacy 8259 masked; boot services exited.
  Limine's text says nothing about SSE or x87 state at entry `[raw]`.
  `uefi-rs` says that after `ExitBootServices` every protocol is invalid,
  including the text console, and the pool allocator is unusable
  (`[secondary]`, source of `uefi/src/boot.rs`).
- **The `ExitBootServices` retry.** Linux's EFI stub and `uefi-rs` both call
  `GetMemoryMap`, then `ExitBootServices` with the map key, and on
  `EFI_INVALID_PARAMETER` fetch the map again and retry once; Linux's comment
  attributes this to UEFI 2.6 §6.4 (`[secondary]`, raw Linux source). The
  repository's bootloader already does this on aarch64 `[repo]`.
- **Long mode and paging.** x86_64 has no "MMU off" entry: paging is on at
  entry. Intel SDM Vol 3A (Sept 2026 edition) `[raw]`: 4-level paging needs
  `CR0.PG`, `CR0.PE`, `CR4.PAE` and `EFER.LME`; execute-disable needs
  `EFER.NXE` (bit 63 of an entry is reserved when `NXE = 0`; NX is reported
  by `CPUID.80000001H:EDX[20]`); with `CR0.WP = 0` supervisor writes ignore
  read-only pages; addresses must be canonical (bits 63:47 equal under 4-level
  paging). This is what ADR 0013 meant by "x86_64 (K14) cannot run in long
  mode with paging off, so the CPU state at entry cannot be identical on both
  architectures". Following the aarch64 pattern (the bootloader builds its own
  tables rather than reuse firmware memory), the loader builds a PML4 with NX
  and write-protect set `[inference]`.

### 2.2 Secure Boot: what happens to an unsigned binary

Read: `[secondary]`/`[summary]` only (Rod Smith's pages, Microsoft's signing
requirements, edk2 headers), because the specification was not readable.

- The key model: PK (one), KEK (signs updates to db and dbx), db (allowed
  keys and hashes), dbx (revoked, wins over db). Setup Mode (no PK) allows
  changing all keys; entering it is done in the firmware setup, not from the
  OS (`[summary]`).
- edk2 defines `EFI_SECURITY_VIOLATION` (`RETURN_SECURITY_VIOLATION =
  ENCODE_ERROR(26)`) `[raw]`. That `LoadImage` returns it for an image not
  authorised by db is the standard behaviour but **no source read says so**.
  A self-signed or unsigned binary is therefore expected to be refused by
  firmware with Secure Boot enforcing, and to run only after its signing
  certificate or its hash is in db (`[summary]`).
- Owner-side routes (`[summary]`): turn Secure Boot off in the firmware setup
  (location varies; some firmware asks for a confirmation at the next boot);
  or enrol one's own key (clear keys to enter Setup Mode, add a certificate,
  sign with `sbsign`) or the binary's hash; or a Shim/MOK chain (needs a
  Shim signed by Microsoft). `sbctl` and the labels "Custom key mode" were
  not found in any source read.
- Microsoft signing: Microsoft's own page says the third-party signing
  service may refuse any submission, accepts only release code for public
  products needed for interoperability, tells organisation-specific software
  to use the owner's key in db instead, excludes GPLv3 code (it says nothing
  about GPL-2.0), and asks for an EV certificate, an SBOM, an independent
  security audit at least every 12 months, and a Shim of version 15.8 or later
  approved by the shim review board (`[summary]`, updated 2025-10-15).
  Conclusion `[inference]`: this project cannot get a direct Microsoft
  signature; the realistic routes are Secure Boot off, an owner-enrolled key
  or hash, or later a signed Shim chain.
- **Risk to say to the owner** `[inference]`, no source read: changing the
  Secure Boot state or the boot order on a machine that also runs another
  operating system can have consequences for that system (for example disk
  encryption that ties its key to the boot state). Use a machine, or at
  least a disk, that holds nothing the owner cannot reinstall.

### 2.3 What the project has and what is missing

Has: a UEFI bootloader with menu, ELF and PE checks, EFI memory map
conversion, `BootInfo`, entries file (ADRs 0008, 0013, 0025). Missing: an
`x86_64-unknown-uefi` build of all of it, an x86 page-table builder and entry
jump (`cpu.rs`/`paging.rs` equivalents), `EM_X86_64`/PE-x86 acceptance, the
ADR 0013 amendment (registers, page-table rules, framebuffer fields), and a
decision on Secure Boot (off, or an enrolment procedure in
`docs/booting-the-image.md`).

## 3. Console: 16550 serial and the firmware framebuffer

### 3.1 Serial

- The 16550 is the NS16550 of ADR 0013 (`console_kind` 2 over MMIO, 3 over
  port I/O), already reserved. The register map and "COM1 at port `0x3F8`,
  IRQ 4" were **not read from a specification**; they are widely known and
  consistent with Linux's `earlycon=uart8250,io,0x<addr>` form (`[summary]`).
- Where firmware says the port is: ACPI SPCR (and DBG2). ACPICA header
  `[raw]`: SPCR holds an interface type and a Generic Address Structure base
  (zero when redirection is disabled); DBG2 port subtype `0x0000`/`0x0001`/
  `0x0012` are 16550 variants. A Microsoft page shows COM1 as an I/O-space
  GAS at `0x3F8` (`[secondary]`, search excerpt only). QEMU's x86 ACPI builder
  source does not emit SPCR (`[raw]`, `acpi-build.c`); what OVMF adds was not
  read.
- Which PCs still have a port: `[secondary]` and partial.
  - Desktop boards put 16550 ports on a separate Super I/O chip and many
    have only a header or none at all (Wikipedia excerpt; two forum posts of
    users about specific boards).
  - Intel LPSS UARTs are PCI devices with a memory-mapped BAR0
    (`8250_lpss.c`, `[raw]`); AMD ACPI ids `AMD0020`/`AMDI0020`/`AMDI0021`/
    `AMDI0022` bind to the DesignWare 8250 driver (`8250_dw.c`, `[raw]`). The
    files do not say which products have them. Whether they are 16550-register
    compatible is not stated in what was read.
  - Intel AMT Serial-over-LAN exists (`[secondary]`); whether a given PC's
    firmware presents it as an I/O-port UART was not verified.
  - **No source was found** for the claim that laptops have no serial port.
    That is common knowledge, not evidence read here.
- Consequence `[inference]`: serial is a good debugging channel and the one
  the gate reads, but it cannot be assumed on the owner's machine. The owner
  must say whether a port exists (section 10).

### 3.2 Framebuffer (GOP) and which one shows the boot with no serial

- GOP structures, from the edk2 header `[raw]`: pixel formats
  `PixelRedGreenBlueReserved8BitPerColor`, `PixelBlueGreenRedReserved8BitPerColor`,
  `PixelBitMask` and `PixelBltOnly`; `PixelsPerScanLine` is the row stride and
  can exceed the horizontal resolution; `FrameBufferBase` and
  `FrameBufferSize` describe the linear buffer. `PixelBltOnly` means the mode
  has no linear framebuffer: a kernel cannot draw into it and the bootloader
  has to choose another mode before leaving boot services, or the machine has
  no framebuffer console. What `FrameBufferBase` holds in that case is not
  documented in what was read.
- After `ExitBootServices`: the edk2 driver writers' guide says GOP services
  are gone but `FrameBufferBase` can still be used to update the display
  until a native driver loads (`[secondary]`). The specification was not
  readable (0.2); search excerpts say the specification does not guarantee it
  (not opened). Limine reads the framebuffer before leaving and keeps writing
  to the memory afterwards, mapped write-combining through `PAT[5]`
  (`[raw]`). That is the practice to follow, labelled as practice and not as a
  guarantee.
- A kernel text console needs a bitmap font. PSF1 (8 pixels wide, 256 or 512
  glyphs, magic `0x36 0x04`) and PSF2 (32-byte header, magic `0x72 0xB5 0x4A
  0x86`) are simple (`[summary]`, Brouwer's description). **Licence of the
  font is a decision for the owner**: Terminus is SIL OFL 1.1 (its build
  scripts GPL-2.0-or-later); GNU Unifont's fonts are GPL-2.0-or-later with a
  font-embedding exception, and OFL 1.1 as well since version 13.0.04
  (`[summary]`). Whether OFL text may be embedded in a GPL-2.0-only kernel
  image was **not verified** (the FSF list was unreadable). Options: Unifont
  under GPL-2.0, OFL font with the owner's licence review (ADR 0005 already
  asks for one for model weights), or a font drawn for the project. **The owner chose Punk Mono** (Fontesk page `[summary]`: designed by AnzenKodo and Belleve Invis, "a custom build of Iosevka", so a vector font by `[inference]`) and stated that it is OFL. The Fontesk page gives only the label "Free for commercial use"; its download link redirects to an advertisement, not to the zip. The upstream repository `AnzenKodo/punk`, directory `mono` (TTF files, `[raw]`), holds the SIL OFL 1.1 text (`[raw]`), with no copyright line and no Reserved Font Name stated. Regular weight was rendered at 16 and 20 px on the host (`[measured]`). A vector font needs a rasterisation step into a bitmap atlas (at build time, or a committed atlas) before the kernel can copy pixels.
- Write-combining for the framebuffer needs a PAT entry set to WC; with the
  power-up PAT there is no WC encoding (Intel SDM Vol 3A, `[raw]`;
  `[inference]` for the consequence). A kernel can also leave the buffer
  write-back or uncached and accept slow drawing, which is acceptable for a
  banner and a log.
- VGA text mode: not available under UEFI-only boot; no source read says so.
  Intel announced the end of CSM support (legacy BIOS) on client platforms
  (`[secondary]`, 2017 news). ADR 0008 chose UEFI-only already.

### 3.3 Which of the two shows the boot on a machine without a serial port

Only the framebuffer. The bootloader's text (menu and log) already reaches the
screen through the firmware's text console, which the aarch64 bootloader uses
today (`ui.rs`, `with_stdout`). **The kernel has no such console after
`ExitBootServices`**: ADR 0013 has "No framebuffer yet". So the banner and
the boot-test lines of the kernel appear on the screen only if the kernel
draws them, which needs the GOP fields in `BootInfo` (minor version 1.1), a
font and a write routine. A failure after `ExitBootServices` must also have a
way out on such a machine: today `fail_on_uart` writes to the UART and then
waits; with no UART the machine would just freeze. The gate cannot see a
screen by reading the serial line; QEMU's monitor `screendump <file>` writes
a PPM (`[summary]`) and `-serial none` lets QEMU emulate a PC without a
serial port (`[summary]`), so one boot of the gate can check text drawn on the
framebuffer `[inference]`. GOP under OVMF with the standard VGA was not
confirmed by a source.

## 4. Discovery: ACPI instead of the device tree

A PC does not publish a device tree `[inference]`; ADR 0013 already records
that the bootloader refuses ACPI-only firmware today and that the kernel
"cannot boot on a machine whose firmware offers only ACPI until it has an ACPI
reader". On x86_64 that sentence becomes the rule.

### 4.1 Tables and what each is for

| Table | Where found | Structure read from | What the kernel needs it for |
|---|---|---|---|
| RSDP | EFI configuration table entry with `EFI_ACPI_20_TABLE_GUID = 8868e871-e4f1-11d3-bc22-0080c73c8881` (edk2 `Acpi.h`, `[raw]`); already carried as `BootInfo.rsdp` | ACPICA `actbl.h` `[raw]`: signature, checksum, OEM id, revision, `RsdtPhysicalAddress`, `Length`, `XsdtPhysicalAddress`, extended checksum | the way to XSDT |
| XSDT and every table header | pointed to by the RSDP | 36-byte header: signature, length, revision, checksum, OEM ids (`[raw]`) | iterate tables |
| MADT (`APIC`) | XSDT | ACPICA `actbl2.h` `[raw]`: local APIC address, flags (bit 0 `PCAT_COMPAT`: dual 8259 present), entries: Local APIC (type 0), I/O APIC (1: id, address, GSI base), Interrupt Source Override (2: bus, source IRQ, GSI, flags with polarity bits 0–1 and trigger bits 2–3), NMI (3, 4), Local APIC Address Override (5), Local x2APIC (9), Local x2APIC NMI (10) | the CPU list (APIC ids, for SMP), the I/O APIC address and GSI base, ISA remaps; **not needed for the tick** (section 5) |
| MCFG | XSDT | ACPICA: 8 reserved bytes, then 16-byte entries (base, segment, start bus, end bus). Linux docs: MCFG is the static table for non-hot-pluggable host bridges, the base corresponds to bus 0 (`[secondary]`) | PCIe configuration space by memory-mapped access (ECAM) |
| HPET | XSDT | ACPICA `actbl1.h` `[raw]`: id, base as a Generic Address Structure, sequence, minimum tick, flags | a reference clock for calibration |
| FADT | XSDT | ACPICA `actbl.h`: SCI interrupt, PM1a/PM1b control blocks, reset register and value, boot flags `IAPC_BOOT_ARCH` (bit 0 legacy devices, bit 1 8042, bit 2 no VGA, bit 3 no MSI, bit 4 no ASPM, bit 5 no CMOS RTC), flags (bit 10 reset register supported, bit 20 hardware-reduced) | reset, power-off, whether a PS/2 controller is declared |
| SPCR, DBG2 | XSDT, if present | section 3.1 | the firmware's name for a serial port |
| DSDT | FADT | AML, not a fixed structure | only for the S5 sleep type, see below |

**Minimum to reach interrupts and a clock: none of them** `[inference]`. The
local APIC is found through the `IA32_APIC_BASE` MSR (default `0xFEE00000`,
mapped uncached) and a LAPIC timer interrupt is local to the core (Intel SDM
Vol 3A, `[raw]`), so the equivalent of K6 (a tick) needs no ACPI at all. ACPI
becomes necessary the moment a device raises an interrupt (the I/O APIC
address and the ISA overrides come from the MADT), when more than one core
runs, and for PCIe (MCFG). The reader for K6 parity can therefore wait, and
the first reader is read-only reporting, which is what the owner's machine
needs.

### 4.2 Power-off, reset and AML

Reset can use the FADT reset register (`RESET_REG_SUP`). Power-off (S5) needs
the sleep-type values that live in the DSDT's `\_S5` object, which is AML
(`[secondary]`: osdev excerpts, a Hurd mail quoting ACPI 5.0 §7.3.4, iPXE).
iPXE's `acpipwr.c` (GPL-2.0-or-later) copes without an interpreter by
scanning DSDT and SSDTs for the four bytes `_S5_`, skipping the package
header and the AML prefix bytes (`[raw]`); its authors call it a fragile
heuristic. Hard-coding the value is wrong on real hardware: one laptop used 7,
and QEMU's own value changed over time (a 2018 mail says 5; current QEMU
`build_dsdt` emits 0, read through a summariser). The spec's `_PTS` step
needs AML too (`[secondary]`, excerpt). For this project: powering off is
not in either milestone; a running system can stop at "it is safe to remove
power" until a decision (an AML interpreter, the `acpi` crate's `aml` feature
under its MIT option, or the scan) is taken in its own ADR.

### 4.3 Reference code and licences

| Project | Licence as stated in its repository | Use |
|---|---|---|
| ACPICA headers | `BSD-3-Clause OR GPL-2.0-only` (SPDX header, `[raw]`) | the layouts above; compatible with ADR 0005 by the GPL-2.0-only option |
| rust-osdev/`acpi` | `Apache-2.0 OR MIT`, `#![no_std]`, most API behind the default `alloc` feature, AML interpreter behind the `aml` feature (`[raw]`) | usable under MIT (ADR 0005 already reads dual MIT/Apache crates under MIT) |
| rust-vmm/`acpi_tables` | `Apache-2.0` only, generation not parsing, archived (`[raw]`) | not usable (Apache-2.0 alone is not compatible with GPL-2.0-only, per the Apache Software Foundation page, `[summary]`) |
| `uefi-rs` | `Apache-2.0 OR MIT`, `no_std` (`[raw]`) | already used |

ADR 0010 chose "a small reader of our own" for the device tree because the
blob is untrusted input. ACPI tables are equally untrusted and the README of
the `acpi` crate warns that firmware often ships out-of-spec tables
(`[raw]`). The choice (own crate for RSDP, XSDT, MADT, MCFG, FADT, HPET,
tested with tables captured from the owner's machine, against the `acpi`
crate under MIT) belongs to the H item that builds it; this document only
records that both are licence-feasible.

## 5. Interrupts and time

### 5.1 What K6 did on aarch64

ADR 0035: find the GICv2 or GICv3 in the device tree, never assume the
firmware left reset state, set up the boot core only, take the virtual
timer's interrupt at 100 Hz, refuse a controller the kernel does not know,
and a zero counter frequency, by name.

### 5.2 The x86_64 equivalents (Intel SDM Vol 3A ch. 13, `[raw]`)

| aarch64 (ADR 0035) | x86_64 |
|---|---|
| distributor and CPU interface | **local APIC** per core, plus an **I/O APIC** for device interrupts |
| GIC in the device tree | local APIC at `IA32_APIC_BASE` (MSR `1BH`, bit 11 enable, bit 8 BSP; reset base `FEE00000H`, must be mapped strong-uncacheable); I/O APIC address from the MADT (default `FEC00000H`) |
| (none) | **x2APIC** mode, if `CPUID.01H:ECX[21]`: enable bits 11 and 10 of `IA32_APIC_BASE`; registers become MSRs `800H`–`8FFH` (`800H + offset >> 4`); EOI is a write of 0 to `80BH`; no MMIO mapping is needed, which drops the uncached-mapping requirement for the local APIC |
| end of interrupt `ICC_EOIR` | a write to the EOI register before `iret`, for every interrupt except NMI, SMI, INIT, ExtINT; the spurious vector returns without EOI |
| generic timer virtual timer, PPI 27 | the local APIC timer: LVT entry 320H with modes one-shot, periodic, or **TSC-deadline** (`CPUID.01H:ECX[24]`, MSR `6E0H`, one interrupt per write, so a periodic tick re-arms each time); divide register `3E0H`; `CPUID.06H:EAX[2]` (ARAT) says whether it stops in deep C-states |
| counter frequency from the timer node, zero refused | the TSC rate, which has to be found (below); zero or unknown refused |
| the 8259 does not exist | the **legacy 8259s must be remapped to vectors ≥ 32 and masked** before APIC use (Linux writes ICW1–ICW4 then `0xFF` to ports `0x21` and `0xA1`, `[raw]`); Limine states it hands the kernel the PIC masked (`[raw]`) |

The I/O APIC (register window `IOREGSEL`/`IOWIN`, 24 redirection entries of
64 bits starting at index `10H`, entry bits for vector, delivery mode,
polarity, trigger, mask, destination; Intel 82093AA datasheet, `[raw]`) is
not needed for the tick, only for the first device interrupt.

### 5.3 Clocks and calibration

- **TSC.** `RDTSC` is not serialising. **Invariant TSC**: `CPUID.80000007H:EDX[8]`
  (constant rate in all P-, C- and T-states). Source: SDM Vol 3B §20.17
  `[raw]`.
- **Frequency from CPUID.** Leaf `15H` gives `EAX` denominator, `EBX`
  numerator, `ECX` crystal frequency in Hz; zero means not enumerated;
  TSC = crystal × `EBX` / `EAX` (SDM Vol 1, `[raw]`). Leaf `16H` gives MHz
  values the SDM says are processor specification and "should not be used"
  for anything but display. Linux's workarounds (`[raw]`, `tsc.c`): it only
  trusts leaf 15H on Intel, hard-codes 25 MHz for one Atom-class part when
  `ECX` is zero, derives the crystal from leaf 16H for Skylake-class parts,
  and otherwise falls back to calibrating.
- **References to calibrate against.** PIT at 1,193,182 Hz (Linux uses
  channel 2 with a 10 ms or 50 ms latch and checks the loop for disturbed
  samples); HPET (`COUNTER_CLK_PERIOD` in femtoseconds at offset 0 bits
  63:32, at most 100 ns, so ≥ 10 MHz; main counter at `0F0H`; SDM-side spec:
  IA-PC HPET 1.0a `[raw]`); the ACPI PM timer at 3,579,545 Hz (width not
  verified). The Linux method for the APIC timer: divide by 16, count against
  a reference for `HZ/10` ticks, cross-check with the PM timer, and skip all of
  it when TSC-deadline exists.
- **Method for this project** `[inference]`: use leaf 15H when its three
  fields are non-zero; otherwise calibrate the TSC against the PIT (always
  there under QEMU) or the HPET; arm the tick by TSC-deadline when
  advertised, else by the LAPIC timer in periodic mode calibrated against the
  same reference. Refuse, by name, a machine with neither a usable
  calibration nor an invariant TSC, as ADR 0035 refuses a zero frequency.
- **What the aarch64 boot-from-firmware lesson transfers:** do not assume the
  reset state. Firmware may leave the LAPIC timer, HPET legacy-replacement
  routing or an SMI source running after `ExitBootServices` `[inference]`;
  ADR 0035's "the controller's state is never assumed to be the reset state"
  applies unchanged.
- **Not verified:** whether QEMU TCG reports leaf 15H or the invariant-TSC
  bit; the Intel 8254 datasheet; the IMCR (ports `22H`/`23H`); AMD-specific
  differences in APIC and TSC-deadline.

## 6. Memory

### 6.1 What is reusable as is

- **UEFI memory map to `BootInfo`.** `bootinfo::memmap` converts EFI types
  to Limine's kinds (ConventionalMemory → Usable; loader and boot-services
  types → BootloaderReclaimable; runtime types → ReservedMapped; ACPI
  reclaim and NVS keep their kinds; everything else Reserved). The edk2
  `EFI_MEMORY_TYPE` enum `[raw]` has types the table folds into Reserved:
  `PersistentMemory` and `UnacceptedMemoryType` among them. Treating those as
  Reserved is safe (nothing is lost but memory); a PC with persistent memory
  or a confidential-computing guest is not a target.
- **`physmem/`** is fed by regions and needs no change.
- **`kernelheap/`** needs no change. **`sched/`** needs no change.

### 6.2 What is not reusable as it is

- **`kernelvm`'s constants are not valid x86_64 addresses.**
  - `UPPER_BASE = 0xffff_0000_0000_0000` has bit 47 clear and bits 63:48 set,
    so it is **non-canonical under 4-level paging** (SDM: bits 63:47 must be
    equal) `[raw]` + `[repo]`.
  - The upper half of a 4-level address space is 128 TiB
    (`0xffff800000000000` upward), so `LINEAR_SPAN = 128 TiB` for the linear
    map alone cannot fit next to the kernel windows (device, thread stacks,
    heap) that ADRs 0019, 0029, 0033 and 0037 place in the last 512 GiB.
    Linux's 4-level layout puts the direct map at `ffff888000000000` (64 TiB)
    and the kernel text at `ffffffff80000000` (`[summary]`).
  - `KERNEL_OFFSET + 0x40200000` is below `0xffffffff80000000`. The
    `x86_64-unknown-none` target uses `code-model = kernel`, which keeps code
    and data in the top 2 GiB (GCC's `-mcmodel=kernel` text says "the
    negative 2 GB", `[summary]`). Whether the target's default static PIE
    avoids the constraint was not checked by a build. **Open question for the
    H item that ports the MMU**, not decided here.
- **Descriptor format.** x86_64 has one format for all levels with a PS bit
  for large pages: P, R/W, U/S, PWT, PCD, A, D, PS or PAT, G, bit 63 XD
  (reserved when `EFER.NXE = 0`); memory type through PAT and MTRRs; one
  `CR3` and an upper half defined by sign extension, not two translation
  registers (SDM Vol 3A ch. 5 and 14, `[raw]`). `kernelvm`'s `Mapper`,
  `translate`, `audit` and `Expectation` would be split into a neutral
  walker and per-architecture descriptors, with tests before the refactor
  (the user rule "tests before refactoring").
- **W^X.** aarch64 uses `SCTLR_EL1.WXN` plus `PXN`/`UXN` (ADR 0019); x86_64
  needs `EFER.NXE = 1`, XD on every data page, `CR0.WP = 1` (otherwise
  supervisor writes ignore read-only pages) and optionally SMEP/SMAP/UMIP
  (CR4 bits 20, 21, 11) `[raw]`.
- **TLB.** `INVLPG`, a `CR3` write, `INVPCID`; PCID (12 bits in `CR3`, needs
  `CR4.PCIDE`) corresponds to ASIDs; **no hardware broadcast**: SMP shootdown
  is IPIs, software-coordinated (SDM Vol 3A §5.10, `[raw]`). aarch64 TLBI
  broadcasts in the inner-shareable domain `[inference, not read here]`.
- **Memory types and MMIO.** The local APIC page must be uncached; the
  framebuffer wants write-combining (section 3.2); `PAT` has a power-up
  default that has no WC entry `[raw]`.

### 6.3 Load address and K4d

ADR 0013 fixes the kernel at `0x40200000` and K4d (`next`) lifts it. On a PC
RAM does not start at `0x40000000` and the first megabyte has legacy uses
(real-mode vectors, the AP start page must be below 1 MiB, `[raw]` SDM MP
init). Long mode needs paging at entry anyway, so the x86 loader necessarily
builds page tables (section 2.1); linking the kernel at a higher-half virtual
address and letting the loader choose the physical placement is natural on
this architecture and is what Limine does (`[raw]`: kernel at or above
`0xffffffff80000000`, image physically contiguous, one uniform offset). The
fixed physical address of ADR 0013 should **not** be carried over to x86_64;
K4d on aarch64 and the x86 placement can be designed independently, and the
x86 side does not wait for K4d.

## 7. Exceptions, context switch and system calls

Intel SDM `[raw]` unless marked.

| Topic | aarch64 as the ADRs have it | x86_64 |
|---|---|---|
| Vectors | `VBAR_EL1` table of 16 entries by origin and kind | **IDT**: 16-byte gates (offset, selector, IST index, type/DPL/P); vectors 0–31 reserved for exceptions (`#DF` = 8, `#PF` = 14, `#GP` = 13, `#BP` = 3, NMI = 2); error code pushed for 8, 10–14, 17, 21 |
| What the hardware saves | syndrome and return address in registers (`ESR`, `ELR`, `SPSR`) | the CPU **always** pushes SS, RSP, RFLAGS, CS, RIP (plus an error code) on a stack, even without a privilege change; RSP aligned to 16 first |
| Separate exception stack (ADR 0026) | the vector entry swaps `SP` through `TPIDR_EL1` and `add/sub` tricks, with a guard page | **TSS** (`RSP0` for ring 3 → 0; **IST1–IST7** a gate may name, the CPU switches stack unconditionally); IST is what makes a stack-overflow `#DF` reportable. Linux gives `#DF`, NMI, `#DB`, `#MC` their own IST stacks and treats same-stack re-entry as unsupported (`[summary]`) |
| Stack overflow | guard page → data abort → handler on its own stack → report | guard page → `#PF` pushed on the same bad stack → classified as `#DF` (SDM exception class table) `[inference]` → with an IST entry the handler runs on a good stack |
| Saved thread state (ADR 0037) | 304-byte `TrapFrame`: `x0`–`x30`, `SP_EL0`, `ELR`, `SPSR`, `ESR`, `FAR`, interrupted `SP` | same design ("saved state is always a frame"): the stub pushes the 15 general registers under the CPU's five words; `swapgs` on entry from ring 3 |
| Yield and exit | `svc #0x100`, `svc #0x101` taken at EL1 | `int n` through an IDT gate (no `syscall` set-up needed at ring 0) `[inference]` |
| Interrupt masking (`IrqGuard`, `DAIF`) | `daifset` | `RFLAGS.IF` (`cli`/`sti`, save and restore) |
| Per-core data | `TPIDR_EL1` (used as scratch now) | `GS` base, `IA32_KERNEL_GS_BASE` (`C0000102H`), `swapgs` |
| User mode (ADR 0039) | EL0 | ring 3 (CPL 3); U/S bit per page; SMEP/SMAP |
| System call | `svc #0`, number in `x8`, arguments `x0`–`x5`, result `x0` | **`syscall`/`sysret`**: `EFER.SCE`, `STAR`, `LSTAR`, `SFMASK` (`C0000084H`); `syscall` saves RIP in `RCX`, RFLAGS in `R11`, **does not switch RSP**; the Linux register convention is number in `rax`, arguments `rdi rsi rdx r10 r8 r9` (`r10` replaces `rcx`); `STAR` fixes the GDT order: kernel code, kernel data, then user data at +8 and user 64-bit code at +16 of the base the return uses |
| Per-process address space | `TTBR0_EL1` per process, kernel in `TTBR1_EL1`, no ASID in K8 (ADR 0039) | one `CR3` per process; the upper half is shared by copying the kernel's PML4 entries; PCID instead of ASID |
| Kill on fault from user mode | exception class from `ESR` | page fault, `#GP`, `#UD`, `#NM` etc. from CPL 3 |
| FP and SIMD | traps at EL1 and EL0 until enabled (ADR 0039 verifies this) | SSE disabled in the target; `CR4.OSFXSR`/`OSXSAVE` unset means no FP state to switch; **user code built for the System V ABI assumes SSE**, so ring 3 programs would force the kernel to save it `[inference]` |
| Newer mechanism | none | **FRED** (this SDM edition, new Chapter 8) replaces IDT delivery and `syscall`; only on very recent CPUs; not a first target |

**Hazard that QEMU TCG cannot show.** `sysret` with a non-canonical `RCX`
raises `#GP(0)` at CPL 0 on Intel while userspace still controls `RSP`;
Linux avoids it by falling back to `iret` unless the return address is
canonical and the saved registers match (`[raw]`, `syscall_64.c`). The AMD
behaviour comes only from a Fuchsia document (the AMD APM read is a 2005
copy and silent). A QEMU issue (`[summary]`, secondary) says TCG does not
raise `#GP` for a non-canonical `RCX`, so a test that checks the canonical
rule can pass under QEMU TCG and be wrong on hardware. Reason from the SDM,
and run this one under KVM or on the machine.

### 7.1 What ADRs 0026, 0035, 0037 and 0039 assume from aarch64

- **ADR 0026** (exception stack): the swap of `SP` with `TPIDR_EL1` as the
  only scratch register; the frame growing to 304 bytes with the interrupted
  `SP`; `FEAT_S1PIE`. On x86_64 the IST and the TSS replace the first; the
  third does not exist.
- **ADR 0035** (interrupts): GIC from the device tree, the EL3 stand-in for
  firmware's GIC set-up (nothing equivalent exists: firmware on a PC runs in
  ring 0 with the APIC already enabled), the virtual timer's PPI, the counter
  frequency from the device tree.
- **ADR 0037** (threads): the saved format is a frame, which is portable as a
  design; `IrqGuard` is `DAIF`; `current_el() == 1` is asserted; `TPIDR_EL1`
  is scratch; the reserved `svc` immediates. `sched/` is portable as it is.
- **ADR 0039** (userspace, read in the K8 session's worktree, status
  `accepted` in its front matter, **not on `main` at `a0a483c`**):
  `TTBR0_EL1` per process with the empty root when none runs, `tlbi vmalle1`
  after each switch, `svc #0` the only call with `x8` the number, `CNTKCTL_EL1`
  written to 0 so EL0 cannot read the counter, `SCTLR_EL1` EL0 bits, FP/SIMD
  trap verified, a kill by exception class. Each has an x86 counterpart in
  the table above, and none is portable as written. K14's catch-up has to
  design them again; they should not be copied.

## 8. Devices of a real PC

None of these exist in the project today: no PCI, no disk, keyboard, video or
network driver; track D plans virtio only (D2).

### 8.1 PCI and PCIe enumeration

- Configuration space offsets from Linux's `pci_regs.h` `[raw]`: vendor at
  `0x00`, device `0x02`, command `0x04`, class/revision `0x08`, header type
  `0x0E`, BAR0–5 at `0x10`–`0x24`, capability pointer `0x34`. BAR bit 0
  selects I/O, `0x04` marks a 64-bit memory BAR. Capability ids: MSI `0x05`,
  PCIe `0x10`, MSI-X `0x11`; MSI-X table and pending bit array at `+4`/`+8`
  with the BAR indicator in the low 3 bits.
- Not read: the BAR size-probing procedure, the ECAM address formula
  (`base + bus<<20 | dev<<15 | fn<<12 | reg`, known from OSDev excerpts only)
  and the class codes (NVMe `01h/08h/02h`, AHCI `01h/06h/01h`, xHCI
  `0Ch/03h/30h`). Linux's `PCI_CLASS_STORAGE_EXPRESS` use is the only
  indirect evidence. The PCI-SIG specification was not attempted.
- Interrupt routing for devices needs the I/O APIC and the MADT overrides, or
  MSI/MSI-X (capability layout above). DMA safety on a PC involves an IOMMU
  (VT-d, AMD-Vi); Limine documents that it disables them at entry unless asked
  (`[raw]`). This ties into the capability design of K9 and is an ADR of its
  own.

### 8.2 Disk

| | NVMe | AHCI (SATA) |
|---|---|---|
| Specification | Base Specification 2.0c, downloaded without registration and read as text (`[raw]`); a newer revision is listed on the site (not read) | the Intel AHCI 1.3.1 page requires accepting a licence agreement (`[secondary]`, excerpt); not read |
| What was read | controller registers `CC` `14h`, `CSTS` `1Ch`, `AQA` `24h`, `ASQ` `28h`, `ACQ` `30h`; initialisation (wait `CSTS.RDY = 0`, set queues, `CC.EN = 1`, wait `RDY = 1`, Identify, Set Features number of queues, Create I/O CQ then SQ); admin opcodes Create SQ `01h`, Create CQ `05h`, Identify `06h`; doorbells at `1000h` listed as transport-specific; Linux drives I/O queues by polling with interrupts off (`[raw]` `nvme/host/pci.c`) | nothing beyond Linux's `ahci.c` treating BAR5 as the standard BAR |
| Minimum to read and write sectors | admin queue, Identify, one I/O CQ and SQ, Read and Write (NVM command set not read) `[inference]`; polling is enough for a first driver | not established |
| QEMU | `-device nvme` (NVMe 1.4-compatible, `[summary]`) | `-device ich9-ahci` |

The firmware-mode trap, with evidence: Linux's `ahci.c` prints "Found %u
remapped NVMe devices. Switch your BIOS from RAID to AHCI mode to use them"
(`[raw]`): on Intel platforms with the SATA controller in RAID/RST mode the
NVMe drive is remapped behind the SATA controller and is not a normal NVMe
function. Linux's `vmd.c` says Intel VMD fronts PCIe root ports and NVMe
drives and exposes them as a separate PCI domain with its own MSI domain
(`[raw]`). Dell, HP and Launchpad pages (search excerpts only) say these
modes hide NVMe drives from installers and that some BIOSes give no switch.
So the same laptop can be an NVMe machine, a SATA machine, or neither,
depending on a setting; the owner's data (section 10) decides. USB mass
storage needs an xHCI driver first `[inference]`.

No source gave the share of NVMe against SATA machines. The recommendation
"NVMe first" is an author's judgement from three facts only: the ratified
specification is public and was readable, polling is enough, and QEMU
emulates it. It assumes the owner's machine has an NVMe drive in a mode the OS
can see.

### 8.3 Keyboard

- A PS/2 controller (i8042) may or may not be present: FADT `IAPC_BOOT_ARCH`
  bit 1 declares an 8042 and Linux's i8042 driver returns `ENODEV` when the
  platform says it is absent (`[raw]`). Port numbers `0x60`/`0x64` were not
  confirmed from a specification.
- HID over I2C (ACPI ids `PNP0C50`/`ACPI0C50`, `[raw]` `i2c-hid-acpi.c`) is
  the other path of a laptop's internal keyboard on some machines; which
  machines was not established. The claim "laptop keyboards are PS/2 or
  I2C-HID" is only partly supported.
- A USB keyboard needs xHCI (command ring, event ring, device contexts,
  enumeration, the HID boot protocol). The xHCI specification was not read
  (licence). Whether firmware emulates a PS/2 keyboard for a USB one after
  `ExitBootServices` (USB legacy support) was not verified; the UEFI text
  input protocol is gone after `ExitBootServices` (`[secondary]`). The size of
  an xHCI driver against the others is the author's estimate: large.
- The keyboard of a PC without a PS/2 controller is USB through xHCI or
  I2C-HID, and the bootloader's menu keys use the firmware's text input (the
  gate typed on serial only, `docs/booting-the-image.md`, "What was not
  verified"; the same note says a key on a screen console was never run).

### 8.4 Video and network

- Video: native GPU drivers (Intel i915/Xe, AMD, NVIDIA) are not a minimum.
  Intel publishes programmer's reference manuals (Kaby Lake volumes on
  x.org, `[secondary]`, excerpts); AMD register documentation was not
  confirmed. The plan is to stay on the firmware framebuffer (mode changes
  need a native driver, `[secondary]`).
- Network: virtio-net is documented and was read in OASIS virtio 1.3 (vendor
  `0x1AF4`, modern device id `0x1040` + type, capability types 1–4, split
  ring layout, 12-byte header; reported as read in text). Real NICs: the Linux
  drivers `e1000e`, `igc` and `r8169` are GPL-2.0 (file headers, `[raw]`),
  which is the case ADR 0003 plans for (conversion of GPL-2.0 drivers).
  Intel's I225/I226 datasheet appears to need an NDA (community posts, not
  opened); Realtek datasheet mirrors exist and one is marked confidential;
  `r8169` loads firmware blobs (`rtl_nic/*.fw`, `[raw]`). A NIC is not part of
  either milestone below. USB tethering would need xHCI and CDC-NCM or RNDIS
  (QEMU's `usb-net` implements CDC Ethernet and RNDIS, `[summary]`).

### 8.5 The minimum for an installable system

`[inference]`, from the above and from the roadmap: a system that can be
installed on the PC's disk and used from its keyboard and screen needs

1. a framebuffer console (section 3.2) and the bootloader on the ESP;
2. PCI enumeration and a **disk driver** (NVMe, or AHCI if the machine needs
   it) as a userspace server (K10, D1);
3. a **keyboard** (xHCI + HID, or PS/2, as the machine has);
4. a **persistent filesystem** on the disk (K12 is in-memory; D2 is virtio);
5. an **installer** that partitions the disk, writes the ESP and the boot
   entries file (S12 is `later`).

A network card, native video and audio are not in the minimum.

## 9. How to test

### 9.1 QEMU q35 with OVMF

- QEMU's `q35` is the Q35 + ICH9 machine (`-machine help` lists it,
  `[measured]`; the QEMU documentation page for q35 was not found).
  `-bios` is not enough for OVMF's variable store: the OVMF README says
  pflash gives full variable emulation and is the only option for Secure Boot
  builds, `-bios` emulates variables only partially (`[summary]`).
- Firmware files: Debian's `ovmf` package (trixie file list, `[summary]`)
  has `OVMF_CODE_4M.fd`, `OVMF_CODE_4M.secboot.fd`, `OVMF_VARS_4M.fd` and
  variants; the Ubuntu 24.04 list (what `ubuntu-latest` CI uses) was **not
  read**. Homebrew's QEMU here ships `edk2-x86_64-code.fd` and
  `edk2-x86_64-secure-code.fd` in `share/qemu` and no `x86_64` variable
  store `[measured]`; the `edk2-i386-vars.fd` file worked as the variable
  store together with the x86_64 code in the run below `[measured]`.
  `-bios` with the Homebrew code file failed ("could not load PC BIOS")
  `[measured]`; pflash worked.
- Serial and debug: OVMF debug output goes to port `0x402` (`-debugcon`) and
  RELEASE builds print nothing; serial mixing needs a build option
  (`[summary]`). `-serial mon:stdio` and `-serial none` exist (`[summary]`).
- Devices: this QEMU (11.1.3) offers `nvme`, `ich9-ahci`, `qemu-xhci`,
  `usb-kbd`, `usb-storage`, `usb-net`, `e1000e`, `igb`, `rtl8139`,
  `virtio-blk-pci`, `virtio-net-pci`, `virtio-gpu-pci`, `i8042`, `isa-serial`,
  `isa-debug-exit` and no `vmd`, `igc`, RTL8168 or LPSS UART (`-device
  help`, `[raw]`). `isa-debug-exit` turns a written value into `(value << 1)
  | 1`; its default I/O base in the source read is `0x501` (the often-quoted
  `0xf4` must be given), and how that becomes the host process status was
  not verified (`[raw]`).
- The Secure Boot refusal can be shown by booting a `secboot` code file with a
  variable store that has no key for the test binary and asserting that the
  kernel banner never appears (`[inference]`). The exact refusal message and
  the enrolment flags of `virt-fw-vars` were not verified.
- A screen can be checked by `screendump` (PPM), see section 3.3.
- `-acpitable file=` adds a table from a file (`[summary]`). It adds
  tables; QEMU builds its own RSDT, FADT, MADT and DSDT (`[inference]`), so
  a real machine's tables can be replayed to test the **reader** (host-side
  tests on captured files do the same job better), not to impersonate the
  machine.

### 9.2 On the Mac (Apple silicon)

QEMU's documentation lists TCG as the default and HVF as a macOS
accelerator (`[summary]`); that an accelerator cannot run a guest of another
architecture is stated only by secondary sources (a guide and a 2022 gist),
so this is partly unverified, but `HVF` is not an option for an x86_64
guest here in practice. So x86_64 runs under TCG on the development machine.

`[measured]`, one run each, on this Mac with QEMU 11.1.3 and the firmware
that Homebrew ships: OVMF on `-machine q35 -cpu max -m 512M` under TCG
reached the UEFI shell prompt in 8 s; the aarch64 EDK2 on `-machine virt`
(the machine the gate boots) reached it in 12 s. Both include the firmware's
startup-script countdown. One sample each, no load control: it says the
firmware start is not the bottleneck, not how long a kernel boot takes. No
source quantifying TCG slowdown for x86_64 guests on Apple silicon was found;
the Linaro and Launchpad figures (8× and 12×) are for other pairs, seen only
in search excerpts, and are not used. Multi-threaded TCG is enabled by
default only where the host memory model covers the guest's (QEMU
documentation, `[summary]`); x86 guest on an Arm host is not shown to
qualify, so plan on `-smp 1` or single-threaded TCG for the gate
`[inference]`.

### 9.3 In CI (`ubuntu-latest`, x86_64)

- CI today emulates aarch64 under TCG on an x86_64 runner (`ci.yml`
  installs `qemu-system-arm`); an x86_64 guest can use KVM there if it is
  available.
- Whether `/dev/kvm` is available on standard runners: GitHub's reference
  page (`[summary]`) lists `ubuntu-latest` at 4 vCPU/16 GB for public
  repositories and 2 vCPU/8 GB for private ones, and says Linux runners
  provide hardware acceleration for Android emulator tools without saying
  KVM; the 2024-04-02 changelog says 2-vCPU Linux runners now get hardware
  acceleration, with a udev rule giving `/dev/kvm` mode `0666` (`[summary]`);
  the "about runners" page calls nested virtualization experimental and
  unsupported (`[summary]`). A third-party post of 2023-11-29 found it on
  public-repository standard runners (`[secondary]`). **No source says
  "KVM is available on every standard runner".** The gate must therefore pass
  under TCG anyway and probe `/dev/kvm` (`-accel kvm -accel tcg` falls back
  to the next accelerator, `[summary]`), so that the result is the same on the
  Mac and in CI.
- The repository's workflow timeout is 30 minutes and the aarch64 smoke test
  already runs dozens of boots (`boot-smoke-test.sh`, 1896 lines `[repo]`).
  How much an x86 subset adds is **not measured**; the first H item that adds
  it measures it, on CI and on the Mac.

### 9.4 What only the physical machine shows

Only the first row is backed by a source read; the rest are the author's
inference and are listed so that the hand test knows what it is for.

| What | Why QEMU cannot show it |
|---|---|
| `sysret` with a non-canonical `RCX` | TCG does not raise the fault (QEMU issue, `[summary]`) |
| Real ACPI tables: ISA overrides, HPET, DMAR/IVRS, tables out of spec | QEMU emits its own set (`acpi-build.c`) |
| TSC and APIC-timer behaviour; CPUID leaves 15H and 16H; invariant TSC | TCG's TSC is virtual |
| Firmware quirks, SMIs, vendor setup menus, USB legacy emulation | not modelled |
| Secure Boot with a vendor's key set | test keys differ |
| NVMe behind RAID/RST or VMD; real controller timing | QEMU has no `vmd`; behaviour of devices is idealised |
| `PixelBltOnly`, framebuffer cache attributes, write-combining speed | OVMF's virtual display is always linear |
| Memory map holes and MMIO layout of a real chipset | the QEMU map is regular |
| A UART that is missing, at another address, or an LPSS/DesignWare one | QEMU's serial is an ISA 16550 |
| Caches and the TLB under real conditions (K4e's question, on x86) | TCG does not model them (ADR 0013's note, for aarch64) |

## 10. The reference machine, and what to ask the owner

### 10.1 Which class of machine

`[inference]`, from sections 3 to 8; nothing here is a source's statement.

- A mainstream x86_64 PC with 64-bit UEFI, an NVMe drive, an xHCI USB
  controller, and an Intel or AMD processor from the last several years:
  those have the APIC, NX and (on Intel since about Skylake, from the
  presence of CPUID leaf 15H in Linux's workaround list) a TSC that can be
  read from CPUID. That is a hypothesis to check with the owner's answers,
  not a claim from a source.
- A **desktop or a mini PC** is preferable to a laptop for a first target:
  a desktop board may have a serial header or at least a PS/2 or USB
  keyboard that firmware leaves alone, and it has no battery or lid
  firmware. A laptop is a legitimate target but is more likely to hit the
  RAID/VMD, I2C-HID and no-serial cases.
- **Not the owner's daily machine.** Section 2.2: a Secure Boot or boot-order
  change has side effects. A spare machine, or one whose disk can be
  replaced or booted from USB, avoids them.
- The ability to turn Secure Boot off, or enrol a key, is a requirement
  (section 2.2).

### 10.2 Data to ask the owner, and how to get it

Run on the machine's current Linux if it has one; on Windows ask for the
equivalent. Commands marked `(not read)` have man pages that were not opened.
Strip serial numbers and network addresses before sharing.

| Data | Why it matters | How |
|---|---|---|
| Processor model, family, stepping, microcode, core count | x2APIC, TSC-deadline, CPUID 15H, NX, PCID | `lscpu` (man page read); `cat /proc/cpuinfo` |
| Firmware vendor, version, date; board and system model | quirks, setting names | `sudo dmidecode -t bios -t system -t baseboard` (not read) |
| UEFI 64-bit or not; Secure Boot state | section 2.2 | `ls /sys/firmware/efi`; `mokutil --sb-state` (man page read) |
| Whether Secure Boot can be turned off or keys enrolled, and how | section 2.2 | the owner looks at the firmware setup |
| PCI devices with ids and class | disk controller, USB controller, NIC, GPU, UART | `lspci -nnk`, and `sudo lspci -vv` (man page read) |
| **Disk controller mode**: AHCI, RAID/RST, or VMD; NVMe present | section 8.2 | `lspci -nn` shows whether NVMe appears as its own function; the firmware setup shows the SATA mode |
| Serial port: none, a header on the board, or only AMT SOL | section 3.1 | `dmesg \| grep ttyS`, `sudo setserial -g /dev/ttyS*` (not read); the board manual |
| Keyboard: PS/2 or USB or I2C-HID | section 8.3 | `dmesg \| grep -i -e i8042 -e keyboard`; whether the keyboard works in the firmware setup with USB legacy off |
| Memory size and the memory map | load placement | `sudo dmidecode -t memory` (not read); `dmesg \| grep -i e820` |
| ACPI tables, as files | host tests of the ACPI reader; the replay of section 9.1 | `sudo acpidump -b` and `acpixtract` (not read), the files |
| Output of the framebuffer: resolution and whether a `PixelBltOnly` mode is the only one | section 3.2 | the first H item that runs on the machine prints it |
| Whether the disk or a USB stick may be overwritten; whether anything else is installed | section 2.2 | the owner |
| How to open the firmware's boot menu | booting the image | the board manual (key varies by vendor) |

USB boot media: firmware looks for `\EFI\BOOT\BOOTX64.EFI` on a FAT
partition when there is no boot entry (Microsoft and Fedora documentation,
`[secondary]` excerpts, and a kernel-list thread citing UEFI §3.5.1.1); the
ESP partition type GUID `C12A7328-F81F-11D2-BA4B-00A0C93EC93B` was not
confirmed from a source. `scripts/build-disk-image.sh` already writes an ESP;
an x86_64 image changes the file name and the contents.

## 11. Licences met in this study

| Item | Licence as stated | Effect under ADR 0005 (GPL-2.0-only) |
|---|---|---|
| `uefi`, `uefi-raw` 0.41.0/0.17.0 | `MIT OR Apache-2.0` | used under MIT, as today |
| `r-efi` 7.2.0 | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | used under MIT |
| `x86_64` crate 0.15.5 | `MIT/Apache-2.0` | under MIT |
| rust-osdev/`bootloader` 0.11.17 | `MIT OR Apache-2.0` | reference only; under MIT |
| rust-osdev/`acpi` | `Apache-2.0 OR MIT` | under MIT |
| Redox kernel, Theseus | MIT | reference only; MIT is generally taken as GPL-compatible (the FSF list was not read) |
| hermit-os kernel, blog_os code | `MIT OR Apache-2.0` | under MIT; the blog text has other terms (not read) |
| Limine (bootloader) | two-clause BSD text in `COPYING` | ADR 0008 already covers reuse with the notice kept |
| Limine protocol document | 0BSD-style text (no SPDX id read) | a reference |
| ACPICA headers | `BSD-3-Clause OR GPL-2.0-only` | usable under GPL-2.0-only |
| Linux (reference code) | `GPL-2.0-only` | same licence; repository rules still say cite, do not copy |
| iPXE `acpipwr.c` | GPL-2.0-or-later (or UBDL) | a reference for the `_S5_` scan |
| Terminus font | SIL OFL 1.1 | not chosen |
| Punk Mono (the owner's choice) | SIL OFL 1.1 text in the upstream repository `AnzenKodo/punk/mono` (`[raw]`); the Fontesk label says "Free for commercial use" | accepted by the owner, who judged OFL compatible with the project; not verified independently, see 3.2 |
| GNU Unifont | GPL-2.0-or-later with font exception; also OFL 1.1 since 13.0.04 | usable under GPL-2.0 |
| Microsoft UEFI CA | policy, not a licence: excludes GPLv3 | a Microsoft signature is out of reach for other reasons (2.2) |

## 12. What could not be verified (consolidated)

1. **The UEFI and ACPI specifications, in full** (section 0.2), and with
   them everything in the "claims that stay open" table.
2. That firmware in Setup Mode runs an unsigned or self-signed binary; that
   `LoadImage` returns `EFI_SECURITY_VIOLATION`; the labels "Custom key
   mode" or "Disable Secure Boot" in any firmware; `sbctl`; `virt-fw-vars`
   flags; the exact refusal message.
3. Whether the GOP framebuffer is guaranteed after `ExitBootServices`; the
   `PixelBltOnly` framebuffer fields; GOP behaviour under OVMF with the
   standard VGA; `screendump` format other than PPM.
4. The 16550 register map and COM1 at `0x3F8`/IRQ 4 from a specification;
   which PCs have no UART; whether AMT SOL appears as a port; SPCR/DBG2 text
   beyond ACPICA headers; whether OVMF publishes SPCR on q35.
5. PCI-SIG content: BAR probing, ECAM formula, class codes. AHCI and xHCI
   specification text; the USB HID boot report; CDC-NCM and RNDIS.
6. NVM command set read/write opcodes and the completion entry layout;
   share of NVMe against SATA machines; Intel's RST and VMD documentation.
7. i8042 port numbers; USB legacy emulation; laptop keyboard bus mix.
8. MADT `LapicFlags`, ISA-override conventions, PM timer width, `_PTS`,
   IMCR, the 8254 datasheet, numeric `STAR` and `LSTAR` addresses (only
   `FMASK` was seen), and that QEMU TCG reports CPUID 15H or invariant TSC.
9. AMD: the official APM Vol 2 and Vol 3 (only a 2005 copy was read), AMD's
   `sysret` behaviour, AMD APIC and TSC-deadline differences.
10. Licence compatibility: the FSF licence list was unreadable; MIT, OFL
    and Apache-2.0 conclusions are the project's call (ADR 0005, 0017) and
    the owner's for the font.
11. Every fact tagged `[summary]`: it was produced by a summarising model,
    not read.
12. Ubuntu 24.04's `ovmf` file list; whether Homebrew's QEMU ships the x86
    firmware on every machine (it does here); `/dev/kvm` on every standard
    runner; any quantified TCG slowdown for x86_64 on Apple silicon;
    whether x86 on Arm gets multi-threaded TCG.
13. `code-model = kernel` with the default static PIE for a higher-half
    kernel: not checked by a build.
14. rust-osdev/`bootloader`'s exact `CR0`/`CR4`/`EFER` at entry; SSE state
    at Limine's entry.
15. Everything in 9.4 except the first row, and every item tagged
    `[inference]` in this document.

## 13. Measured in this session

| What | Result |
|---|---|
| `rustc --print target-list`, toolchain 1.100.0 | lists `x86_64-unknown-none` and `x86_64-unknown-uefi` |
| `x86_64-unknown-none` target spec | soft-float, SSE/AVX/MMX off, red zone off, `code-model kernel`, static PIE, `panic = abort`, inline stack probes (reported by the reader that ran `rustc --print target-spec-json`) |
| QEMU | 11.1.3 (Homebrew), macOS on `arm64` |
| `qemu-system-x86_64` + `edk2-x86_64-code.fd` + `-bios` | fails: "could not load PC BIOS" |
| the same with two pflash units and `edk2-i386-vars.fd` as the store | boots; UEFI shell prompt in 8 s (TCG, `q35`, `-cpu max`, 512 MiB) |
| `qemu-system-aarch64 -machine virt,acpi=off` + `edk2-aarch64-code.fd` | UEFI shell prompt in 12 s |
| Homebrew QEMU `share/qemu` | has `edk2-x86_64-code.fd` and `edk2-x86_64-secure-code.fd`; no `x86_64` variable store |
| `git config core.hooksPath` | `.githooks` (set) |

One side effect to report: a reader's `rustc +nightly` call made `rustup`
install a nightly toolchain on the development machine. No project file
changed.

## 14. Sources

Read 2026-12-04. Tags as in 0.1.

**Intel and vendor specifications**

- Intel SDM, September 2026 edition, order numbers 253665 to 253669, volumes
  1, 2A, 2B, 3A, 3B (`cdrdv2-public.intel.com/929351/…`, `929353`, `929354`,
  `929359`, `929360`), converted with `pdftotext` `[raw]`. Paging is Chapter 5
  and the APIC Chapter 13 in this edition.
- Intel 82093AA I/O APIC datasheet (copy at `pdos.csail.mit.edu/6.828/2016/readings/ia32/ioapic.pdf`) `[raw]`.
- IA-PC HPET Specification 1.0a (`intel.com/content/dam/www/public/us/en/documents/technical-specifications/software-developers-hpet-spec-1-0a.pdf`) `[raw]`.
- NVM Express Base Specification 2.0c (`nvmexpress.org/wp-content/uploads/NVM-Express-Base-Specification-2.0c-2022.10.04-Ratified.pdf`) `[raw]`.
- OASIS Virtual I/O Device 1.3 (`docs.oasis-open.org/virtio/virtio/v1.3/virtio-v1.3.html`) reported read as text.
- AMD64 APM Vol 3 rev 3.10, 2005 copy (`student.cs.uwaterloo.ca/~cs350/F24/refs/amd64-vol3.pdf`) `[secondary]`.

**Reference code and project documents**

- Limine protocol (`Limine-Bootloader/Limine-Protocol`, `PROTOCOL.md`), Limine `COPYING` `[raw]`.
- edk2 headers: `MdePkg/Include/Guid/Acpi.h`, `Uefi/UefiSpec.h`, `Uefi/UefiMultiPhase.h`, `Protocol/GraphicsOutput.h`, `Base.h`, `UefiBaseType.h` (raw and summary as tagged).
- ACPICA headers `actbl.h`, `actbl1.h`, `actbl2.h`, `actbl3.h` `[raw]`.
- Linux master at commit `007722b8` (2026-12-03): `arch/x86/kernel/{tsc,apic/apic,apic/io_apic,i8259}.c`, `arch/x86/entry/{entry_64.S,syscall_64.c}`, `arch/x86/include/asm/segment.h`, `drivers/firmware/efi/libstub/efi-stub-helper.c`, `drivers/ata/ahci.c`, `drivers/pci/controller/vmd.c`, `drivers/nvme/host/pci.c`, `drivers/tty/serial/8250/{8250_lpss,8250_dw}.c`, `drivers/hid/i2c-hid/i2c-hid-acpi.c`, `drivers/input/serio/i8042-acpipnpio.h`, `include/uapi/linux/pci_regs.h`, the e1000e, igc and r8169 drivers `[raw]`; Linux docs on `arch/x86/boot`, `efi-stub`, `x86_64/mm`, `kernel-stacks`, `PCI/acpi-info` (summary and as tagged).
- QEMU: `hw/i386/acpi-build.c`, `hw/acpi/aml-build.c`, `hw/misc/debugexit.c`, `pc-bios/meson.build` `[raw]`; documentation pages on introduction, invocation, monitor, multi-threaded TCG, `i386/pc`, NVMe, USB `[summary]`; local `qemu-system-x86_64 -device help` and `-machine help` `[raw]`.
- edk2 `OvmfPkg/README` `[summary]`; Debian `ovmf` file list (`packages.debian.org/trixie/all/ovmf/filelist`) `[summary]`.
- Rust: rustc book pages for `x86_64-unknown-none`, `*-unknown-uefi` and the platform support table `[summary]`; the target specification printed by `rustc`; crates.io API for `uefi`, `uefi-raw`, `r-efi`, `bootloader`, `x86_64` `[raw]`.
- GitHub: reference page "GitHub-hosted runners", "about GitHub-hosted runners" and the 2024-04-02 changelog `[summary]`; `actions/runner-images` issue 183 and a Determinate Systems post `[secondary]`.
- Secure Boot: Rod Smith, "Controlling Secure Boot" and "Dealing with Secure Boot" `[summary]`; Microsoft, "Updated UEFI signing requirements" (v9.0, 2025-10-15) `[summary]`.
- Others: GNU Unifont and Terminus sites, Brouwer's PSF description `[summary]`; man pages for `lscpu`, `lspci`, `mokutil` `[summary]`; Fuchsia `sysret_problem.md` `[raw]`, a QEMU issue on TCG `sysretq` `[summary]`; the Apache Software Foundation GPL compatibility page `[summary]`; iPXE `acpipwr.c` `[raw]`.
- This repository at `a0a483c`: `CLAUDE.md`, `docs/roadmap.md`, ADRs 0001, 0002, 0003, 0004, 0005, 0007, 0008, 0010, 0013, 0019, 0026, 0033, 0035, 0037, `docs/k2b-bootloader-research.md`, `docs/booting-the-image.md`, and the code listed in section 1. ADR 0039 was read in the K8 session's worktree and is not on `main`.
