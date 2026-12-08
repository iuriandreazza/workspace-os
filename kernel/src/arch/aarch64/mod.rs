use core::arch::{asm, global_asm};
use core::ops::Range;
use core::sync::atomic::{AtomicU64, Ordering};

// The constants are the ones `kernelvm` builds descriptors and register values
// from, so that the boot code and the Rust that replaces its tables agree.
global_asm!(
    include_str!("boot.s"),
    DIRECT_ENTRY_MAIR = const kernelvm::DIRECT_ENTRY_MAIR,
    NORMAL_PAGE_BITS = const kernelvm::NORMAL_PAGE_BITS,
    NORMAL_BLOCK_BITS = const kernelvm::NORMAL_BLOCK_BITS,
    DEVICE_BLOCK_BITS = const kernelvm::DEVICE_BLOCK_BITS,
    TABLE_BITS = const kernelvm::TABLE_BITS,
    READ_ONLY = const kernelvm::READ_ONLY,
    PXN = const kernelvm::PRIVILEGED_EXECUTE_NEVER,
    TCR_BOTH_HALVES = const kernelvm::TCR_BOTH_HALVES,
    TCR_UPPER_MASK = const kernelvm::TCR_UPPER_HALF_MASK,
    TCR_UPPER_HALF = const kernelvm::TCR_UPPER_HALF,
    WXN = const kernelvm::SCTLR_WXN,
    MONITOR_CALL_GICV2_FOR_NON_SECURE = const MONITOR_CALL_GICV2_FOR_NON_SECURE,
    MONITOR_CALL_GICV3_FOR_NON_SECURE = const MONITOR_CALL_GICV3_FOR_NON_SECURE,
    SELFTEST_DIRTY_TCR2 = const cfg!(feature = "selftest-dirty-tcr2") as u64,
);
global_asm!(include_str!("exceptions.s"));

mod exceptions;
pub mod gic_cpu;
pub mod mmu;
pub mod timer;

// Addresses the linker script defines; only their addresses mean anything.
unsafe extern "C" {
    safe static __image_start: u8;
    safe static __stack_bottom: u8;
    safe static __stack_top: u8;
    safe static __exception_stack_top: u8;
    safe static __stack_probe_start: u8;
    safe static __stack_probe_end: u8;
}

macro_rules! address_of {
    ($symbol:ident) => {
        core::ptr::addr_of!($symbol) as usize
    };
}

/// The physical address of a symbol: the linker gives every symbol its
/// virtual address, the physical one is a fixed offset below.
fn physical(address: usize) -> usize {
    kernelvm::physical_of(address as u64) as usize
}

/// What the kernel adds to a physical address to read it (ADR 0033): zero while
/// the entry's identity map is the way in (the bootloader's, or the boot code's
/// on the direct path), and the start of the linear map once that is live.
static POINTER_OFFSET: AtomicU64 = AtomicU64::new(0);

/// The address at which the kernel reads physical `address`. Every physical
/// address the kernel dereferences goes through here, so that dropping the
/// identity map is one change and not a hunt.
pub fn pointer_to(address: u64) -> usize {
    address.wrapping_add(POINTER_OFFSET.load(Ordering::Relaxed)) as usize
}

/// From now on physical addresses are read through the linear map.
fn read_physical_through_the_linear_map() {
    POINTER_OFFSET.store(kernelvm::linear_of(0), Ordering::Relaxed);
}

/// Physical addresses of the loaded kernel: code, data and `.bss`.
pub fn kernel_image() -> Range<usize> {
    physical(address_of!(__image_start))..physical(address_of!(__stack_bottom))
}

/// Physical addresses of the boot stack, which sits right after the image.
pub fn boot_stack() -> Range<usize> {
    physical(address_of!(__stack_bottom))..physical(address_of!(__stack_top))
}

/// Physical addresses of the guard page above the boot stack and the exception
/// stack above it (ADR 0026), both reserved with the image.
pub fn exception_stack() -> Range<usize> {
    physical(address_of!(__stack_top))..physical(address_of!(__exception_stack_top))
}

