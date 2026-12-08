//! The calls that move messages and capabilities (ADR 0043).
//!
//! `ipc` decides who waits for whom and what a death changes; this module owns
//! what the architecture provides: the bytes in user memory (reached through the
//! process's own tables, as for `write`), the saved registers of a blocked thread,
//! and the scheduler's `block` and `wake`.
//!
//! A call takes the process table, then the IPC state, then the scheduler (to
//! complete or wake another thread). The scheduler's switch takes them the other
//! way round (it holds the scheduler and `activate` takes the process table),
//! so a call that blocks does it after every other lock is released. That is
//! sound only with one core and IRQs masked, as `Exclusive` says; K11 must redo it.
//!
//! A buffer's capacity above `MAX_MESSAGE` is clamped to it, since no message
//! is longer: a server may offer a page and is told no more than it can get.

use core::ptr::copy_nonoverlapping;

use ipc::{
    CallStart, CapTable, Capability, EndpointId, Error, Handle, Ipc, MAX_MESSAGE, RecvStart,
    Rights, Wake,
};
use sched::{MAX_THREADS, ThreadIndex};

use super::{PROCESSES, Process};
use crate::arch::{TrapFrame, mmu, pointer_to};
use crate::exclusive::Exclusive;
use crate::threads;

static IPC: Exclusive<Ipc> = Exclusive::new("the IPC state", Ipc::new());

/// Where a message is in the sender's memory.
#[derive(Clone, Copy)]
pub(super) struct Message {
    pointer: u64,
    length: u64,
    /// The handle sent with it, or 0.
    handle: u64,
}

/// Where a message may be put in the receiver's memory.
#[derive(Clone, Copy)]
pub(super) struct Buffer {
    pointer: u64,
    capacity: u64,
}

/// The arguments of the call a thread is blocked in.
#[derive(Clone, Copy)]
pub(super) enum Parked {
    None,
    Call {
        message: Message,
        reply: Buffer,
        /// The badge of the capability it called through.
        badge: u64,
    },
    Receive(Buffer),
}

/// A capability the kernel gives a new process.
#[derive(Clone, Copy)]
pub struct Grant {
    pub endpoint: EndpointId,
    pub rights: Rights,
    pub badge: u64,
}

/// A new endpoint that no process holds yet (the boot test's, which hands it out
/// at spawn). It lives while a capability names it and is freed with the last.
pub fn create_endpoint() -> EndpointId {
    IPC.with(|ipc| ipc.create(None)).expect("a free endpoint")
}

/// What the thread at `index` waits for.
pub fn wait_of(index: ThreadIndex) -> ipc::Wait {
    IPC.with(|ipc| ipc.wait_of(index))
}

/// Capability slots in use in every process now: none once every process is gone.
pub fn caps_in_use() -> usize {
    PROCESSES.with(|table| {
        table
            .iter()
            .flatten()
            .map(|process| process.caps.in_use())
            .sum()
    })
}

/// Whether no endpoint lives and nothing waits: the state with every process gone.
pub fn ipc_idle() -> bool {
    IPC.with(|ipc| ipc.endpoints_in_use() == 0 && ipc.is_quiet())
}

pub(super) fn grant(process: &mut Process, grants: &[Grant]) {
    IPC.with(|ipc| {
        for grant in grants {
            process
                .caps
                .insert(Capability {
                    endpoint: grant.endpoint,
                    rights: grant.rights,
                    badge: grant.badge,
                })
                .expect("the grants fit the table");
            ipc.capability_added(grant.endpoint, grant.rights);
        }
    });
}

/// A thread that was waiting is done with an error as its call's result.
fn wake_with_error(wake: Wake) {
    threads::with_frame(wake.thread, |frame| {
        frame.set_register(0, wake.error.code() as u64);
    });
    threads::wake(wake.thread);
}

