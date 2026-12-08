# workspace-os

A study turned into an operating system: a Rust microkernel with models as the
control plane. A small language model is the user-facing intent shell, and
purpose-trained models tune kernel policy, both on top of a small deterministic
core.

## Status

The kernel boots on aarch64 under QEMU, enters EL1 whether it is started at
EL1, EL2 or EL3, and prints a banner on the serial console. Secondary cores are
parked. A synchronous exception taken in the kernel saves the processor
context, is decoded from `ESR_EL1` and, for a breakpoint, returns to the
interrupted code. Any other exception ends in a kernel panic that describes it, as long as
the kernel stack is valid (a guard page below the stack faults, but the report overwrites the top of `.bss`: ADR 0019).

The kernel reads the whole memory map and the reserved regions from the device
tree and manages physical memory in 4 KiB frames. A UEFI bootloader loads it from a
disk image (QEMU and VirtualBox on Apple silicon) and hands over the memory map.

The kernel runs in the upper half of the address space on its own page tables,
with no page both writable and executable (ADR 0019, `kernelvm/`). It reads RAM
through a linear map, devices through a window of their own, and has no lower
half; the address space is 48 bits, so a machine with RAM above 512 GiB boots,
and the memory the bootloader owned goes to the frame allocator (ADR 0033). It has a heap
(`Box`, `Vec`) that grows on demand in a window of its own (ADR 0029,
`kernelheap/`).

