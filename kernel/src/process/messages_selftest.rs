//! The boot test of IPC and capabilities (ADR 0043). The order of what is
//! printed is the protocol's, never the host's speed: a call waits for its
//! reply, programs that wait for each other run in the order the round robin
//! fixes with the tick stopped, and the kernel ends a process only after it has
//! seen it reach the state the case needs (queued, or waiting for a reply).

use core::fmt::Write;

use ipc::{Rights, Wait};
use kernelvm::PAGE_SIZE;
use sched::ThreadId;

use super::messages::{Grant, caps_in_use, create_endpoint, ipc_idle, wait_of};
use super::selftest::{free_frames, program, wait_until};
use super::{counters, finished, kill, preemptions_of, spawn_with};
use crate::arch::mmu;
use crate::interrupts;
use crate::log::klog;
use crate::threads;

const SERVER: (&str, &[u8]) = program!("ipc_server");
const SERVER_LATE: (&str, &[u8]) = program!("ipc_server_late");
const SERVER_SLOW: (&str, &[u8]) = program!("ipc_server_slow");
const CLIENT: (&str, &[u8]) = program!("ipc_client");
const IDLE: (&str, &[u8]) = program!("ipc_idle");
const GATED_CLIENT: (&str, &[u8]) = program!("ipc_gated_client");
const REFUSED: (&str, &[u8]) = program!("ipc_refused");
const BADGE_SERVER: (&str, &[u8]) = program!("ipc_badge_server");
const BADGE_DUP: (&str, &[u8]) = program!("ipc_badge_dup");
const BADGE_MINT: (&str, &[u8]) = program!("ipc_badge_mint");
const CAP_SERVER: (&str, &[u8]) = program!("ipc_cap_server");
const CAP_CLIENT: (&str, &[u8]) = program!("ipc_cap_client");
const FULL_SERVER: (&str, &[u8]) = program!("ipc_full_server");
const FULL_CLIENT: (&str, &[u8]) = program!("ipc_full_client");

/// Ticks the blocked server must sit through, with the tick running.
const TICKS_BLOCKED: u64 = 5;

fn grant(endpoint: ipc::EndpointId, rights: Rights, badge: u64) -> Grant {
    Grant {
        endpoint,
        rights,
        badge,
    }
}