/// A process ends (its own exit, a fault, or the kernel's kill): it leaves the
/// queues, its capabilities close and what that wakes wakes.
pub(super) fn process_ended(thread: ThreadIndex, caps: &mut CapTable) {
    IPC.with(|ipc| ipc.thread_died(thread, caps, &mut wake_with_error));
}

fn fail(frame: &mut TrapFrame, error: Error) {
    frame.set_register(0, error.code() as u64);
}

fn pair(
    table: &mut [Option<Process>; MAX_THREADS],
    first: ThreadIndex,
    second: ThreadIndex,
) -> (&mut Process, &mut Process) {
    assert!(first != second, "a message from a thread to itself");
    let (low, high) = (first.min(second), first.max(second));
    let (left, right) = table.split_at_mut(high);
    let (low_process, high_process) = (
        left[low].as_mut().expect("a process"),
        right[0].as_mut().expect("a process"),
    );
    if first < second {
        (low_process, high_process)
    } else {
        (high_process, low_process)
    }
}

/// Whether `length` bytes at `pointer` are in the process's memory, as a message
/// to send (`write` false) or a buffer to fill (`write` true).
fn user_range(process: &Process, pointer: u64, length: u64, write: bool) -> Result<(), Error> {
    if length > MAX_MESSAGE as u64 {
        return Err(Error::TooLong);
    }
    mmu::user_chunks(process.root, pointer, length, write, |_, _| {}).map_err(|_| Error::BadPointer)
}

/// Copies a message from `from`'s memory to `to`'s and moves the capability sent
/// with it. Nothing moves unless everything can: the length fits, the receiver's
/// table has room, both buffers are mapped. Returns the length and the handle the
/// receiver was given (0 for none).
fn transfer(
    from: &mut Process,
    message: Message,
    to: &mut Process,
    destination: Buffer,
) -> Result<(u64, u64), Error> {
    if message.length > destination.capacity {
        return Err(Error::BufferTooSmall);
    }
    if message.handle != 0 {
        from.caps.get(Handle(message.handle))?;
        if !to.caps.has_space() {
            return Err(Error::NoSpace);
        }
    }
    let mut bytes = [0u8; MAX_MESSAGE];
    let mut read = 0;
    mmu::user_chunks(
        from.root,
        message.pointer,
        message.length,
        false,
        |physical, count| {
            // SAFETY: `user_chunks` found `physical..physical + count` inside one
            // user page of the sender, a frame of RAM the linear map covers at
            // `pointer_to`; `read + count` is at most the length, which is at
            // most `MAX_MESSAGE`, the size of `bytes`.
            unsafe {
                copy_nonoverlapping(
                    pointer_to(physical) as *const u8,
                    bytes[read..].as_mut_ptr(),
                    count,
                );
            }
            read += count;
        },
    )
    .map_err(|_| Error::BadPointer)?;
    let mut written = 0;
    mmu::user_chunks(
        to.root,
        destination.pointer,
        message.length,
        true,
        |physical, count| {
            // SAFETY: `user_chunks` found `physical..physical + count` inside one
            // writable user page of the receiver, a frame of RAM the linear map
            // covers; `written + count` is at most the length, within `bytes`.
            unsafe {
                copy_nonoverlapping(
                    bytes[written..].as_ptr(),
                    pointer_to(physical) as *mut u8,
                    count,
                );
            }
            written += count;
        },
    )
    .map_err(|_| Error::BadPointer)?;
    let handle = if message.handle != 0 {
        let capability = from.caps.remove(Handle(message.handle))?;
        to.caps.insert(capability)?.0
    } else {
        0
    };
    Ok((message.length, handle))
}

/// Completes the call of a blocked thread with `registers` in `x0` onwards and
/// makes it ready.
fn finish(thread: ThreadIndex, registers: &[u64]) {
    threads::with_frame(thread, |frame| {
        for (number, value) in registers.iter().enumerate() {
            frame.set_register(number, *value);
        }
    });
    threads::wake(thread);
}

