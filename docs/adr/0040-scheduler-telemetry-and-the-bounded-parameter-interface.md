---
title: "ADR 0040: Scheduler telemetry as a decision trace, and a bounded parameter block for the policy plane"
type: adr
status: accepted
created: 2026-11-30
updated: 2026-11-30
tags: [kernel, scheduler, policy, telemetry, watchdog, models]
---

# ADR 0040: Scheduler telemetry as a decision trace, and a bounded parameter block for the policy plane

## Context

ADR 0002 says the kernel needs "a telemetry interface and a bounded policy
interface" and that a model only adjusts parameters within limits the kernel
enforces. ADR 0037 built the scheduler mechanism and the `Policy` trait and left
three things to this ADR: how a model gets telemetry, how its parameters reach
`pick`, and (with P3) what bounds a policy's time.

What the code has today (read in `main` at `a0a483c`, not assumed):

- **The trait.** `sched::Policy::pick(&mut self, ready: &ReadySet, previous:
  Option<ThreadIndex>, now: u64) -> Choice` (`sched/src/lib.rs`, trait
  `Policy`), `Choice { thread, slice_ticks }`. The only implementation is
  `RoundRobin` (slice `ROUND_ROBIN_SLICE_TICKS` = 2). `pick` is called from
  `threads::on_tick` and `threads::handle_svc` (`kernel/src/threads.rs`) with
  `interrupts::ticks()` as `now`, IRQs masked.
- **The checks.** `Core::checked_choice` (`sched/src/lib.rs`) accepts a choice
  whose thread is in the ready set and whose slice is in `1..=MAX_SLICE_TICKS`
  (100). Otherwise it adds one to `Counters::refused`; a ready thread with a bad
  slice is clamped, a thread that is not ready is replaced by round-robin.
  `refused` therefore counts two different things; ADR 0037's "Decision"
  describes only the second.
- **The counters.** `Counters` has four fields: `preemptions`, `yields`,
  `exits`, `refused` (`sched/src/lib.rs`). `threads::counters()` returns them.
  `rg` finds no reader outside `kernel/src/threads/selftest.rs`: nothing prints
  or exports them.
- **What the counters cannot show.** `Core::reschedule` returns `None` and
  counts nothing when the policy names the thread that was already running
  (`if next == leaving`), so a slice decision that keeps the same thread is
  invisible. When the ready set is empty it runs the idle thread for one tick
  without asking the policy (`(IDLE, 1)`). Nothing records how long a thread
  waited ready, how long it ran, what the ready set was, or how long `pick`
  took. Blocking does not exist (ADR 0037, "Consequences"), so "waiting" today
  can only mean waiting in the ready set.
- **Time.** `interrupts::TICK_HZ` is 100 (a tick per 10 ms, ADR 0035/0037);
  `interrupts::ticks()` reads the `TICKS` atomic. `arch::timer::count()`
  (`kernel/src/arch/aarch64/timer.rs`) reads `CNTVCT_EL0`;
  `interrupts::FREQUENCY` holds its frequency, from `CNTFRQ_EL0` or the device
  tree (`interrupts::start`).
- **Where `pick` runs.** In exception context with IRQs masked. The scheduler
  state is reached through `Exclusive::with` (`kernel/src/threads.rs`), which
  masks IRQs and refuses re-entry. The policy is installed once by
  `threads::init`, which asserts that none was installed before.
- **Output.** `log::line` (`kernel/src/log.rs`) masks IRQs around a whole line;
  ADR 0037 states the cost: about 9 ms for 100 characters at 115200 baud, nearly
  a tick, while QEMU's UART is instant. There is no userspace (K8), no IPC (K9)
  and no UART server (K10).
- **The kernel is soft-float** (ADR 0037): no floating point or SIMD in the
  kernel, which already rules out running a model's arithmetic in it.

What others did, from sources actually opened for this ADR or recorded in
`docs/prior-art.md` (marked in each line):