/// The last 8 KiB of `.bss`, which the linker reserves: where a stack that ran
/// past its guard page would write first.
#[cfg(feature = "selftest-stack-overflow")]
fn stack_probe() -> *mut u64 {
    address_of!(__stack_probe_start) as *mut u64
}

#[cfg(feature = "selftest-stack-overflow")]
fn stack_probe_words() -> usize {
    (address_of!(__stack_probe_end) - address_of!(__stack_probe_start)) / size_of::<u64>()
}

#[cfg(feature = "selftest-stack-overflow")]
const STACK_PROBE_PATTERN: u64 = 0x57AC_0000_0000_0000;

#[cfg(feature = "selftest-stack-overflow")]
fn fill_stack_probe() {
    for word in 0..stack_probe_words() {
        // SAFETY: the probe is reserved `.bss` that nothing else uses, mapped
        // read and write, and `word` is within it.
        unsafe {
            stack_probe()
                .add(word)
                .write_volatile(STACK_PROBE_PATTERN | word as u64)
        };
    }
}

/// Whether every word of the probe still holds what `fill_stack_probe` wrote.
#[cfg(feature = "selftest-stack-overflow")]
pub fn stack_probe_intact() -> bool {
    (0..stack_probe_words()).all(|word| {
        // SAFETY: as in `fill_stack_probe`.
        unsafe { stack_probe().add(word).read_volatile() == STACK_PROBE_PATTERN | word as u64 }
    })
}

#[cfg(feature = "selftest-stack-overflow")]
pub use exceptions::overflow_stack;
#[cfg(feature = "selftest-compiler-trap")]
pub use exceptions::raise_compiler_trap;
#[cfg(feature = "selftest-nested-exception")]
pub use exceptions::raise_nested_exception;
#[cfg(feature = "selftest-unhandled-class")]
pub use exceptions::raise_unhandled_class;
#[cfg(feature = "selftest-unhandled-vector")]
pub use exceptions::raise_unhandled_vector;
pub use exceptions::{
    Handover, SVC_EXIT, SVC_YIELD, Side, TrapFrame, current_el, exit_current_thread,
    run_interrupt_selftest, run_selftest, switch_selftest, yield_now,
};

/// The calls the boot code's monitor answers when the kernel was started at
/// EL3 (ADR 0035): give the non-secure world the GIC. They are the Arm SMC
/// Calling Convention's range for vendor-specific EL3 monitors.
const MONITOR_CALL_GICV2_FOR_NON_SECURE: u32 = 0x8700_0000;
const MONITOR_CALL_GICV3_FOR_NON_SECURE: u32 = 0x8700_0001;

/// What the monitor answered if it was not success.
type MonitorAnswer = Result<(), i64>;

fn call_monitor(function: u32, first: u64, second: u64) -> MonitorAnswer {
    let answer: i64;
    // SAFETY: the callers only ask where the boot code installed the monitor.
    // It writes the registers the call names and returns, clobbering at most
    // what the SMC Calling Convention lets a callee clobber.
    unsafe {
        asm!(
            "smc #0",
            inlateout("x0") u64::from(function) => answer,
            in("x1") first,
            in("x2") second,
            clobber_abi("C"),
        )
    };
    if answer == 0 { Ok(()) } else { Err(answer) }
}

/// Asks the monitor, which only exists where the kernel was started at EL3, to
/// make the boot core's SGIs and PPIs Group 1 and open the priority mask in
/// the GICv2 whose distributor and CPU interface are at the given physical
/// addresses.
pub fn give_gicv2_to_non_secure(distributor: u64, cpu_interface: u64) -> MonitorAnswer {
    call_monitor(
        MONITOR_CALL_GICV2_FOR_NON_SECURE,
        distributor,
        cpu_interface,
    )
}

/// Asks the monitor to put the GICv3 whose distributor is at the given
/// physical address in a single security state, in which the non-secure
/// kernel can configure it.
pub fn give_gicv3_to_non_secure(distributor: u64) -> MonitorAnswer {
    call_monitor(MONITOR_CALL_GICV3_FOR_NON_SECURE, distributor, 0)
}

/// Unmasks IRQs on this core: from here an interrupt is taken whenever the
/// controller raises one.
pub fn enable_interrupts() {
    // SAFETY: the vector table and the exception stack exist from the first
    // instruction of the kernel's Rust, and the IRQ entry saves and restores
    // everything it touches. It is a compiler barrier on purpose.
    unsafe { asm!("msr daifclr, #2", options(nostack, preserves_flags)) };
}

