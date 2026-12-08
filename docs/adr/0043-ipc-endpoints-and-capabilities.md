---
title: "ADR 0043: IPC and capabilities: synchronous endpoints, a per-process capability table, badges, and a blocked state in the scheduler"
type: adr
status: accepted
created: 2026-12-08
updated: 2026-12-08
tags: [kernel, ipc, capabilities, scheduler, userspace, security]
---

# ADR 0043: IPC and capabilities: synchronous endpoints, a per-process capability table, badges, and a blocked state in the scheduler

## Context

K9 is the item that makes the microkernel of ADR 0001 a microkernel: until now
a process can only talk to the console. The criterion is two sentences: two
user programs exchange a message; a call without the capability is refused.
Behind them the roadmap and the accepted ADRs leave a list of open questions
(read from the files, not assumed):

- **ADR 0001**: the kernel holds address spaces, threads, IPC, capabilities and
  interrupt routing; drivers and filesystems are servers. **ADR 0002**: the
  kernel is mechanism; policy and models stay outside it, and a capability
  broker validates the actions of the intent shell. **ADR 0014**: resources are
  path-free; a program is given what it may use, it does not look names up.
- **ADR 0007**: two layers. The kernel decides with capabilities whether a
  program may use an object; the servers decide with users, groups and
  permission bits whether a person may. "The kernel never learns what a user
  is", and K9 "has to let a server tie a capability to the user it was issued
  for". The AI acts with the intersection of the user's rights and the action's
  capability, never the union.
- **ADR 0039 (K8)** gives a process one address space and **exactly one thread**
  of the scheduler; the process table is indexed by thread-table index; a
  system call is `svc #0`, number in `x8`, arguments `x0`-`x5`, result `x0`, all
  other registers preserved, errors `< 0` (`-1` to `-3`); the kernel never
  dereferences a user pointer (it walks the process's table and copies through
  the linear map, `mmu::user_chunks`); a refused call returns an error and only
  a fault kills; no call blocks; **nothing outside a process can kill it**. It
  left to K9: the blocked state, the capabilities a process holds, who may kill
  a process from outside, and the process table meaning "a thread of this
  process".
- **ADR 0037** gives the scheduler states `Free`, `Reserved`, `Ready`,
  `Running`; the `Policy` trait sees only the ready set and must not block;
  and says that "blocking comes with IPC (K9), and with it the policy may need
  to know why a thread is not ready".
- **ADR 0040** (accepted, not yet implemented: telemetry is P2) left to K9 the
  shape of the read-only drain of the telemetry ring by a userspace collector,
  and the capability that authorises installing a parameter block.
- The code: `sched::Core` keeps `State` per entry and a one-word `ReadySet`;
  `threads::apply` copies the 304-byte `TrapFrame` of the outgoing thread into
  `frames[from]` and the incoming one's out, then calls `process::activate`;
  `syscall::handle` has the frame of the caller in hand and may edit it before
  the return; one core, exclusion by IRQ mask (`Exclusive`).

### What other systems do (and what was not verified)

Read for this ADR, by fetching the pages named. Anything not listed was **not
read** and is not claimed.