fn current_index() -> ThreadIndex {
    threads::current_index()
}

/// `endpoint_create()`: a capability with every right.
pub fn endpoint_create(frame: &mut TrapFrame) {
    let me = current_index();
    let result = PROCESSES.with(|table| {
        let process = table[me].as_mut().expect("a process");
        if !process.caps.has_space() {
            return Err(Error::NoSpace);
        }
        IPC.with(|ipc| {
            let endpoint = ipc.create(Some(me))?;
            ipc.capability_added(endpoint, Rights::ALL);
            Ok(process
                .caps
                .insert(Capability {
                    endpoint,
                    rights: Rights::ALL,
                    badge: 0,
                })
                .expect("the table had room")
                .0)
        })
    });
    match result {
        Ok(handle) => frame.set_register(0, handle),
        Err(error) => fail(frame, error),
    }
}

/// `cap_dup(handle, mask)` and `cap_mint(handle, mask, badge)`: a new capability
/// for the same endpoint with the rights `mask` allows of the source's. A mint
/// sets the badge, and only an unbadged capability may be minted from.
pub fn derive(frame: &mut TrapFrame, mint: bool) {
    let me = current_index();
    let (handle, mask) = (Handle(frame.register(0)), frame.register(1));
    let badge = if mint { frame.register(2) } else { 0 };
    let result = PROCESSES.with(|table| {
        let process = table[me].as_mut().expect("a process");
        IPC.with(|ipc| {
            let needed = if mint { Rights::MINT } else { Rights::DUP };
            let source = ipc.check(&process.caps, handle, needed)?;
            let mask = Rights::from_bits(mask).ok_or(Error::BadArgument)?;
            if mint && source.badge != 0 {
                return Err(Error::NoRight);
            }
            let rights = source.rights.intersection(mask);
            let new = process.caps.insert(Capability {
                endpoint: source.endpoint,
                rights,
                badge: if mint { badge } else { source.badge },
            })?;
            ipc.capability_added(source.endpoint, rights);
            Ok(new.0)
        })
    });
    match result {
        Ok(handle) => frame.set_register(0, handle),
        Err(error) => fail(frame, error),
    }
}

/// `cap_close(handle)`.
pub fn close(frame: &mut TrapFrame) {
    let me = current_index();
    let handle = Handle(frame.register(0));
    let result = PROCESSES.with(|table| {
        let process = table[me].as_mut().expect("a process");
        let capability = process.caps.remove(handle)?;
        IPC.with(|ipc| {
            ipc.capability_removed(capability.endpoint, capability.rights, &mut wake_with_error)
        });
        Ok(0)
    });
    match result {
        Ok(value) => frame.set_register(0, value),
        Err(error) => fail(frame, error),
    }
}

/// `call(endpoint, message, length, reply buffer, capacity, handle to send)`.
pub fn call(frame: &mut TrapFrame) {
    let me = current_index();
    let handle = frame.register(0);
    let message = Message {
        pointer: frame.register(1),
        length: frame.register(2),
        handle: frame.register(5),
    };
    let reply = Buffer {
        pointer: frame.register(3),
        capacity: frame.register(4).min(MAX_MESSAGE as u64),
    };
    // Ok: the call is delivered or queued, and the caller blocks until the reply.
    let outcome = PROCESSES.with(|table| {
        IPC.with(|ipc| -> Result<(), Error> {
            let process = table[me].as_ref().expect("a process");
            let capability = ipc.check(&process.caps, Handle(handle), Rights::SEND)?;
            user_range(process, message.pointer, message.length, false)?;
            user_range(process, reply.pointer, reply.capacity, true)?;
            if message.handle != 0 {
                if message.handle == handle {
                    return Err(Error::BadArgument);
                }
                ipc.check(&process.caps, Handle(message.handle), Rights::TRANSFER)?;
            }
            let start = ipc.call(me, capability.endpoint)?;
            table[me].as_mut().expect("a process").parked = Parked::Call {
                message,
                reply,
                badge: capability.badge,
            };
            let CallStart::Receiver(receiver) = start else {
                return Ok(());
            };
            let Parked::Receive(buffer) = table[receiver].as_ref().expect("a process").parked
            else {
                panic!("a thread waits in recv with no buffer");
            };
            let (caller, server) = pair(table, me, receiver);
            match transfer(caller, message, server, buffer) {
                Ok((length, received)) => {
                    ipc.delivered(me, receiver);
                    finish(receiver, &[length, capability.badge, received]);
                    Ok(())
                }
                Err(error) => {
                    ipc.abandoned(receiver);
                    wake_with_error(Wake {
                        thread: receiver,
                        error,
                    });
                    Err(error)
                }
            }
        })
    });
    match outcome {
        Ok(()) => threads::block_from(frame),
        Err(error) => fail(frame, error),
    }
}