- sched_ext (Linux; the page `docs.kernel.org/scheduler/sched-ext.html` was
  opened for this ADR through a summarising fetch tool, so wording is
  paraphrase): the BPF scheduler is aborted and tasks go back to the fair class
  on an internal error, a stalled runnable task or SysRq-S; the page names no
  watchdog, no timeout and no detection mechanism, and describes no general
  validation of what `enqueue` or `dispatch` insert beyond a few listed cases
  (an unusable CPU choice is silently replaced; "system integrity is maintained
  no matter what the BPF scheduler does"). A fixed bypass slice
  (`sched_ext.slice_bypass_us`, default 5000 µs) covers load, unload and error
  recovery. Slices are passed as an argument to the insert call. The page warns
  that the callbacks "have no stability guarantees". It describes no channel for
  parameters from user space to the BPF program. The source files that would
  answer the watchdog and validation questions were not read.
- ghOSt, LinnOS, LAKE and SchedCP are summarised in `docs/prior-art.md`
  (abstract level, read in an earlier session); they were **not** reopened for
  this ADR and nothing below depends on a figure from them. LinnOS is the only
  one used, as `prior-art.md` records it: a small model deciding a kernel I/O
  policy within a stated per-I/O inference overhead of 4 to 6 µs (the authors'
  headline claim). It is not evidence about this kernel's costs.

## Decision

### Where the model runs, phase by phase

| Phase | Where the model runs | How its output reaches the kernel |
|---|---|---|
| P2 (traces) | No model. The traces are collected on the host from the serial output of QEMU. | Nothing is written to the kernel. |
| P3 (first model) | Offline on the host: training and inference. | A parameter block present at boot (below). No live channel: nothing inside the system can run a model yet. |
| After K8/K9 | In a userspace policy server, or still offline. | The same block, installed through a call the kernel validates (below). |

**What never enters the kernel:** inference, weights, any model format parser,
floating point, and any computation in `pick` whose cost depends on a model.
`pick` stays a small deterministic function of the ready set, the block and
`now`. The kernel holds mechanism; the model is data that the mechanism checks
(ADR 0002, rule 1).

The loop is therefore **not closed at run time before userspace**: P3 can show
that parameters computed offline from traces change the decisions on a recorded
workload, not that a model adapts live. This is a known limit, not a defect to
hide.

### Telemetry: one record per scheduling decision

The unit is the **decision**, not the tick. A decision is every call of
`Core::reschedule` (preemption, yield, exit), including the ones that keep the
same thread and the ones where the idle thread is chosen without asking the
policy. Ticks that do not end a slice only add to a counter.

**The record** is fixed-size, 64 bytes, defined in the `sched` crate (host
tested, no `unsafe`), produced by `Core` and stored by the kernel:

| Field | Meaning |
|---|---|
| `seq: u32` | Count of records since boot; a gap in `seq` is a loss. |
| `kind: u8` | `Decision`, `Spawn` or `Exit`. |
| `cause: u8` | `Preempted`, `Yielded`, `Exited`, or `Idle` (ready set empty, policy not asked). |
| `previous: u8`, `chosen: u8` | Thread indices; `0xFF` for none. `chosen` is what the kernel applied. |
| `requested: u8` | What `pick` returned; equal to `chosen` unless refused. |
| `flags: u8` | `refused_not_ready`, `slice_clamped`, `params_stale`, `fallback_active` (the last two are used from the parameter block and the watchdog below). |
| `ready: u64` | The ready set given to `pick`, so a decision can be replayed offline. |
| `tick: u64` | `now` as the policy saw it (`interrupts::ticks()`). |
| `counter: u64` | `CNTVCT_EL0` when the decision was made. |
| `requested_slice: u32`, `applied_slice: u32` | In ticks, before and after the clamp. |
| `pick_counter: u32` | Counter ticks spent inside `pick`; saturates. This is also what the watchdog measures. |
| `wait_counter: u32` | Counter ticks the chosen thread spent in the ready set; saturates. |
| `ran_ticks: u32` | Ticks the thread that left had run in this slice. |
| reserved (8 bytes) | Zero; for the generation of the chosen thread and growth. |

**Time stamps.** Two, on purpose: `tick` is the clock the policy sees and the
only one a policy parameter can be expressed in; `counter` is the hardware
counter and gives sub-tick resolution for waiting and for `pick`'s duration.
The counter's frequency is written once in the header of the trace output.
Saturating `u32` fields cap at about 68 s of counter at 62.5 MHz (that
frequency is an assumption to check, see "Not verified").

**Counters.** `Counters` gains, additively: `ticks_seen`, `picks`,
`idle_picks`, `same_thread_picks`, `pick_overruns`, `lost_records`,
`params_installed`, `params_rejected`. `refused` is **split** into
`refused_not_ready` and `slice_clamped` (see "What changes in ADR 0037"). The
counters are always on; the ring is also always on (below), so a boot without
a collector behaves like a boot with one.

**Where they live.** A static ring of 2048 records (128 KiB) in `.bss`, one
producer and one consumer on one core, both under the scheduler's masking
(`Exclusive::with`); the same single-core argument as ADR 0037, with the same
statement that K11 replaces it with a ring per core. 2048 records cover about
20 s at one decision per 10 ms tick. The size is a proposal that P2 checks.

**When it is full:** the new record is **dropped and counted**
(`lost_records`), the ring keeps its oldest unread records, and `seq` shows the
gap. The alternative of overwriting the oldest would keep the most recent
history but would hand the reader a trace whose start moves under it and whose
loss is harder to see; for training data a contiguous prefix with an explicit
gap is preferred.

**The cost accepted in the IRQ path.** Per decision: two reads of `CNTVCT_EL0`
(before and after `pick`), one 64-byte store into a static array, and counter
increments. No allocation, no formatting, no output, no lock beyond the mask
the path already holds. Per tick that does not end a slice: one increment. The
numbers are **not measured**; P2 measures them (task list below). The rule is a
bound, not a figure: the telemetry work must stay constant-time and
allocation-free, and `pick_counter` includes none of it.

**How it leaves the machine**

1. *Today, no userspace.* A `trace_flush()` called from **thread context**,
   never from the IRQ path, drains the ring and writes lines on the serial
   console through `klog!`. The workload decides when (P2 chooses: at its end).
   Format, one line per record, decimal `key=value`, so a host script parses it
   without a binary decoder:

   ```
   trace-begin version=1 counter_hz=<n> tick_hz=100 record_bytes=64
   trace seq=0 kind=decision cause=preempted prev=1 chosen=2 req=2 flags=0 ready=0x6 tick=117 counter=... req_slice=2 slice=2 pick=41 wait=... ran=2
   trace-end emitted=<n> lost=<m>
   ```

   The cost is stated: each line masks IRQs, about 9 ms at 115200 baud
   (ADR 0037), instant on QEMU. That is acceptable for collection under QEMU
   and is **not** a production path.
2. *After K8/K9.* The ring becomes readable by a userspace collector through a
   read-only drain call or a read-only shared mapping, with a cursor. Its exact
   shape belongs to the IPC ADR (K9); this ADR requires only that the reader
   cannot write to the ring or to any scheduler state, and that the same record
   layout is used (`version` in the header changes if the layout does).

**P2 can collect traces with only this**: the decisions, the ready set at each
decision, the policy's raw answer and the kernel's applied one, the waiting and
running times, `pick`'s duration, the loss count and the counter frequency.

### The parameter interface: a block, not a call into `pick`

`Policy::pick` does not change. A new policy, `ParamPolicy`, implements it in
the `sched` crate and reads a **parameter block** it owns; nothing else about
`Policy` is touched.

**What a parameter is.** One entry per thread:

| Field | Limit |
|---|---|
| thread: `ThreadId` (index **and generation**) | Must name a live thread at install time and at `pick`. A reused slot invalidates the entry (`ThreadId` carries the generation for this, `sched/src/lib.rs`); it is dropped and counted. |
| `slice_ticks: u8` | `1..=MAX_SLICE_TICKS`. |
| `rank: u8` | `0..=15`; lower is picked first among ready threads; equal ranks are round-robin. |

and a header: `version`, `epoch: u32` (strictly increasing), `issued_tick: u64`,
`valid_for_ticks: u32` (at most `MAX_PARAM_AGE_TICKS`, proposed 3000 = 30 s),
`entries` (at most `MAX_THREADS`). The block is at most 64 entries of 4 bytes
plus a header: a few hundred bytes, copied, never referenced from outside.

`slice_ticks` and `rank` are the decision space P3 may use; P3's ADR or
commit may narrow it to one of them. Adding a field is a new `version`.

**Starvation bound.** A rank is a priority and would let a thread wait forever.
`ParamPolicy` therefore picks, before looking at ranks, any ready thread that
has waited more than `MAX_WAIT_TICKS` (proposed 50 ticks, to be set from P2's
data); with several, the one that waited longest. The bound is in
`ParamPolicy`, host-tested, so it holds for every block, valid or not. It does
not bind a different `Policy` implementation; that is what the watchdog is for.

**Delivery.**

- Before userspace: a block present **at boot** (built into the image or handed
  over by the loader; the choice belongs to P3, which knows the workload). It is
  installed once, by the same validation as below. There is no run-time write
  path and none is built until a reader of that path exists.
- After K8/K9: a call that takes a block from a process that holds the
  capability for it. Who may hold it is the capability model's question
  (ADR 0007 is the user-permission ADR; the capability ADR does not exist yet).

**Validation and installation.** Done in the call's own context (a thread, not
the IRQ path), on a copy:

1. size and `version` known, `epoch` greater than the installed one, entry count
   within limit, `valid_for_ticks` within limit, no thread listed twice;
2. each entry: field limits above; an entry for a thread that does not exist or
   whose generation is old is **dropped and counted**, the rest stands;
3. a block that fails step 1 is **rejected whole** and counted
   (`params_rejected`): a partly applied block mixes two epochs.

Installation is a swap of two buffers under the scheduler's mask: O(1), and
`pick` never sees a block half-written. The installed block is only read in
`pick`.

**What holds when there is no parameter, or it is invalid or old**

| State | What `pick` does |
|---|---|
| No block ever installed | Round-robin, slice `ROUND_ROBIN_SLICE_TICKS` (ADR 0037). The system boots and works with no model (ADR 0002, rule 2). |
| Block rejected | The installed block stays; if none, as above. |
| Block expired (`now - issued_tick > valid_for_ticks`) | The **whole** block is ignored, round-robin as above, `params_stale` set in the records. No partial use of an old block. |
| Thread without an entry | Default rank 8, slice 2: it is scheduled like any thread, never starved. |
| Entry for an ended thread | Ignored. |

### The limit on a policy's time and failure, and the fixed heuristic

**The fixed heuristic is `RoundRobin` with slice 2** (ADR 0037). It has no state
besides its slice and cannot fail a validation.