/// `DAIF` as a value of the four bits D, A, I, F in bits 9:6.
pub fn daif() -> u64 {
    let daif: u64;
    // SAFETY: reading `DAIF` has no side effects.
    unsafe { asm!("mrs {}, daif", out(reg) daif, options(nomem, nostack, preserves_flags)) };
    daif
}

/// Whether IRQs are masked on this core.
pub fn irqs_masked() -> bool {
    daif() & DAIF_IRQ_MASK != 0
}

pub fn disable_interrupts() {
    // SAFETY: masking IRQs only delays them. It is a compiler barrier on purpose.
    unsafe { asm!("msr daifset, #2", options(nostack, preserves_flags)) };
}

/// Masks IRQs for as long as it lives and puts the mask back as it found it
/// (ADR 0037): it nests, and never unmasks a caller that had IRQs masked. On one
/// core this is the whole of mutual exclusion against a handler.
pub struct IrqGuard {
    irqs_were_masked: bool,
}

const DAIF_IRQ_MASK: u64 = 1 << 7;

impl IrqGuard {
    pub fn new() -> Self {
        let daif: u64;
        // SAFETY: reading `DAIF` has no side effects; masking IRQs only delays
        // them. The asm is not `nomem` on purpose: it is a compiler barrier.
        unsafe {
            asm!("mrs {}, daif", "msr daifset, #2", out(reg) daif, options(nostack, preserves_flags))
        };
        Self {
            irqs_were_masked: daif & DAIF_IRQ_MASK != 0,
        }
    }
}

impl Drop for IrqGuard {
    fn drop(&mut self) {
        if !self.irqs_were_masked {
            enable_interrupts();
        }
    }
}

/// Waits for an interrupt (or an event); returns when one arrives, masked or not.
pub fn wait_for_interrupt() {
    // SAFETY: `wfi` only waits for an interrupt.
    unsafe { asm!("wfi", options(nomem, nostack, preserves_flags)) };
}

pub fn halt() -> ! {
    disable_interrupts();
    loop {
        // SAFETY: `wfe` only parks the core until the next event.
        unsafe { asm!("wfe", options(nomem, nostack, preserves_flags)) };
    }
}

/// `TTBR0_EL1` without the ASID: the root of the table the kernel runs on.
pub fn translation_root() -> u64 {
    let ttbr: u64;
    // SAFETY: reading `TTBR0_EL1` has no side effects.
    unsafe { asm!("mrs {}, ttbr0_el1", out(reg) ttbr, options(nomem, nostack, preserves_flags)) };
    ttbr & 0x0000_ffff_ffff_f000
}

/// `SCTLR_EL1`: the MMU, cache and alignment settings the kernel runs with.
pub fn system_control() -> u64 {
    let sctlr: u64;
    // SAFETY: reading `SCTLR_EL1` has no side effects.
    unsafe { asm!("mrs {}, sctlr_el1", out(reg) sctlr, options(nomem, nostack, preserves_flags)) };
    sctlr
}

/// The memory attribute byte (as in `MAIR_EL1`) the current translation gives
/// `address` for a privileged read, or `None` if the translation faults. With
/// the MMU off it describes the default type of every access.
pub fn memory_attributes(address: usize) -> Option<u8> {
    let par: u64;
    // SAFETY: `at` only asks the hardware to translate and puts the answer in
    // `PAR_EL1`; it reads no memory at the address and cannot fault.
    unsafe {
        asm!(
            "at s1e1r, {address}",
            "isb",
            "mrs {par}, par_el1",
            address = in(reg) address,
            par = out(reg) par,
            options(nostack, preserves_flags)
        );
    }
    // Bit 0 is F: the translation aborted.
    (par & 1 == 0).then_some((par >> 56) as u8)
}

// ---- What EL0 may do (ADR 0039) -------------------------------------------