/// `recv(endpoint, buffer, capacity)`: results in `x0` (length), `x1` (badge) and
/// `x2` (the handle received, or 0).
pub fn recv(frame: &mut TrapFrame) {
    let me = current_index();
    let handle = frame.register(0);
    let buffer = Buffer {
        pointer: frame.register(1),
        capacity: frame.register(2).min(MAX_MESSAGE as u64),
    };
    let outcome = PROCESSES.with(|table| {
        IPC.with(|ipc| -> Result<Result<[u64; 3], ()>, Error> {
            let process = table[me].as_ref().expect("a process");
            let capability = ipc.check(&process.caps, Handle(handle), Rights::RECV)?;
            user_range(process, buffer.pointer, buffer.capacity, true)?;
            match ipc.recv(me, capability.endpoint)? {
                RecvStart::Queued => {
                    table[me].as_mut().expect("a process").parked = Parked::Receive(buffer);
                    Ok(Err(()))
                }
                RecvStart::Caller(caller) => {
                    let Parked::Call { message, badge, .. } =
                        table[caller].as_ref().expect("a process").parked
                    else {
                        panic!("a thread is queued as a caller with no message");
                    };
                    let (sender, server) = pair(table, caller, me);
                    match transfer(sender, message, server, buffer) {
                        Ok((length, received)) => {
                            ipc.delivered(caller, me);
                            Ok(Ok([length, badge, received]))
                        }
                        Err(error) => {
                            ipc.abandoned(caller);
                            wake_with_error(Wake {
                                thread: caller,
                                error,
                            });
                            Err(error)
                        }
                    }
                }
            }
        })
    });
    match outcome {
        Ok(Ok(results)) => {
            for (number, value) in results.iter().enumerate() {
                frame.set_register(number, *value);
            }
        }
        Ok(Err(())) => threads::block_from(frame),
        Err(error) => fail(frame, error),
    }
}

/// `reply(message, length, handle to send)`: answers the call received last.
pub fn reply(frame: &mut TrapFrame) {
    let me = current_index();
    let message = Message {
        pointer: frame.register(0),
        length: frame.register(1),
        handle: frame.register(2),
    };
    let result = PROCESSES.with(|table| {
        IPC.with(|ipc| -> Result<(), Error> {
            let caller = ipc.pending_caller(me)?;
            let process = table[me].as_ref().expect("a process");
            user_range(process, message.pointer, message.length, false)?;
            if message.handle != 0 {
                ipc.check(&process.caps, Handle(message.handle), Rights::TRANSFER)?;
            }
            let Parked::Call { reply, .. } = table[caller].as_ref().expect("a process").parked
            else {
                panic!("a pending caller is not parked in a call");
            };
            let (server, client) = pair(table, me, caller);
            let (length, received) = transfer(server, message, client, reply)?;
            ipc.replied(me);
            finish(caller, &[length, received]);
            Ok(())
        })
    });
    match result {
        Ok(()) => frame.set_register(0, 0),
        Err(error) => fail(frame, error),
    }
}