**What the watchdog measures.** A `Guarded` wrapper (in `sched`, itself a
`Policy`) holds the primary policy and the fallback. Around each `pick` it reads
the counter. It trips on:

- **time:** `pick_counter` above `PICK_BUDGET` for `OVERRUN_LIMIT` decisions in a
  row (proposed 3). The form is fixed here: an absolute budget in counter
  ticks, with a hard ceiling of one tenth of a tick (1 ms), because a `pick`
  that approaches a tick starves the tick itself. The value under the ceiling is
  P3's, set from P2's measured distribution of `pick`'s duration. This ADR
  invents no figure for it;
- **refusal:** `refused_not_ready` or `slice_clamped` growing by more than
  `REFUSAL_LIMIT` within `REFUSAL_WINDOW` decisions (proposed 8 in 64);
- **a block that keeps being stale** while the policy is in use is not a trip:
  stale falls back by itself, as in the table above.

**What the kernel does when it trips.** It latches `fallback_active`: from the
next decision on, the fallback answers, the primary is not called. The event is
counted and flagged in the trace; the **log line is written from thread context**
at the next `trace_flush` or idle point, because nothing may print in the IRQ
path. The latch is cleared only by installing a block with a newer epoch, never
by itself, to avoid a policy that flaps. The system keeps running; ADR 0002,
rule 2.

**What this cannot do, stated.** `pick` runs with IRQs masked on one core and
cannot be interrupted, so the watchdog detects an overrun only **after** it
happened. A `pick` that never returns stops the system, as a thread that masks
IRQs does (ADR 0037); only a hardware watchdog or a non-maskable interrupt could
end it, and neither exists. A panic in `pick` is a kernel panic. The deterministic
policies in `sched` are host-tested for that reason, and this is why the model
is kept out of `pick`.