/// `SCTLR_EL1` bits that decide what EL0 may do without a trap: `SA0` is the
/// stack alignment check at EL0 and must be set; the rest must be clear. `E0E`
/// is big-endian EL0 data, `UCT` and `UCI` and `DZE` let EL0 read `CTR_EL0`,
/// run cache maintenance and `dc zva`, `UMA` lets EL0 change DAIF, and `nTWI`
/// and `nTWE` clear make `wfi` and `wfe` at EL0 trap.
const SCTLR_SA0: u64 = 1 << 4;
/// `MDSCR_EL1.TDCC`: with it set EL0 traps on the debug communications channel
/// (`DBGDTR_EL0`), a register no process state holds and one process could use to
/// hand a value to another.
const MDSCR_TDCC: u64 = 1 << 12;
/// Where `SCXTNUM_EL0` exists (`ID_AA64PFR0_EL1.CSV2` 2 or more, or 1 with `CSV2_frac` 2), with this
/// bit set EL0 traps on it, so it cannot carry a value between processes.
const SCTLR_TSCXT: u64 = 1 << 20;
/// Where `ID_AA64PFR1_EL1.SME` is not 0: with this bit clear EL0 traps on
/// `TPIDR2_EL0`, which no process state holds.
const SCTLR_ENTP2: u64 = 1 << 60;
/// Also clear, whatever the firmware left: the pointer authentication enables
/// (`EnIA`, `EnIB`, `EnDA`, `EnDB`), `EnRCTX` and the tag checks of EL0 (`ATA0`,
/// `TCF0`), whose keys and tags would be shared by every process. Writing zero
/// to a bit of a feature the CPU lacks is allowed.
const SCTLR_EL0_MUST_BE_CLEAR: u64 = (1 << 24)
    | (1 << 15)
    | (1 << 26)
    | (1 << 14)
    | (1 << 9)
    | (1 << 16)
    | (1 << 18)
    | (1 << 31)
    | (1 << 30)
    | (1 << 27)
    | (1 << 13)
    | (1 << 10)
    | (1 << 42)
    | (0b11 << 38);

/// Sets what ADR 0039 says about FP and SIMD and the EL0 bits of the system
/// registers. Their values are unknown after a drop from EL2 or EL3 and the
/// firmware's on the bootloader path, so nothing is inherited.
pub fn init_user_registers() {
    let sctlr = user_sctlr(system_control());
    // SAFETY: `CPACR_EL1` zero traps FP, SIMD and SVE at every level (the kernel
    // is soft-float and uses none); `CNTKCTL_EL1` zero keeps EL0 away from the
    // counter and the timers; the `SCTLR_EL1` change touches only the bits named
    // above and keeps the MMU, the caches and `WXN` as they are.
    unsafe {
        asm!(
            "msr cpacr_el1, xzr",
            "msr cntkctl_el1, xzr",
            "msr tpidrro_el0, xzr",
            "msr sctlr_el1, {sctlr}",
            "mrs {scratch}, mdscr_el1",
            "orr {scratch}, {scratch}, {tdcc}",
            "msr mdscr_el1, {scratch}",
            "isb",
            sctlr = in(reg) sctlr,
            scratch = out(reg) _,
            tdcc = const MDSCR_TDCC,
            options(nostack)
        );
    }
    if has_pmu() {
        // SAFETY: the register exists where `has_pmu` says so; zero keeps EL0 away
        // from the event counters and the cycle counter.
        unsafe {
            asm!(
                "msr pmuserenr_el0, xzr",
                options(nomem, nostack, preserves_flags)
            )
        };
    }
}

/// What `SCTLR_EL1` holds once EL0 is locked down, from `current`.
fn user_sctlr(current: u64) -> u64 {
    let mut sctlr = (current | SCTLR_SA0) & !SCTLR_EL0_MUST_BE_CLEAR;
    // FEAT_CSV2_2, or FEAT_CSV2_1p2 (CSV2 is 1 and CSV2_frac is 2).
    let csv2 = id_field(IdRegister::Pfr0, 56);
    if csv2 >= 2 || (csv2 == 1 && id_field(IdRegister::Pfr1, 32) == 2) {
        sctlr |= SCTLR_TSCXT;
    }
    if id_field(IdRegister::Pfr1, 24) != 0 {
        sctlr &= !SCTLR_ENTP2;
    }
    sctlr
}