The kernel drives a GICv2 or a GICv3 (found in the device tree, mapped in the device window; VirtualBox's is a GICv3)
and the generic timer's virtual timer: every boot of the gate counts timer ticks and
takes an interrupt with its whole context live (ADR 0035). Started at EL3, the boot
code stands in for the firmware's GIC setup.

The kernel has threads and a round-robin scheduler behind a narrow policy interface
(ADR 0037, `sched/`): every boot of the gate runs threads that interleave output in an order
the kernel fixes, switches by yield and by the tick, and keeps each stack behind a guard.

Programs run at EL0, each in an address space of its own, and reach the kernel through
`svc #0` (ADR 0039, `user/`): every boot of the gate runs a program that prints through a
system call and kills, one by one, programs that make an illegal access, while the kernel
and the next program go on.

Programs talk through synchronous endpoints and hold capabilities (ADR 0043, `ipc/`): a
call waits for its reply, every call that takes a handle is checked against the process's own
capability table (slot, generation, rights), a badge tells a server which capability a call came
through, and a blocked thread is not ready and takes no slice. Every boot of the gate runs two
programs that exchange a message, the refusals, a capability sent in a message, and the
death of either side.

Next milestone: the UART driver in a userspace server (K10). The full plan is in [docs/roadmap.md](docs/roadmap.md).

## Requirements

- `rustup`. The Rust version, target and components are pinned in
  `rust-toolchain.toml` and installed automatically.
- QEMU with `qemu-system-aarch64`, and AArch64 UEFI firmware for the bootloader boot of the gate (Homebrew's QEMU ships it; on Debian and Ubuntu install `qemu-efi-aarch64`)
- `python3`, standard library only: the licence check and the disk image tool use it.

## Usage

```bash
git config core.hooksPath .githooks   # once per clone: enables the git hooks
cargo build                           # build the kernel
cargo run                             # boot it in QEMU (exit with Ctrl-A then X)
./scripts/check.sh                    # format, licences, lint, unit tests and boot smoke test
./scripts/build-disk-image.sh         # bootable UEFI disk image; see docs/booting-the-image.md
./scripts/intent-shell.sh             # the intent shell, on the host (needs llama-server); --plain for the line adapter; --no-model types commands with no model (S5); starts in $HOME, understands paths and "go to ~/Downloads", shows listings as a tree (docs/s3e-directories-and-tree.md); after each result the model writes a short marked reply in the tone of a voice profile (docs/s8a-answer-voice.md), `--no-reply` turns it off; `--speak` speaks the reply and `--listen` adds push-to-talk (Ctrl-T) with local whisper.cpp and Piper servers, all on loopback and off by default (docs/s11-2-speech.md)
```

## Checks

`./scripts/check.sh` is the single gate for a change. The hooks in `.githooks/`
run it before every commit and merge commit, and CI runs it on every pull
request and on `main`.

The hooks refuse to run while the working tree has unstaged changes or
untracked files, because the checks read the working tree. Rebases and
cherry-picks do not run the hooks; CI covers those.

`main` is protected: changes land through a pull request with the CI check
passing.

## Layout

| Path | Purpose |
|---|---|
| `kernel/src/main.rs` | Kernel entry point and panic handler |
| `kernel/src/arch/` | Architecture-specific code (boot assembly, exception vectors, linker script) |
| `kernel/src/memory_image.rs` | Boot-time self-test of `.bss` and `.data` |
| `kernel/src/memory.rs` | Builds the frame allocator from the device tree and the kernel layout; boot-time self-test |
| `physmem/` | Allocation-free physical frame allocator with host unit tests |
| `kernelvm/` | The kernel's page tables: descriptors, permissions, mapping and auditing, with host unit tests |
| `kernel/src/heap.rs` | The `#[global_allocator]`: grows the heap from frames, maps its pages, self-test |
| `kernelheap/` | Allocation-free heap allocator (free list, first fit) with host unit tests |
| `kernel/src/board.rs` | Reads memory and UART from the device tree; QEMU `virt` fallback location of the blob |
| `devicetree/` | Minimal, allocation-free device tree reader with host unit tests |
| `kernel/src/drivers/` | Device drivers that live in the kernel for now |
| `bootloader/` | UEFI application: boot menu, loads the kernel from the EFI system partition and enters it with a `BootInfo`, and starts Linux or another system's EFI loader from the entries of `\WSOS.CFG` (built for `aarch64-unknown-uefi`) |
| `bootinfo/` | The handoff structure, memory map conversion, ELF placement, identity map page tables, the boot menu logic, the entry file parser and the PE check, shared by bootloader and kernel, with host unit tests |
| `docs/adr/` | Architecture decision records |

## Decisions

- [ADR 0001: Own microkernel written in Rust](docs/adr/0001-own-microkernel-in-rust.md)
- [ADR 0002: Models as control plane over a deterministic core](docs/adr/0002-models-as-control-plane.md)
- [ADR 0003: Model-assisted driver conversion and package registry](docs/adr/0003-driver-conversion-and-package-registry.md)
- [ADR 0004: aarch64 as the first target architecture](docs/adr/0004-aarch64-first.md)
- [ADR 0005: GPL-2.0 licence](docs/adr/0005-gpl2-licence.md)
- [ADR 0006: System persona, the SOUL and the voice, defined at installation](docs/adr/0006-system-persona-soul-and-voice.md)
- [ADR 0007: Linux-style user permissions over kernel capabilities](docs/adr/0007-linux-style-user-permissions.md)
- [ADR 0008: Own UEFI bootloader, written with Limine as the reference](docs/adr/0008-own-uefi-bootloader.md)
- [ADR 0009: A small model in the bootloader detects and decides how to load kernels](docs/adr/0009-boot-model-detects-kernels.md)
- [ADR 0010: Own minimal device tree reader, with no allocation](docs/adr/0010-own-device-tree-reader.md)
- [ADR 0013: Boot handoff structure between the bootloader and the kernel](docs/adr/0013-boot-handoff-structure.md)
- [ADR 0017: MPL-2.0 dependencies in a GPL-2.0-only system](docs/adr/0017-mpl2-dependencies.md)
- [ADR 0029: Kernel heap: a first-fit free list in its own window](docs/adr/0029-kernel-heap-allocator.md)
- [ADR 0033: A linear map, virtual pointers, no lower half, a 48-bit regime and reclaimed boot memory](docs/adr/0033-linear-map-and-virtual-pointers.md)
- [ADR 0035: Interrupts: GICv2 and GICv3 read from the device tree, the virtual timer's tick, and an EL3 stand-in for firmware](docs/adr/0035-interrupt-controller-and-timer-tick.md)

## Licence

[GNU General Public License v2.0 only](LICENSE) (`GPL-2.0-only`).