### What changes in ADR 0037

ADR 0037 is not reopened. This ADR **supersedes it at one point only**: the
single `refused` counter is split into `refused_not_ready` (a thread that is not
ready, replaced by round-robin) and `slice_clamped` (a ready thread with a slice
outside the limits, clamped). Reason: the code already counts both in
`refused` (`Core::checked_choice`), the ADR text describes one, and the watchdog
needs to tell a policy naming impossible threads from one that asks for long
slices. The mechanism, the validation rules and the trait are unchanged. ADR
0037's "a policy cannot be swapped while running until P3" is answered by the
`Guarded` wrapper (the policy installed at `init` is the wrapper; there is no
replacement of the trait object) and by the block install.

### Gate for the implementation (P2/P3, not this item)

Host unit tests in `sched` for the record fields, the ring (full, wrap, loss
gap), the parameter validation (every rejection and every drop above), the
expiry and the starvation bound, and `Guarded` (trip by time, by refusals,
latch, re-arm by a newer epoch). Boot test: a trace of a known workload is
flushed and checked for `seq` continuity, for `lost=0` at its size, and for
the exact decision order of the existing order phases (ADR 0037's gate). Every
check confirmed by mutation, as in ADR 0037.

## Consequences

- The IRQ path gets two counter reads and a 64-byte store per decision, with
  no measured figure yet. If P2 finds it significant, the record shrinks or the
  `pick_counter` read is made optional; the format has `version` for it.
- 128 KiB of `.bss` for the ring (proposed size), and one more static for the
  parameter buffers.
- Traces from QEMU are only as timing-faithful as QEMU's virtual counter is;
  decisions are repeatable only as far as tick timing is (P2 checks).
- The first model's loop is open: parameters come from the host. Closing it
  waits for userspace.
- `Counters` changes shape (two fields replace one and others are added): the
  one reader, `kernel/src/threads/selftest.rs`, is updated with the
  implementation.
- The serial trace costs IRQ-masked time per line on a real UART and is a
  collection tool only.
- Telemetry carries thread indices, ready sets, counter values and times; no
  addresses, no data from threads. If it ever carries more, it needs its own
  ADR.

## Alternatives considered

Telemetry

- **Counters only** (the status quo). Rejected: no decision context. A model
  cannot be trained on how many preemptions there were, and the same-thread
  pick and the idle pick stay invisible.
- **Sampling on every tick.** Rejected: it records the state, not the decision
  and its answer, and puts a store on every tick instead of every decision.
- **Printing events inline on the serial console.** Rejected: ADR 0037 forbids
  printing in the handler, and a line masks IRQs for most of a tick on a real
  UART.
- **Overwrite-oldest ring.** Rejected for collection (see "When it is full");
  it would be the right choice for a crash flight recorder, which is another
  purpose.
- **A growable buffer on the heap.** Rejected: handlers must not allocate
  (ADR 0037).
- **Binary framing over serial.** Rejected for now: a text line parses with a
  few lines of Python and can be read by the user; the size is irrelevant under
  QEMU. Revisit if P2 shows the flush time matters.
- **A second console (virtio) or UART server.** Rejected for now: needs
  drivers that K10 provides.
- **QEMU's own tracing from the host.** Not evaluated beyond this line; it
  would not exist on hardware or inside the running system, which is where the
  telemetry has to keep working.
- **A read-only mapping for a userspace collector.** Kept as a candidate for
  K9's ADR, not decided here.

Parameter interface

- **The model inside `pick`.** Rejected by ADR 0002, and by the soft-float
  build and the time bound.
- **Loading verified code, as sched_ext does with BPF.** Rejected: the project
  has no BPF or verifier, ADR 0001 recorded sched_ext as the reason Linux
  would be the faster path, not as the design, and the page read warns that the
  interface has no stability guarantee. A block of validated numbers needs no
  verifier.
- **A policy that edits the thread table or owns the queue.** Rejected in
  ADR 0037.
- **Parameters keyed by `ThreadIndex`.** Rejected: slots are reused, so a late
  block would steer the wrong thread. `ThreadId` with generation is used.
- **Applying a block partly, entry by entry, even when its header is invalid.**
  Rejected: mixed epochs, no way to say what the policy is running.
- **Writing parameters live into the buffer `pick` reads.** Rejected: torn
  reads; the double buffer and O(1) swap avoid them.
- **Unbounded priority.** Rejected: starvation; the wait bound is in
  `ParamPolicy`.
- **No expiry.** Rejected: an offline model's numbers describe a workload that
  has moved on; a block with no age lives forever.

Watchdog

- **Aborting a slow `pick`.** Not possible: IRQs are masked on one core, FIQ has
  no handler (ADR 0037); it would need a non-maskable interrupt.
- **A hardware watchdog.** Not available in K7; outside this item.
- **Refusal count only (as ADR 0037 left it).** Rejected as the only signal: a
  slow policy that always answers correctly would pass.
- **Automatic re-arm after a quiet period.** Rejected: a policy that is bad on
  a periodic workload would flap; a newer epoch is an explicit act.

## What this ADR does not decide, and known limits

Not decided:

- The policy planes other than scheduling (memory, I/O, power); telemetry and
  parameters for them need their own ADRs.
- Which decision P3 trains for, and the final parameter fields (here: slice and
  rank, narrowed by P3); the values of `PICK_BUDGET`, `MAX_WAIT_TICKS`,
  `MAX_PARAM_AGE_TICKS`, the ring size and the watchdog limits, which are
  proposals or forms until P2 measures.
- The call and the capability that install a block after K8/K9, and the shape of
  the read-only drain (K9 and the capability ADR).
- How the block gets into the image before userspace (P3).
- Multi-core telemetry and parameters (K11: per-core rings and blocks).
- Hardware watchdog or NMI.
- Where model weights come from and their licences (ADR 0005 says weights carry
  their own).

Known limits:

- A hung `pick` or a thread that masks IRQs stops the machine undetected.
- The watchdog sees an overrun after it happened.
- The loop is open before userspace; P4's comparison replays a recorded workload
  with parameters set, and a different policy changes the workload that follows
  its decisions, so a replay of the trace cannot tell what the other policy
  would have seen. P4 must run each policy live under QEMU, not only read traces.
- The tick (10 ms) is the coarsest clock the policy sees; the counter is finer
  but not a parameter unit.
- Observer effect: telemetry runs in the path it observes.
- Soft-float: no model arithmetic in the kernel, ever, by build.

## Not verified

- QEMU's virtual counter frequency on the gate's machines (62.5 MHz is a
  recollection, not read here); P2 reads `CNTFRQ_EL0` from the boot's own line.
- That QEMU's counter tracks host time in a way that makes `wait_counter` and
  `pick_counter` meaningful under TCG; P2 checks.
- sched_ext's actual watchdog and validation: the page does not say, and the
  source was not read.
- The third-party results in `docs/prior-art.md` are the authors' claims at
  abstract level and were not reopened.
- No cost in this ADR is measured.

## Tasks for P2 (measurements this ADR needs)

1. Cost per decision of the two counter reads and the record store (counter
   ticks, many decisions, with and without telemetry).
2. Distribution of `pick`'s duration for `RoundRobin` and `ParamPolicy` (to set
   `PICK_BUDGET`).
3. Fill and loss rate of the ring at slice 1 and 2 on the workloads chosen, to
   size it.
4. The counter frequency on every machine of the gate; whether the `u32`
   fields saturate.
5. The time to flush a full ring over QEMU's serial.
6. Repeatability: the same workload twice, how much the decision sequence
   differs (training data depends on it).
7. The wait-time distribution to set `MAX_WAIT_TICKS`.

## Decisions for the user

- Per-decision records with a drop-newest ring (not overwrite-oldest).
- Parameters are a validated block of `slice_ticks` and `rank` per `ThreadId`,
  expiring and swapped atomically, with the wait bound in `ParamPolicy`.
- No live parameter path before userspace; a block present at boot.
- The watchdog trips on time or refusals, latches the fixed round-robin, and
  re-arms only with a newer epoch.
- This ADR supersedes ADR 0037 only in splitting `refused`.