fn start((name, image): (&'static str, &[u8]), grants: &[Grant]) -> ThreadId {
    spawn_with(name, image, grants).unwrap_or_else(|error| panic!("ipc: {name}: {error}"))
}

fn finish_all(ids: &[ThreadId]) {
    wait_until("the programs", || ids.iter().all(|&id| finished(id)));
}

fn server_rights() -> Rights {
    Rights::RECV
}

fn client_rights() -> Rights {
    Rights::SEND
}

/// A message and its reply, whichever of the two starts first.
fn ping() {
    let endpoint = create_endpoint();
    let server = start(SERVER, &[grant(endpoint, server_rights(), 0)]);
    let client = start(CLIENT, &[grant(endpoint, client_rights(), 7)]);
    finish_all(&[server, client]);
    let endpoint = create_endpoint();
    let client = start(CLIENT, &[grant(endpoint, client_rights(), 7)]);
    let server = start(SERVER, &[grant(endpoint, server_rights(), 0)]);
    finish_all(&[server, client]);
}

fn refused() {
    let endpoint = create_endpoint();
    let grants = [
        grant(endpoint, Rights::ALL, 0),
        grant(endpoint, Rights::ALL, 0),
        grant(endpoint, Rights::RECV, 0),
        grant(endpoint, Rights::SEND, 0),
        grant(endpoint, Rights::SEND.union(Rights::RECV), 0),
        grant(endpoint, Rights::SEND.union(Rights::DUP), 0),
        grant(
            endpoint,
            Rights::SEND.union(Rights::DUP).union(Rights::MINT),
            5,
        ),
    ];
    let program = start(REFUSED, &grants);
    finish_all(&[program]);
}

fn badges() {
    let endpoint = create_endpoint();
    let server = start(BADGE_SERVER, &[grant(endpoint, Rights::RECV, 0)]);
    let copier = start(
        BADGE_DUP,
        &[grant(endpoint, Rights::SEND.union(Rights::DUP), 11)],
    );
    let minter = start(
        BADGE_MINT,
        &[grant(endpoint, Rights::SEND.union(Rights::MINT), 0)],
    );
    finish_all(&[server, copier, minter]);
}

fn capability_in_a_message() {
    let (service, other) = (create_endpoint(), create_endpoint());
    let server = start(
        CAP_SERVER,
        &[
            grant(service, Rights::RECV, 0),
            grant(other, Rights::RECV, 0),
        ],
    );
    let client = start(
        CAP_CLIENT,
        &[
            grant(service, Rights::SEND, 0),
            grant(other, Rights::SEND.union(Rights::TRANSFER), 0),
            grant(other, Rights::RECV, 0),
        ],
    );
    finish_all(&[server, client]);
}

fn full_table() {
    let endpoint = create_endpoint();
    let server = start(
        FULL_SERVER,
        &[grant(endpoint, Rights::RECV.union(Rights::DUP), 0)],
    );
    let client = start(
        FULL_CLIENT,
        &[
            grant(endpoint, Rights::SEND, 0),
            grant(endpoint, Rights::SEND.union(Rights::TRANSFER), 0),
        ],
    );
    finish_all(&[server, client]);
}

fn waits_for_reply(id: ThreadId) -> bool {
    matches!(wait_of(id.index), Wait::AwaitingReply { .. })
}

fn is_queued(id: ThreadId) -> bool {
    matches!(wait_of(id.index), Wait::Calling { .. })
}

fn kill_process(id: ThreadId) {
    assert!(kill(id), "ipc: the process to kill had already ended");
}

/// Each death the ADR lists, with the other side going on.
fn deaths() {
    // A server dies while a caller waits for its reply.
    let endpoint = create_endpoint();
    let server = start(SERVER_SLOW, &[grant(endpoint, Rights::RECV, 0)]);
    let client = start(CLIENT, &[grant(endpoint, Rights::SEND, 0)]);
    wait_until("the call to be received", || waits_for_reply(client));
    kill_process(server);
    finish_all(&[client]);

    // A caller dies after its call was received; the server's reply finds no one.
    let endpoint = create_endpoint();
    let server = start(SERVER_SLOW, &[grant(endpoint, Rights::RECV, 0)]);
    let client = start(CLIENT, &[grant(endpoint, Rights::SEND, 0)]);
    wait_until("the call to be received", || waits_for_reply(client));
    kill_process(client);
    finish_all(&[server]);

    // A caller dies while queued; the next one is served.
    let endpoint = create_endpoint();
    let server = start(SERVER_LATE, &[grant(endpoint, Rights::RECV, 0)]);
    let doomed = start(CLIENT, &[grant(endpoint, Rights::SEND, 0)]);
    let survivor = start(CLIENT, &[grant(endpoint, Rights::SEND, 0)]);
    wait_until("both calls to queue", || {
        is_queued(doomed) && is_queued(survivor)
    });
    kill_process(doomed);
    finish_all(&[server, survivor]);

    // The last holder of RECV dies: the queued callers wake with an error.
    let endpoint = create_endpoint();
    let server = start(SERVER_LATE, &[grant(endpoint, Rights::RECV, 0)]);
    let first = start(CLIENT, &[grant(endpoint, Rights::SEND, 0)]);
    let second = start(CLIENT, &[grant(endpoint, Rights::SEND, 0)]);
    wait_until("both calls to queue", || {
        is_queued(first) && is_queued(second)
    });
    kill_process(server);
    finish_all(&[first, second]);

    // The last holder of SEND dies: the server blocked in recv wakes with an error.
    let endpoint = create_endpoint();
    let server = start(SERVER, &[grant(endpoint, Rights::RECV, 0)]);
    let holder = start(IDLE, &[grant(endpoint, Rights::SEND, 0)]);
    wait_until("the server to block", || {
        matches!(wait_of(server.index), Wait::Receiving { .. })
    });
    kill_process(holder);
    finish_all(&[server]);
}

/// Blocked processes are not ready, take no slice while the tick runs, and wake
/// once when what they wait for happens. The server waits in `recv`; the client
/// waits at a gate that opens when the kernel ends its only sender.
fn blocked_takes_no_slice() -> u64 {
    let (service, gate) = (create_endpoint(), create_endpoint());
    let server = start(SERVER, &[grant(service, Rights::RECV, 0)]);
    let client = start(
        GATED_CLIENT,
        &[
            grant(service, Rights::SEND, 0),
            grant(gate, Rights::RECV, 0),
        ],
    );
    let holder = start(IDLE, &[grant(gate, Rights::SEND, 0)]);
    wait_until("the server and the client to block", || {
        matches!(wait_of(server.index), Wait::Receiving { .. })
            && matches!(wait_of(client.index), Wait::Receiving { .. })
    });
    let blocks_before = threads::counters().blocks;
    let preempted = (preemptions_of(server), preemptions_of(client));
    let from = interrupts::ticks();
    interrupts::resume();
    wait_until("the ticks the blocked programs must sit through", || {
        interrupts::ticks() >= from + TICKS_BLOCKED
    });
    interrupts::stop();
    assert!(
        threads::is_blocked(server) && threads::is_blocked(client),
        "ipc: a program was not blocked after {TICKS_BLOCKED} ticks"
    );
    assert!(
        (preemptions_of(server), preemptions_of(client)) == preempted,
        "ipc: a blocked program was taken off the core by a tick"
    );
    assert!(
        threads::counters().blocks == blocks_before,
        "ipc: a thread blocked while the two sat in recv"
    );
    let ticks = interrupts::ticks() - from;
    kill_process(holder);
    finish_all(&[server, client]);
    ticks
}

pub fn selftest(mut out: impl Write) {
    assert!(
        !crate::arch::timer::is_running(),
        "ipc: the timer runs where the ordered phases need the tick stopped"
    );
    let frames_before = free_frames();
    let before = counters();
    let blocks_before = threads::counters().blocks;

    ping();
    klog!(
        Ok,
        out,
        "ipc: a message and its reply, with the server first and with the client first"
    );
    refused();
    klog!(
        Ok,
        out,
        "ipc: every call without the right capability was refused and the program went on"
    );
    badges();
    klog!(
        Ok,
        out,
        "ipc: the badge reached the server as granted, copied and minted"
    );
    capability_in_a_message();
    full_table();
    klog!(
        Ok,
        out,
        "ipc: a capability moved in a message, and a full table refused one without moving it"
    );
    deaths();
    klog!(
        Ok,
        out,
        "ipc: five deaths, each left the other side and the kernel running"
    );
    let ticks = blocked_takes_no_slice();
    klog!(
        Ok,
        out,
        "ipc: a blocked process took no slice over {ticks} ticks and woke once when called"
    );

    let totals = counters();
    let started = totals.started - before.started;
    let exited = totals.exited - before.exited;
    let killed = totals.killed - before.killed;
    assert!(
        started == exited + killed,
        "ipc: {started} programs started, {exited} exited, {killed} killed"
    );
    assert!(
        threads::counters().blocks > blocks_before,
        "ipc: no thread ever blocked"
    );
    assert!(
        free_frames() == frames_before,
        "ipc: {frames_before} frames free before the programs, {} after",
        free_frames()
    );
    assert!(ipc_idle(), "ipc: an endpoint or a wait is left");
    assert!(
        caps_in_use() == 0,
        "ipc: {} capability slots are left in use",
        caps_in_use()
    );
    assert!(
        mmu::lower_half_is_idle(),
        "ipc: the lower half is not idle after the last program"
    );
    klog!(
        Ok,
        out,
        "ipc: {started} programs started, {exited} exited, {killed} ended by the kernel, every frame came back ({frames_before} frames of {PAGE_SIZE} bytes), no endpoint or capability left, lower half idle"
    );
}