enum IdRegister {
    Pfr0,
    Pfr1,
}

/// A four-bit field of an ID register, from bit `shift`.
fn id_field(register: IdRegister, shift: u32) -> u64 {
    let value: u64;
    // SAFETY: reading an ID register has no side effects.
    unsafe {
        match register {
            IdRegister::Pfr0 => {
                asm!("mrs {}, id_aa64pfr0_el1", out(reg) value, options(nomem, nostack, preserves_flags))
            }
            IdRegister::Pfr1 => {
                asm!("mrs {}, id_aa64pfr1_el1", out(reg) value, options(nomem, nostack, preserves_flags))
            }
        }
    }
    (value >> shift) & 0xf
}

/// `ID_AA64DFR0_EL1.PMUVer`: 0 is no PMU, 0xf an implementation-defined one that
/// has no `PMUSERENR_EL0` to rely on.
fn has_pmu() -> bool {
    let debug_features: u64;
    // SAFETY: reading an ID register has no side effects.
    unsafe {
        asm!("mrs {}, id_aa64dfr0_el1", out(reg) debug_features, options(nomem, nostack, preserves_flags))
    };
    !matches!((debug_features >> 8) & 0xf, 0 | 0xf)
}

/// `TPIDR_EL0`: EL0 writes it freely and the exception frame does not hold it, so
/// the scheduler's switch moves it between processes (ADR 0039).
pub fn thread_pointer() -> u64 {
    let value: u64;
    // SAFETY: reading `TPIDR_EL0` has no side effects.
    unsafe { asm!("mrs {}, tpidr_el0", out(reg) value, options(nomem, nostack, preserves_flags)) };
    value
}

pub fn set_thread_pointer(value: u64) {
    // SAFETY: `TPIDR_EL0` is only read by EL0 and by the switch above; the kernel
    // does not use it.
    unsafe { asm!("msr tpidr_el0, {}", in(reg) value, options(nomem, nostack, preserves_flags)) };
}

/// Panics unless the registers `init_user_registers` set read back as set.
pub fn verify_user_registers() {
    let (cpacr, cntkctl): (u64, u64);
    // SAFETY: reading system registers has no side effects.
    unsafe {
        asm!("mrs {}, cpacr_el1", out(reg) cpacr, options(nomem, nostack, preserves_flags));
        asm!("mrs {}, cntkctl_el1", out(reg) cntkctl, options(nomem, nostack, preserves_flags));
    }
    let sctlr = system_control();
    assert!(
        cpacr == 0,
        "user space: CPACR_EL1 is {cpacr:#x}: FP, SIMD or SVE do not trap"
    );
    assert!(
        cntkctl == 0,
        "user space: CNTKCTL_EL1 is {cntkctl:#x}: EL0 can reach the counter or a timer"
    );
    if has_pmu() {
        let pmuserenr: u64;
        // SAFETY: reading `PMUSERENR_EL0` has no side effects.
        unsafe {
            asm!("mrs {}, pmuserenr_el0", out(reg) pmuserenr, options(nomem, nostack, preserves_flags))
        };
        assert!(
            pmuserenr == 0,
            "user space: PMUSERENR_EL0 is {pmuserenr:#x}: EL0 can reach the performance counters"
        );
    }
    let mdscr: u64;
    // SAFETY: reading `MDSCR_EL1` has no side effects.
    unsafe { asm!("mrs {}, mdscr_el1", out(reg) mdscr, options(nomem, nostack, preserves_flags)) };
    assert!(
        mdscr & MDSCR_TDCC != 0,
        "user space: MDSCR_EL1 is {mdscr:#x}: EL0 can reach the debug communications channel"
    );
    assert!(
        user_sctlr(sctlr) == sctlr,
        "user space: SCTLR_EL1 is {sctlr:#x}, not {:#x}: EL0 can reach SCXTNUM_EL0 or TPIDR2_EL0",
        user_sctlr(sctlr)
    );
    assert!(
        sctlr & SCTLR_SA0 != 0 && sctlr & SCTLR_EL0_MUST_BE_CLEAR == 0,
        "user space: SCTLR_EL1 is {sctlr:#x}: EL0 can do more than ADR 0039 allows"
    );
}