- **seL4** (`github.com/seL4/seL4`, `manual/parts/{ipc,cspace,objects,
  notifications,io,threads}.tex`; the manual's PDF could not be read as text).
  Endpoints are a synchronous, blocking rendezvous; `Call` blocks until the
  reply and creates a reply capability; messages travel in message registers
  and the IPC buffer; endpoint capabilities carry a badge delivered to the
  receiver; capabilities live in a CSpace of CNodes addressed by an integer
  (CPtr); rights are Read, Write, Grant, GrantReply; `Mint`/`Mutate` can only
  reduce rights; `Revoke` deletes the children in a capability derivation tree;
  capabilities cross in the IPC buffer when the endpoint capability has Grant;
  notifications are a word of flags signalled and waited on, and an interrupt
  is delivered as a notification through an `IRQHandler` capability. **Not
  found in what was read:** what happens to a thread blocked on an endpoint
  that is deleted; the numeric message limit; the TCB state names.
- **Zircon/Fuchsia** (`fuchsia.dev` pages on handles, channels, concepts, jobs
  and rights). A handle is a per-process 32-bit value checked against the
  calling process's table, the object type and the rights; the page does not
  claim it is unforgeable and says closed values may be reused. Rights are per
  handle, `zx_handle_duplicate` and `zx_handle_replace` can reduce them, a
  handle crosses in a channel message and needs `ZX_RIGHT_TRANSFER`. Channels
  are two queues of datagrams, with a call that waits for a reply matched by a
  transaction id. No revocation of a handle already given away was found.
  Processes are created inside a job and killing needs `ZX_RIGHT_DESTROY` on
  the task handle. **Not read:** channel size limits, peer-closed behaviour of
  channels, interrupts and device memory.
- **QNX Neutrino** (`qnx.com/developers/docs/8.0`, system architecture pages on
  IPC, synchronous messaging and channels; `MsgReceive` and `_msg_info`).
  Send-, receive- and reply-blocked states; a client blocked on a server that
  "fails, exits, or disappears" becomes ready and its `MsgSend` reports an
  error; a channel and a connection are small per-process integers; the
  receiver learns the sender's pid and a client id, no uid. **Not read:**
  `MsgSend`, `MsgReply` and `ConnectAttach` reference pages, priority
  inheritance, pulses.
- **L4** (Liedtke's rendezvous IPC, thread ids as unforgeable sender names,
  IPC restriction): **not read**. It is not cited as a source for anything
  below.

## Decision

### The message model: synchronous endpoints with call and reply

- An **endpoint** is a kernel object: a meeting point with a queue of blocked
  threads. A process does not send to a process or a thread, it **calls an
  endpoint through a capability**. Three calls move messages: `call`, `recv`,
  `reply`.
- **Rendezvous, no kernel queue of messages.** `call` sends and then blocks
  until the reply; `recv` blocks until a call arrives; `reply` never blocks.
  A message is **copied once, at the rendezvous, from the caller's memory to the
  receiver's memory**; the kernel stores no message, so it allocates nothing
  and cannot run out of memory for messages. The caller's words stay where
  they are, in its blocked thread's saved frame and its own pages, which
  nothing can change while it is blocked (one thread per process, and a
  process can be ended from outside only by the kernel's own `process::kill`,
  which first takes it out of every queue: see "Ending a process from
  outside").
- **Message**: up to **256 bytes** (the limit of `write`, ADR 0039) in a user
  buffer, plus **at most one capability** (below). No other format: bytes are
  the server's protocol. A zero-length message is allowed. Larger data is not a
  K9 feature (see "What K10, K12 and K13 need").
- **One call at a time per thread, one caller at a time per server thread.**
  A server thread that has received a call must `reply` before it receives
  again (`recv` with a call pending returns `BUSY`): the pending caller is a
  slot in the IPC state of the server's thread (`ipc` crate), not a queue, and it is what authorises
  `reply`. No reply capability is created. Servers with concurrency need
  several threads in one process, which is a later item (below).
- **A `call` that cannot be delivered is not queued silently**: it blocks until
  a receiver exists, the endpoint loses its last receiver (`DEAD`), the
  receiver replies, or the receiver dies (`PEER_DIED`). There are **no
  timeouts and no non-blocking variants** in K9 (a blocked caller can only be
  released by those events; the limit is stated below). No notification object
  either: K10 adds it with the interrupt delivery.
- **What happens when a side dies** (the rule that stops a death from hanging
  the other side; every case is a gate test):

  | Who dies | State of the other | Result |
  |---|---|---|
  | A caller blocked in the endpoint's queue | server (anywhere) | removed from the queue; nothing else |
  | A caller already received (waiting for the reply) | server holds it as pending | the server's pending slot is cleared; its later `reply` returns `NO_CALLER` |
  | A server holding a pending caller | caller blocked for the reply | the caller wakes with `PEER_DIED` |
  | A server blocked in `recv` | callers | nothing: the endpoint stays while any capability names it |
  | The last holder of a `RECV` capability closes it (or dies) | callers queued on the endpoint | all wake with `DEAD` |
  | The last holder of a `SEND` capability closes it (or dies) | a server blocked in `recv` | it wakes with `DEAD` |

  A death is by `exit`, by a fault (only a running process can do either) or by
  the kernel's `process::kill` (the only way a *blocked* process dies; below).
  Dying closes every capability of the process (so
  the last two rows follow from the first four) before its frames are freed.
  A holder that wants to hear that its clients are gone keeps a `RECV`-only
  capability and closes the one `endpoint_create` returned (which has all
  rights, `SEND` included).
- **A delivery that fails.** At a `recv` rendezvous, if the receiver's buffer is
  too small or its table cannot take the capability, `recv` returns
  `BUFFER_TOO_SMALL` or `NO_SPACE` and nothing is delivered or moved; the
  **caller wakes with the same error** (no one else would ever resolve its
  call) and the server goes on. In `reply` the same failures (a reply longer
  than the caller's reply buffer, the caller's table full) return the error **to
  the server**, move nothing, and leave the caller **pending**: the server may
  `reply` again with a smaller message or without the capability, or die, which
  wakes the caller with `PEER_DIED`.
- **Limits**: 64 endpoints in a static pool (generation and capability counts
  each), 256 bytes, one capability, a queue bounded by the 62 threads.
  Exhaustion returns `NO_SPACE`; nothing is allocated from the heap.

### What a capability is

- **Kernel representation.** A capability is an entry in the **capability table
  of one process**: a static array of 32 slots, inside the process record
  (`kernel/src/process.rs`). A slot holds `{object, rights, badge,
  generation}`. `object` is an endpoint id: an index plus the **object's own
  generation**, so a capability to an endpoint that was freed and reused is
  dead, not an alias. K9 has one kind, implicit (`Capability` names an
  `EndpointId`); the kinds K10, P2 and P3 add turn `object` into a tagged
  value and add the kind check (below).
- **What the process sees.** A **handle**, a `u64`: the slot index in the low
  8 bits and the slot's **generation** above them. The generation starts at 1
  and **increases each time the slot is freed**, so handle 0 is never valid and
  a handle kept after `cap_close` (or after the slot was reused) is refused.
  A handle is **a name in the caller's own table, not a secret**: nothing in the
  kernel lets one process use another's table, so guessing a handle gains
  nothing the process does not hold already. What stops forging is that the
  authority is the table entry, which only the kernel writes, and that the
  generation makes a stale or invented value fail. (This is the Zircon and
  seL4 shape, with a generation in the value that Zircon's page does not give
  and that the kernel's `ThreadId` already uses.)
- **Initial capabilities.** A process starts with whatever the kernel put in its
  table when it spawned it, **in slots 0, 1, 2, … in order**, each with generation
  1, so the first handle is `0x100`, the second `0x101`. That order is ABI: the
  program knows its own handles. In K9 only the kernel spawns processes
  (`process::spawn_with(name, image, grants)`): the gate's boot test is the
  "supervisor". Spawning from userspace is K9b (below).
- **Rights** (a bit set; an operation needs all the bits it names):

  | Right | Allows |
  |---|---|
  | `SEND` | `call` on the endpoint |
  | `RECV` | `recv` on the endpoint |
  | `DUP` | `cap_dup` of this capability, with equal or fewer rights |
  | `MINT` | `cap_mint` (below); only on a capability with badge 0 |
  | `TRANSFER` | sending this capability in a message (it is **moved**) |

- **Creation.** `endpoint_create` returns a capability with all rights and
  badge 0. The endpoint **counts against its creator until the endpoint is
  freed** (not until the creator closes its capability): a quota of 4
  endpoints per process, so one process cannot take the pool of 64, and the
  creator's death frees the quota whatever others still hold. Creation
  is **ambient** (no capability needed): an endpoint nobody else holds is
  harmless, and the quota bounds the cost. This is a deliberate exception to
  "no call without a capability" and the table of alternatives gives the other
  reading.
- **Reduction and copy.** `cap_dup(handle, mask)` makes a new slot whose rights
  are the source's `&` `mask` (a bit the source lacks is silently not granted,
  as in seL4's `Mint`; a mask with a bit the kernel does not define returns
  `BAD_ARGUMENT`), the same object and the same badge. It needs `DUP`.
- **Badge.** `cap_mint(handle, mask, badge)` is `cap_dup` that also sets the
  **badge** (a `u64` the kernel stores and never interprets). It needs `MINT`
  and refuses a source whose badge is not 0, and **no call changes a badge
  afterwards**: dup and transfer keep it. The receiver of a call is handed the
  badge of the capability the caller used, which the caller cannot choose or
  alter. This is the endpoint badge of seL4, and the answer to "who is
  calling" without the kernel knowing users (below).
- **Passing a capability in a message.** The caller (or the server, in a
  reply) names one of its handles. The capability **moves**: it is removed from
  the sender's table and installed in the first free slot of the receiver's
  table, at the rendezvous, atomically with the copy of the bytes; the
  receiver gets the new handle in a register. It needs `TRANSFER`. A `call`
  checks the handle to send (it exists, has `TRANSFER`) **before it blocks**,
  with the other arguments, and **refuses with `BAD_ARGUMENT` a send of the very
  capability the call goes through** (it would move the slot the call is using). To keep a
  copy or to hand over less, `cap_dup` first and send the duplicate. If the
  rendezvous fails (the receiver's table is full: `NO_SPACE`, the receiver's
  buffer too small, a dead side) nothing moved, and both sides are told.
- **Revocation.** The kernel has **no revocation of a capability already given
  away** (no derivation tree). Closing (`cap_close`, or the death of the
  holder) removes one reference; the endpoint is freed when its last
  capability is gone. A server revokes a client in the way that matches ADR
  0007: it forgets the badge, so a client with a `SEND` capability to its
  endpoint is answered with an error by the server and no more. Revocation
  *by the kernel* of everything derived from a capability (seL4's `Revoke`) is
  not built: no K10-K13 use needs it, and one cannot be shown by a gate that
  does not yet exist. This is the alternative recorded below; if the AI broker
  of ADR 0002 turns out to need time-limited capabilities, a superseding ADR
  adds it.
- **What the kernel checks on every call that takes a handle**, in this order,
  each failure a distinct error and the program goes on:
  1. the index is below 32 and the slot is in use (`BAD_HANDLE`);
  2. the generation matches (`BAD_HANDLE`: a stale handle is not told apart from
     an invented one, so the error says nothing about what once existed);
  3. the object is live (`BAD_HANDLE`; from K10 also: of the kind the call needs);
  4. the rights the call needs are all present (`NO_RIGHT`);
  5. then the call's own arguments and user pointers (K8's walk, `BAD_POINTER`,
     `TOO_LONG`).

  Steps 1-4 are one function of the table (`Ipc::check` in the `ipc` crate, host-tested), used
  by every call that needs a right or a live object. `cap_close` and the move
  of a capability in a message use only the table's slot and generation
  (steps 1 and 2): they need no right.

### How a server ties a capability to a user (ADR 0007)

The kernel stores a badge and delivers it; it does not know what a badge
means. The pattern that follows, for K12 and K13 to use and K13's ADR to fix:

1. A server (say the filesystem server) creates its endpoint, keeps `RECV`,
   and hands a `MINT`-capable `SEND` capability to a **session service** (the
   login or session manager of K13, whose job is to authenticate a person).
2. When the session service starts programs for a user, it `cap_mint`s one
   capability **per session** with a badge it chose, gives it to the program
   (K9b's spawn, or in a message), and tells the server (over another
   capability) "badge 77 is uid 1000, groups ...", or the server asks the
   session service. The table badge → user lives in the **server**; the kernel
   holds only the `u64`.
3. Every call the server receives carries the badge of the capability it came
   through. The client cannot forge it: the badge is in a kernel table slot it
   cannot write, and no call alters it. The server applies its permission
   bits to that user, which is exactly ADR 0007's second layer. A program
   started for a user receives only capabilities that the user's permissions
   allow, because the session service is the one who gives them out.
4. Revoking a session is the server forgetting the badge.

The AI's narrowing (ADR 0002) is a `cap_dup` with fewer rights (and, where a
server offers it, a different badge for a narrower session). A capability
passed to another program carries its badge, so the authority travels with
it; that is the capability model, and what a user's program may give away is
the user's own policy decision.

The kernel exposes **no pid to the receiver** (QNX does). A pid is a reusable
name and a second identity that servers would be tempted to trust; the badge
is the only identity, and it is the capability's.

### Blocking in the scheduler (this ADR amends ADR 0037)

`sched::Core` gets a fifth state, **`Blocked`**, and the core two operations:

- `block(policy, now) -> Switch`: the running thread becomes `Blocked`, is **not**
  put back in the ready set, and the policy chooses among the others (the idle
  thread when the set is empty, as already). The cause is a new `Cause::Blocked`;
  the counters gain `blocks`.
- `wake(id)`: a `Blocked` thread becomes `Ready` and enters the ready set. It
  **does not switch**: the woken thread runs when the policy next picks it, so
  a wakeup never preempts and the order of events in a gate is fixed by the
  protocol, not by the speed of the host. A stale `ThreadId` (the generation of
  ADR 0037) is refused, and waking a thread that is not blocked is a
  kernel bug (`assert!`).

**The `Policy` trait does not change.** It still sees only the ready set, so a
blocked thread cannot be picked, takes no slice and is not charged for the time
it waits; this is the property "a blocked thread consumes no slice". ADR 0037's
open point ("the policy may need to know why a thread is not ready") is
answered thus: it does not need to, because blocked threads are absent from its
input; **the telemetry of ADR 0040 records `blocked` as a cause of the switch
and the count of blocked threads**, a field added when that record is built
(P2), with no change to `pick`.

**What the kernel keeps outside `sched`.** Which endpoint a thread waits on,
and why (queue, reply), is the IPC state in `kernel/src/process/messages.rs` and the
`ipc` crate (host-tested: endpoint pool, queues, capability table and the
state machine of the rendezvous), not the scheduler's: `sched` knows
blocked/not blocked and nothing about endpoints (ADR 0002: the scheduler is
mechanism and does not know IPC). The kernel completes the system call of a
blocked thread **by writing its saved frame** (`x0` and the other outputs)
before `wake`, so the thread returns from `svc` with the answer; a new
`threads::with_frame(index, f)` is the only way and a blocked thread's frame
is not otherwise touched.

**Kernel threads do not block** (they keep polling with `yield_now`, ADR 0037);
only a process blocks, from a system call.

**When everything is blocked** the idle thread runs; the kernel does not detect
the deadlock (see the limits).

### Ending a process from outside: a kernel function in K9, a capability in K9b

A process blocked in `call` or `recv` cannot exit or fault, so the deaths the
table above lists for blocked processes need a way in from outside. K9 gives
the **kernel** one and no process one: `process::kill(id)`, callable only from
kernel code (the gate's boot test, and K10, whose criterion is killing the
server). It takes the thread out of the endpoint queue or clears the pending
caller slot it is in, closes its capabilities (waking what the table says),
ends its thread, and only then frees its frames, in that order. It is safe
because it runs with IRQs masked on one core while the victim is not running
(it is `Blocked` or `Ready`), and a victim that is *running* is the caller's own
thread and uses `exit`.

**This amends `sched` (ADR 0037) alongside `block` and `wake`:** `Core::exit`
ends only the *current* thread. The core gains `terminate(id)`, which takes a
`Ready` or `Blocked` thread that is not running to `Free`, removes it from the
ready set and increases its generation; refused for a stale id, for the running
thread and for the idle thread.

### Process creation, kill and wait from userspace: not in K9

ADR 0039 left "who may kill a process from outside" to this ADR. The decision
is to **leave it to a named item, K9b**, and say what it will be so that K9's
tables do not need to change:

- K9 has no `process_spawn`, `kill` or `wait` **system call**. In K9 the kernel starts every
  process, with its capabilities, and the kernel's own threads observe
  `process::finished`, as now.
- K9b adds a `Process` kind to the capability table (K9's table has one implicit
  kind), with rights `KILL` and `WAIT`. A program that spawns another
  receives such a capability for the child (and only for it), and
  `process_spawn(image, grants)` itself needs a `Spawner` capability: who may
  create processes is a capability, not an ambient right. Zircon's job
  handle with `DESTROY` is the same shape; its job hierarchy is not adopted.
- K13 depends on it (the session service starts programs for users), K10 and
  K12 do not (the kernel spawns the first servers from a manifest compiled into
  the image, and K10's criterion, killing the server, is done by the kernel).

### The process table and threads in a process (this ADR amends ADR 0039)

ADR 0039 said K9 "will need the process table's index to mean a thread of this
process". It does not: K9 keeps **one thread per process**, so the table stays
indexed by thread-table index, and a process now also carries its capability
table, while the IPC state per thread (blocked on what, the pending caller) is
in the `ipc` crate, indexed by the same thread index. Several
threads in one process, which concurrent servers need, are a later item with
its own ADR, and that is when the capability table moves from "the record of
the thread" to "the record of the process shared by its threads". Until then
the "no `Process` object, a process is a thread plus a root" model of ADR
0039 is unchanged.

ADR 0039's "No call blocks" is amended: `call` and `recv` block (the thread is
`Blocked` and the process's lower half stays as it is); the others do not. Its
"nothing outside a process can kill it" is unchanged in K9 and answered by K9b.

### System call ABI (extends ADR 0039)

The convention is ADR 0039's: `svc #0`, number in `x8`, arguments `x0`-`x5`,
result in `x0`, a negative result is an error. **One extension:** the calls
below that return more than one value say which of `x1`, `x2` they write; every
other register is preserved as before, and a blocked call returns with its
outputs written by the kernel when it wakes. Numbers 0-2 are K8's.

| `x8` | Name | Arguments | Result |
|---|---|---|---|
| 3 | `endpoint_create` | none | `x0` = handle (all rights), or `NO_SPACE` |
| 4 | `cap_dup` | `x0` = handle, `x1` = rights mask | `x0` = new handle |
| 5 | `cap_mint` | `x0` = handle, `x1` = rights mask, `x2` = badge | `x0` = new handle |
| 6 | `cap_close` | `x0` = handle | `x0` = 0 |
| 7 | `call` | `x0` = endpoint handle (`SEND`), `x1` = message pointer, `x2` = length, `x3` = reply buffer, `x4` = reply capacity (above 256 counts as 256), `x5` = handle to send (0 = none) | `x0` = reply length; `x1` = handle received with the reply (0 = none) |
| 8 | `recv` | `x0` = endpoint handle (`RECV`), `x1` = buffer, `x2` = capacity (above 256 counts as 256) | `x0` = message length; `x1` = badge; `x2` = handle received with the message (0 = none) |
| 9 | `reply` | `x0` = message pointer, `x1` = length, `x2` = handle to send (0 = none) | `x0` = 0 |

Numbers 10-15 are reserved for K9's follow-ups and 16 and up for the kinds
other items add (telemetry, parameters, devices, process control); an unknown
number is `UNKNOWN_CALL`, as now. Errors (K8's `-1` to `-3` stand):

| Value | Name | Meaning |
|---|---|---|
| `-4` | `BAD_HANDLE` | no such capability (index, generation, liveness or kind) |
| `-5` | `NO_RIGHT` | the capability lacks a right the call needs |
| `-6` | `DEAD` | the endpoint has no one on the other side any more |
| `-7` | `PEER_DIED` | the server died holding this call |
| `-8` | `NO_CALLER` | `reply` with no pending caller (none, or it died) |
| `-9` | `BUSY` | `recv` while a call is pending a reply |
| `-10` | `BUFFER_TOO_SMALL` | the receiver's buffer cannot hold the message |
| `-11` | `NO_SPACE` | a table is full: capabilities (32), endpoints (64 or 4 per process) |
| `-12` | `BAD_ARGUMENT` | an undefined rights bit, or a reserved value |

- **User pointers** (message, reply buffer, receive buffer) are checked and
  copied **by the K8 path**: `mmu::user_chunks` over the process's own table,
  `ptr + len` with a checked add, never above `USER_END`, the output buffers
  writable, a zero length never checked. A `call` validates its message and its
  reply buffer **before** it blocks (an error returns at once and the program
  goes on); `recv` validates its buffer before it blocks. At the rendezvous
  the kernel copies from the caller's pages to the receiver's, through the
  linear map, one chunk at a time in a 256-byte kernel buffer, with IRQs
  masked as every handler runs (bounded: 256 bytes). Nothing dereferences a
  user pointer.
- **A refused call returns an error and the process goes on**; only a fault
  kills (ADR 0039). A handle is never a fault.
- A blocked call is **not** restartable by the kernel and does not run again on
  wake: the kernel writes the result into the saved frame, so the instruction
  after `svc` runs with the answer.

### What K10, K12 and K13 will need from this design

| Need | K9 delivers? | Where it goes |
|---|---|---|
| Servers that receive requests and answer, with an identity for the client | **Yes**: endpoints, `call`/`recv`/`reply`, badges | |
| A server holds only the authority it was given | **Yes**: per-process table, rights, `cap_dup` | |
| Dead peer handling (killing a server does not stop the kernel) | **Yes**: the table above | |
| **Device memory mapped into a server** (K10's UART registers) | No | K10's ADR: a `DeviceMemory` capability kind (a physical range and rights, created by the kernel at spawn from the device tree) and a `map` call that puts Device pages in the lower half, using `UserBuilder` with a device permission |
| **Interrupt delivery to a server** (K10) | No | K10's ADR: a `Notification` kind (a word of flags, signal and wait, as seL4's) and an `Interrupt` kind that signals it. This is where a non-blocking and a waiting-on-either wait are decided; K9's `call`/`recv` do not |
| **Shared memory or messages larger than 256 bytes** (K12 file data) | No | K12's ADR: a `Memory` kind (frames, mapped by capability) or a larger copy limit with chunked copy. The table and the kind enum are the place; K9 does not pick, because the first server to need it is the one that knows its sizes |
| Starting programs for a user, killing, waiting | No | **K9b**, above, before K13 |
| Per-user policy | **Not the kernel's** | K13: session service, server-side badge → user table, as above |
| Telemetry read (ADR 0040) | **The decision**, not the code | P2 builds the ring; its read is a `Telemetry` kind with a `READ` right and a **drain call** `telemetry_read(handle, buffer, capacity, cursor)` that copies records through the K8 user-pointer path and never writes the ring: a call and a cursor, not a shared mapping, because K9 has no shared memory and a call can be refused by the same checks as all others |
| Install a parameter block (ADR 0040) | **The decision**, not the code | P3 builds `ParamPolicy`; installing is a `SchedControl` kind with an `INSTALL` right and a call `sched_install_params(handle, pointer, length)` that copies the block (up to its own limit, larger than 256 bytes: a number set by that ADR, and the copy loops by chunk) and validates it as ADR 0040 says. The capability is given by the kernel at spawn to the policy server and to no other; **no ambient right and no root user** can install it |

K10's criterion (the server prints the banner and killing it does not stop the
kernel) is reachable with K9 plus K10's two additions; K12's with K9 plus the
`Memory` decision; K13's with K9b.

## The gate

Every boot of the gate runs the K9 test after K8's, from a kernel thread that
starts the programs with `process::spawn_with(name, image, grants)` and polls
`finished`, as K8's test does. The order of the output is fixed by the
programs' protocol (a call and its reply), never by time. Each check is
confirmed by mutation before the pull request.

1. **Two programs exchange a message**: a server and a client; the client
   `call`s "ping", the server `recv`s, prints it and its badge, `reply`s "pong",
   the client prints the reply. The lines come out in the protocol's order, in
   both orders of start (client first: the call blocks in the queue; server
   first: the receive blocks).
2. **Refusals, each printed by the program, which then goes on**: a call with no
   capability at all (`BAD_HANDLE`), with a forged handle, with a stale handle
   (the same slot after `cap_close` and reuse), with a handle of the right
   index and a wrong generation, with a capability that lacks `SEND`
   (`NO_RIGHT`), a `recv` without `RECV`, a `cap_dup` without `DUP`, a send of
   a capability without `TRANSFER`, a dup that asks for a right it lacks (not
   granted), a mask with an undefined bit (`BAD_ARGUMENT`), a `reply` with no
   caller, a `recv` while a call is pending, a message of 257 bytes, a bad
   pointer.
3. **Badges**: two clients with different badges get different badges at the
   server; a client that mints from a badged capability is refused; a dup keeps
   the badge.
4. **A capability in a message**: a client sends a capability in a call and the
   server calls through it; the capability left the sender's table; a server
   answers a call with a capability of its own. A message whose capability
   cannot be installed (full table) moves nothing and is refused on both
   sides (`ipc_full_server`, `ipc_full_client`); `BUFFER_TOO_SMALL` is not
   shown by a boot program.
5. **Blocking**: a thread blocked in `recv` is not in the ready set and takes
   no slice (its preemption count and the scheduler's `blocks` counter do not move
   across several ticks while the rest of the system runs), and a `call`
   wakes it, which the scheduler asserts can happen only once; the policy never names a blocked thread
   (`sched` host test over every state).
6. **Death** (a blocked program is ended by the boot test's `process::kill`): (a) a server that dies while a caller waits for its reply wakes the
   caller with `PEER_DIED`; (b) a caller that dies while queued leaves the
   endpoint working for the next one; (c) a caller that dies after being
   received makes the server's `reply` return `NO_CALLER` and the server goes
   on; (d) the last `RECV` holder dying wakes queued callers with `DEAD`; (e) the
   last `SEND` holder dying wakes a blocked server with `DEAD`. The kernel and
   the other process continue every time.
7. **Nothing leaks**: after every process of the boot test has ended, the free
   frame count equals the count before (K8's check), and the endpoints in use
   and capability slots in use are 0.
8. **Host tests** (`ipc` and `sched` crates): every row of the death table over
   the state machine, the capability table's checks in their order and the
   generation, queue order and bounds, the new `Core::block` and `wake` over every state and
   stale ids, and a property test that no state sequence leaves an endpoint
   count wrong. Rights reduction, the badge rules and the all-or-nothing move
   of a message live in the kernel (`process/messages.rs`) and are shown by the
   boot test only (`ipc_refused`, `ipc_badge_server`, `ipc_badge_dup`, `ipc_badge_mint`, the transfer programs).
9. **Existing boots unchanged**, except for the lines this ADR adds; the
   `grep` patterns work in the BSD grep of macOS and GNU grep.

Mutations the pull request lists and runs: skip the generation check, skip a
rights check, let `cap_mint` reset a badge, deliver a different badge, skip the
removal of a dead caller from the queue, skip closing capabilities on death,
make `wake` also switch, put a blocked thread back in the ready set, move the
capability before checking the receiver's table, skip the pointer check on a
reply buffer.

## Consequences

- The kernel gains a capability table per process, a pool of 64 endpoints, three
  state machines (queue, rendezvous, death), a `Blocked` state in `sched` and
  seven calls. It stays mechanism: no policy about who may talk to whom
  beyond "holds a capability with the right", and no notion of a user.
- **ADR 0037 is amended** in one place: its scheduler states gain `Blocked`
  and its `Cause` gains `Blocked`; `Policy` is untouched. ADR 0040's record
  gains a cause value when it is built. **ADR 0039 is amended** in three places:
  "no call blocks", the ABI's "every other register preserved" (the IPC calls
  list their outputs), and the process record (capability table and pending
  caller; one thread per process kept). The rest of both stands. ADR 0007 is
  not reopened: the badge is how its second layer finds the user.
- A process's death is now bigger work (closing 32 slots, waking waiters,
  clearing a pending caller), all bounded and allocation-free, in a handler
  with IRQs masked.
- Servers are one-at-a-time until threads in a process exist. That is enough
  for K10 and K12's first versions and wrong for a busy filesystem; the item
  that adds threads to a process removes the limit without changing this ABI.
- The kernel has **no revocation** of derived capabilities and **no timeouts**.

## Known limits

- **A call blocks forever if the server never replies and lives**, and the
  caller cannot be killed from outside by a user program until K9b (the kernel's
  `process::kill` can). A process that calls an endpoint only it receives on,
  or receives on one only it sends to, blocks itself the same way. Two processes that wait for
  each other leave the system idle with every thread blocked; the kernel does
  not detect the cycle (the gate's driver thread is always ready, so the boot
  test cannot show a hang).
- **`recv` fails with `DEAD` while no `SEND` holder exists.** A server spawned
  with only `RECV` must not run before its clients hold `SEND`: the spawner
  grants `SEND` before the server's first `recv` (K9's boot test does, with
  the tick stopped; K10 must keep the order).
- **`spawn_with` takes endpoints the caller created**: if it fails, an endpoint
  that no capability names yet stays in the pool. The only caller is the boot
  test, which panics on a failed spawn; K9b's spawn must free them.
- **The handle is not secret** (above): its protection is the table. A process
  that learns another's handle values gains nothing.
- **Ambient `endpoint_create`** with a quota of 4 per process and 64 in total:
  16 processes can exhaust the pool, which is a denial of service among
  processes the kernel starts anyway until K9b makes spawning a capability.
- **One capability per message and 256 bytes**; no shared memory.
- **No priority inheritance**: a server runs when the policy picks it, not
  when a higher-priority caller waits. With round-robin there are no priorities;
  a policy that adds ranks (ADR 0040) must watch inversion, and its starvation
  bound is the backstop.
- **One core**: queues and tables rely on IRQs masked (`Exclusive`); K11
  replaces that with everything else.
- **`ThreadId` generation** protects a wake against a reused thread entry; the
  endpoint and slot generations are 32 and 32 bits and wrap after 2^32
  reuses of one endpoint, which the boot cannot reach.
- Not verified from a source: what seL4 does with a thread blocked on a deleted
  endpoint, Zircon's peer-closed behaviour, and everything about L4. The death
  table above is this ADR's design, tested by this ADR's gate, not a claim
  about those systems.

## Alternatives considered

### Message model

| Option | For | Against |
|---|---|---|
| Synchronous rendezvous endpoints with call and reply (chosen) | No message storage in the kernel, so no allocation and no queue to overflow; one copy; a reply is tied to a call; seL4 and QNX do this | A call blocks until a server runs; servers one-at-a-time until threads in a process |
| Zircon-style channels: two queues of datagrams | A sender need not wait; handles cross in queued messages | The kernel holds queued messages (an allocation, a bound and a policy for a full queue); a call needs a transaction id scheme on top |
| Asynchronous notifications only | Tiny | Not a way to send data |

### The name of a capability

| Option | For | Against |
|---|---|---|
| A small integer, slot index plus a generation (chosen) | Checked in a few instructions; a stale value fails; no allocation | Not a secret; indices are guessable, harmlessly (own table) |
| seL4's CSpace of CNodes addressed by a pointer with guard and radix | Powerful: a process can hold large trees and delegate subtrees | A tree to walk and a CNode object kind in K9 for no use yet |
| Random 32-bit values like Zircon's | Hard to guess | Needs a source of randomness the kernel does not have, and still not an authority by itself |

### Revocation

| Option | For | Against |
|---|---|---|
| None in the kernel; close, and servers forget badges (chosen) | Nothing to prove; the badge lets a server cut one client | A holder cannot be cut off by the kernel |
| A capability derivation tree and `Revoke` like seL4 | Cuts a whole subtree | A tree in the kernel, a deletion order and a proof that no stale entry survives, for a need no item has |
| Destroy the endpoint (all holders at once) | Simple | Cuts everyone, not one |

### Who is calling

| Option | For | Against |
|---|---|---|
| A badge on the capability, set at mint time (chosen) | Unforgeable by the client; the kernel needs no notion of a user; the server maps it to a user (ADR 0007) | The session service must mint per session |
| The kernel hands the receiver the caller's pid (QNX) | Free | A reusable name; servers would trust it; a second identity next to the capability |
| A user id in the process, checked by the kernel | Familiar | Violates ADR 0007: the kernel must not know users |

### Where blocking lives

| Option | For | Against |
|---|---|---|
| A `Blocked` state in `sched::Core`, `Policy` unchanged (chosen) | The policy still sees only ready threads and cannot pick a blocked one; no slice is spent; one new state in a well-tested table | The scheduler needs `block` and `wake`; which object a thread waits on stays outside, in `ipc` |
| Blocked threads in the policy's ready set, filtered by the policy | The policy could favour a thread about to wake | Every policy, including a model's, would have to know about blocking; the core's check of the answer would grow |
| A separate wait structure outside `sched` and no state | `sched` untouched | The state exists twice, which ADR 0039 rejected for processes |

### Creating endpoints and processes

| Option | For | Against |
|---|---|---|
| Ambient `endpoint_create` with a quota; process creation as a capability in K9b (chosen) | An endpoint nobody else holds is harmless; spawn is the dangerous one | One call that needs no capability |
| An `Endpoint factory` capability for creation | Every call needs a capability | A bootstrap capability and a table of who has it, before any server exists to decide |
| `process_spawn` in K9 | The criterion could be shown by a user program starting another | A spawn capability, a kill and a wait: three more things for the review; the criterion needs none |

## Open questions

None. The user accepted the ADR with the three choices that were open: the
ambient `endpoint_create` with a quota, **moving** rather than copying a
capability in a message, and leaving kill, wait and spawn to K9b.
