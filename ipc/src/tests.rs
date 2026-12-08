use super::*;

/// A world of three "processes" (threads 1, 2 and 3) with a table each.
struct World {
    ipc: Ipc,
    tables: [CapTable; 4],
    woken: [Option<Error>; 4],
}

impl World {
    fn new() -> Self {
        Self {
            ipc: Ipc::new(),
            tables: [(); 4].map(|_| CapTable::new()),
            woken: [None; 4],
        }
    }

    /// Creates an endpoint for `owner` and puts the capability with all rights in its table.
    fn endpoint(&mut self, owner: usize) -> Handle {
        let id = self.ipc.create(Some(owner)).unwrap();
        self.give(owner, id, Rights::ALL, 0)
    }

    fn give(&mut self, thread: usize, id: EndpointId, rights: Rights, badge: u64) -> Handle {
        let handle = self.tables[thread]
            .insert(Capability {
                endpoint: id,
                rights,
                badge,
            })
            .unwrap();
        self.ipc.capability_added(id, rights);
        handle
    }

    fn id_of(&self, thread: usize, handle: Handle) -> EndpointId {
        self.tables[thread].get(handle).unwrap().endpoint
    }

    fn close(&mut self, thread: usize, handle: Handle) {
        let capability = self.tables[thread].remove(handle).unwrap();
        let woken = &mut self.woken;
        self.ipc
            .capability_removed(capability.endpoint, capability.rights, &mut |w| {
                woken[w.thread] = Some(w.error)
            });
    }

    fn die(&mut self, thread: usize) {
        let woken = &mut self.woken;
        self.ipc
            .thread_died(thread, &mut self.tables[thread], &mut |w| {
                woken[w.thread] = Some(w.error)
            });
    }
}

fn ids() -> (usize, usize, usize) {
    (1, 2, 3)
}

#[test]
fn a_handle_names_the_slot_and_the_generation() {
    let handle = Handle::new(5, 7);
    assert_eq!(handle.0, 7 << 8 | 5);
    // The first handle of a table is 0x100: generation 1, slot 0 (ABI).
    let mut table = CapTable::new();
    let capability = Capability {
        endpoint: EndpointId {
            index: 0,
            generation: 1,
        },
        rights: Rights::ALL,
        badge: 0,
    };
    assert_eq!(table.insert(capability).unwrap(), Handle(0x100));
    assert_eq!(table.insert(capability).unwrap(), Handle(0x101));
}

#[test]
fn lookup_refuses_a_forged_a_stale_and_an_out_of_range_handle() {
    let mut world = World::new();
    let (server, ..) = ids();
    let handle = world.endpoint(server);
    let table = &world.tables[server];
    assert!(table.get(handle).is_ok());
    assert_eq!(table.get(Handle(0)), Err(Error::BadHandle));
    // Right slot, wrong generation.
    assert_eq!(table.get(Handle::new(0, 2)), Err(Error::BadHandle));
    assert_eq!(table.get(Handle::new(0, 0)), Err(Error::BadHandle));
    // An empty slot, and a slot beyond the table (also by the high bits of the index).
    assert_eq!(table.get(Handle::new(1, 1)), Err(Error::BadHandle));
    assert_eq!(table.get(Handle::new(MAX_SLOTS, 1)), Err(Error::BadHandle));
    assert_eq!(table.get(Handle(0xff)), Err(Error::BadHandle));
    assert_eq!(table.get(Handle(u64::MAX)), Err(Error::BadHandle));
}

#[test]
fn a_closed_handle_stays_stale_after_the_slot_is_reused() {
    let mut world = World::new();
    let (server, ..) = ids();
    let old = world.endpoint(server);
    let id = world.id_of(server, old);
    world.close(server, old);
    assert_eq!(world.tables[server].get(old), Err(Error::BadHandle));
    let fresh = world.ipc_new();
    let new = world.give(server, fresh, Rights::ALL, 0);
    let _ = id;
    // Same slot, new generation.
    assert_eq!(new.0 & 0xff, old.0 & 0xff);
    assert_ne!(new, old);
    assert_eq!(world.tables[server].get(old), Err(Error::BadHandle));
    assert!(world.tables[server].get(new).is_ok());
}

impl World {
    fn ipc_new(&mut self) -> EndpointId {
        self.ipc.create(None).unwrap()
    }
}

#[test]
fn a_slot_generation_never_wraps_to_zero() {
    let mut table = CapTable::new();
    table.slots[0].generation = u32::MAX;
    let capability = Capability {
        endpoint: EndpointId {
            index: 0,
            generation: 1,
        },
        rights: Rights::NONE,
        badge: 0,
    };
    let handle = table.insert(capability).unwrap();
    table.remove(handle).unwrap();
    assert_eq!(table.slots[0].generation, 1);
    assert_eq!(table.get(Handle(0)), Err(Error::BadHandle));
}

#[test]
fn the_table_fills_at_32_and_reports_it() {
    let mut table = CapTable::new();
    let capability = Capability {
        endpoint: EndpointId {
            index: 0,
            generation: 1,
        },
        rights: Rights::NONE,
        badge: 0,
    };
    for _ in 0..MAX_SLOTS {
        assert!(table.has_space());
        table.insert(capability).unwrap();
    }
    assert!(!table.has_space());
    assert_eq!(table.insert(capability), Err(Error::NoSpace));
    assert_eq!(table.in_use(), MAX_SLOTS);
}

#[test]
fn rights_from_a_program_refuse_an_undefined_bit() {
    assert_eq!(Rights::from_bits(31), Some(Rights::ALL));
    assert_eq!(Rights::from_bits(0), Some(Rights::NONE));
    assert_eq!(Rights::from_bits(32), None);
    assert_eq!(Rights::from_bits(1 << 63), None);
    assert_eq!(Rights::from_bits(256), None);
    let both = Rights::SEND.union(Rights::RECV);
    assert!(both.contains(Rights::SEND));
    assert!(!Rights::SEND.contains(both));
    assert_eq!(both.intersection(Rights::SEND), Rights::SEND);
}

#[test]
fn check_runs_its_steps_in_order() {
    let mut world = World::new();
    let (server, ..) = ids();
    let handle = world.endpoint(server);
    let id = world.id_of(server, handle);
    let send_only = world.give(server, id, Rights::SEND, 0);
    assert!(
        world
            .ipc
            .check(&world.tables[server], handle, Rights::RECV)
            .is_ok()
    );
    assert_eq!(
        world
            .ipc
            .check(&world.tables[server], send_only, Rights::RECV),
        Err(Error::NoRight)
    );
    assert_eq!(
        world
            .ipc
            .check(&world.tables[server], Handle(0x1ff), Rights::NONE),
        Err(Error::BadHandle)
    );
    // The endpoint is freed while a table still names it (a bug the check turns
    // into a refusal): kind and liveness come before rights.
    let mut stale = CapTable::new();
    let ghost = stale
        .insert(Capability {
            endpoint: EndpointId {
                index: 9,
                generation: 1,
            },
            rights: Rights::ALL,
            badge: 0,
        })
        .unwrap();
    assert_eq!(
        world.ipc.check(&stale, ghost, Rights::SEND),
        Err(Error::BadHandle)
    );
}

#[test]
fn quota_counts_against_the_creator_until_the_endpoint_is_freed() {
    let mut world = World::new();
    let (a, b, _) = ids();
    let handles: [Handle; ENDPOINT_QUOTA] = core::array::from_fn(|_| world.endpoint(a));
    assert_eq!(world.ipc.create(Some(a)), Err(Error::NoSpace));
    // Another thread holds one: closing the creator's own capability does not free it.
    let id = world.id_of(a, handles[0]);
    world.give(b, id, Rights::SEND, 0);
    world.close(a, handles[0]);
    assert_eq!(world.ipc.create(Some(a)), Err(Error::NoSpace));
    // The creator dying frees the quota whoever still holds the endpoint.
    world.die(a);
    assert!(world.ipc.create(Some(a)).is_ok());
    assert_eq!(world.ipc.endpoints_in_use(), 2);
    // The other thread's quota is its own.
    assert!(world.ipc.create(Some(b)).is_ok());
}

#[test]
fn the_pool_is_bounded() {
    let mut ipc = Ipc::new();
    for _ in 0..MAX_ENDPOINTS {
        ipc.create(None).unwrap();
    }
    assert_eq!(ipc.create(None), Err(Error::NoSpace));
}

#[test]
fn a_freed_endpoint_is_not_the_one_that_reuses_its_index() {
    let mut world = World::new();
    let (a, ..) = ids();
    let first = world.endpoint(a);
    let old = world.id_of(a, first);
    let stale = world.tables[a].get(first).unwrap();
    world.close(a, first);
    let second = world.endpoint(a);
    let new = world.id_of(a, second);
    assert_eq!(old.index, new.index);
    assert_ne!(old, new);
    // A capability that still named the old one fails the check.
    let mut table = CapTable::new();
    let handle = table.insert(stale).unwrap();
    assert_eq!(
        world.ipc.check(&table, handle, Rights::NONE),
        Err(Error::BadHandle)
    );
}

fn setup() -> (World, EndpointId) {
    let mut world = World::new();
    let (server, client, _) = ids();
    let handle = world.endpoint(server);
    let id = world.id_of(server, handle);
    world.give(client, id, Rights::SEND, 77);
    (world, id)
}

#[test]
fn a_call_with_a_waiting_server_is_delivered_and_both_are_tracked() {
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    assert_eq!(world.ipc.recv(server, id), Ok(RecvStart::Queued));
    assert_eq!(
        world.ipc.wait_of(server),
        Wait::Receiving {
            endpoint: id,
            order: 1
        }
    );
    assert_eq!(world.ipc.call(client, id), Ok(CallStart::Receiver(server)));
    world.ipc.delivered(client, server);
    assert_eq!(world.ipc.wait_of(server), Wait::Idle);
    assert_eq!(world.ipc.pending_of(server), Some(client));
    assert_eq!(world.ipc.wait_of(client), Wait::AwaitingReply { server });
    assert_eq!(world.ipc.pending_caller(server), Ok(client));
    assert_eq!(world.ipc.replied(server), client);
    assert!(world.ipc.is_quiet());
}

#[test]
fn a_call_before_the_server_queues_and_is_taken_by_recv() {
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    assert_eq!(world.ipc.call(client, id), Ok(CallStart::Queued));
    assert!(matches!(world.ipc.wait_of(client), Wait::Calling { .. }));
    assert_eq!(world.ipc.recv(server, id), Ok(RecvStart::Caller(client)));
    world.ipc.delivered(client, server);
    assert_eq!(world.ipc.wait_of(client), Wait::AwaitingReply { server });
}

#[test]
fn callers_are_served_in_the_order_they_arrived() {
    let mut world = World::new();
    let handle = world.endpoint(1);
    let id = world.id_of(1, handle);
    world.give(3, id, Rights::SEND, 3);
    world.give(2, id, Rights::SEND, 2);
    assert_eq!(world.ipc.call(3, id), Ok(CallStart::Queued));
    assert_eq!(world.ipc.call(2, id), Ok(CallStart::Queued));
    assert_eq!(world.ipc.recv(1, id), Ok(RecvStart::Caller(3)));
    world.ipc.delivered(3, 1);
    world.ipc.replied(1);
    assert_eq!(world.ipc.recv(1, id), Ok(RecvStart::Caller(2)));
}

#[test]
fn recv_with_an_unanswered_call_is_busy_and_reply_with_none_has_no_caller() {
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    assert_eq!(world.ipc.pending_caller(server), Err(Error::NoCaller));
    world.ipc.call(client, id).unwrap();
    world.ipc.recv(server, id).unwrap();
    world.ipc.delivered(client, server);
    assert_eq!(world.ipc.recv(server, id), Err(Error::Busy));
}

#[test]
fn a_failed_delivery_releases_the_queued_thread_and_keeps_the_other_free() {
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    world.ipc.call(client, id).unwrap();
    assert_eq!(world.ipc.recv(server, id), Ok(RecvStart::Caller(client)));
    world.ipc.abandoned(client);
    assert_eq!(world.ipc.wait_of(client), Wait::Idle);
    assert_eq!(world.ipc.pending_of(server), None);
    assert!(world.ipc.is_quiet());
}

#[test]
fn a_call_with_no_receive_capability_left_is_dead_at_once() {
    // The server died: the endpoint lives while the client holds it, with no RECV holder.
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    world.die(server);
    assert_eq!(world.ipc.call(client, id), Err(Error::Dead));
    assert_eq!(world.ipc.wait_of(client), Wait::Idle);
    // The same by closing the one capability that has RECV.
    let (mut world, id) = setup();
    world.close(server, Handle::new(0, 1));
    assert_eq!(world.ipc.call(client, id), Err(Error::Dead));
}

#[test]
fn recv_with_no_send_capability_left_is_dead_at_once() {
    let mut world = World::new();
    let creator = world.endpoint(1);
    let id = world.id_of(1, creator);
    let receive_only = world.give(1, id, Rights::RECV, 0);
    world.close(1, creator);
    assert_eq!(world.ipc.recv(1, id), Err(Error::Dead));
    let _ = receive_only;
}

#[test]
fn the_last_receiver_closing_wakes_queued_callers_with_dead() {
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    world.ipc.call(client, id).unwrap();
    let receive = Handle::new(0, 1);
    world.close(server, receive);
    assert_eq!(world.woken[client], Some(Error::Dead));
    assert_eq!(world.ipc.wait_of(client), Wait::Idle);
}

#[test]
fn the_last_sender_closing_wakes_a_blocked_server_with_dead() {
    let mut world = World::new();
    let creator = world.endpoint(1);
    let id = world.id_of(1, creator);
    let receive = world.give(1, id, Rights::RECV, 0);
    let send = world.give(2, id, Rights::SEND, 5);
    world.close(1, creator);
    assert_eq!(world.ipc.recv(1, id), Ok(RecvStart::Queued));
    world.close(2, send);
    assert_eq!(world.woken[1], Some(Error::Dead));
    assert_eq!(world.ipc.wait_of(1), Wait::Idle);
    let _ = receive;
}

#[test]
fn the_last_capability_frees_the_endpoint() {
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    assert_eq!(world.ipc.endpoints_in_use(), 1);
    world.close(client, Handle::new(0, 1));
    assert_eq!(world.ipc.endpoints_in_use(), 1);
    world.close(server, Handle::new(0, 1));
    assert_eq!(world.ipc.endpoints_in_use(), 0);
    assert_eq!(
        world
            .ipc
            .check(&world.tables[server], Handle::new(0, 2), Rights::NONE),
        Err(Error::BadHandle)
    );
    let _ = id;
}

#[test]
fn a_server_dying_with_a_pending_caller_wakes_it_with_peer_died() {
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    world.ipc.call(client, id).unwrap();
    world.ipc.recv(server, id).unwrap();
    world.ipc.delivered(client, server);
    world.die(server);
    assert_eq!(world.woken[client], Some(Error::PeerDied));
    assert_eq!(world.ipc.wait_of(client), Wait::Idle);
}

#[test]
fn a_caller_dying_while_queued_leaves_the_endpoint_working() {
    let (mut world, id) = setup();
    let (server, client, other) = ids();
    world.give(other, id, Rights::SEND, 9);
    world.ipc.call(client, id).unwrap();
    world.die(client);
    assert_eq!(world.ipc.wait_of(client), Wait::Idle);
    assert_eq!(world.ipc.call(other, id), Ok(CallStart::Queued));
    assert_eq!(world.ipc.recv(server, id), Ok(RecvStart::Caller(other)));
}

#[test]
fn a_caller_dying_after_being_received_clears_the_servers_pending_slot() {
    let (mut world, id) = setup();
    let (server, client, _) = ids();
    world.ipc.call(client, id).unwrap();
    world.ipc.recv(server, id).unwrap();
    world.ipc.delivered(client, server);
    world.die(client);
    assert_eq!(world.ipc.pending_caller(server), Err(Error::NoCaller));
    // The server goes on: it can receive again.
    assert!(world.ipc.recv(server, id).is_ok());
}

#[test]
fn a_blocked_server_dying_leaves_no_wait_behind() {
    let (mut world, id) = setup();
    let (server, ..) = ids();
    world.ipc.recv(server, id).unwrap();
    world.die(server);
    assert!(world.ipc.is_quiet());
}

#[test]
fn death_closes_every_capability_and_frees_what_nobody_holds() {
    let (mut world, _) = setup();
    let (server, client, _) = ids();
    world.die(server);
    assert!(world.tables[server].is_empty());
    world.die(client);
    assert!(world.tables[client].is_empty());
    assert_eq!(world.ipc.endpoints_in_use(), 0);
    assert!(world.ipc.is_quiet());
}

#[test]
fn a_death_is_idempotent_for_an_empty_process() {
    let mut world = World::new();
    world.die(1);
    world.die(1);
    assert!(world.ipc.is_quiet());
}

/// Every interleaving of three threads doing calls, receives, replies, closes and
/// deaths leaves the counts of the pool equal to what the tables hold, and a
/// quiet system when all are dead.
#[test]
fn counts_match_the_tables_after_every_sequence() {
    fn count(world: &World, id: EndpointId) -> (u16, u16, u16) {
        let mut totals = (0, 0, 0);
        for table in &world.tables {
            for slot in &table.slots {
                if let Some(c) = slot.capability
                    && c.endpoint == id
                {
                    totals.0 += 1;
                    totals.1 += u16::from(c.rights.contains(Rights::SEND));
                    totals.2 += u16::from(c.rights.contains(Rights::RECV));
                }
            }
        }
        totals
    }
    // A deterministic walk through many states.
    let mut seed: u64 = 12345;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for _round in 0..200 {
        let mut world = World::new();
        let handle = world.endpoint(1);
        let id = world.id_of(1, handle);
        world.give(2, id, Rights::SEND, 2);
        world.give(3, id, Rights::SEND.union(Rights::RECV), 3);
        for _ in 0..30 {
            let thread = 1 + next() % 3;
            let idle = world.ipc.wait_of(thread) == Wait::Idle;
            match next() % 6 {
                0 if idle => {
                    if let Ok(CallStart::Receiver(r)) = world.ipc.call(thread, id) {
                        world.ipc.delivered(thread, r);
                    }
                }
                1 if idle => {
                    if let Ok(RecvStart::Caller(c)) = world.ipc.recv(thread, id) {
                        world.ipc.delivered(c, thread);
                    }
                }
                2 if world.ipc.pending_of(thread).is_some() => {
                    world.ipc.replied(thread);
                }
                3 => {
                    let slot = next() % 3;
                    let generation = world.tables[thread].slots[slot].generation;
                    if world.tables[thread]
                        .get(Handle::new(slot, generation))
                        .is_ok()
                        && world.ipc.wait_of(thread) == Wait::Idle
                    {
                        world.close(thread, Handle::new(slot, generation));
                    }
                }
                4 => world.die(thread),
                _ => {}
            }
            if world.ipc.endpoints_in_use() == 1 {
                let endpoint = world.ipc.endpoint(id).expect("live");
                assert_eq!(
                    (endpoint.holders, endpoint.senders, endpoint.receivers),
                    count(&world, id)
                );
            } else {
                assert_eq!(count(&world, id), (0, 0, 0));
            }
        }
        for thread in 1..=3 {
            world.die(thread);
        }
        assert_eq!(world.ipc.endpoints_in_use(), 0);
        assert!(world.ipc.is_quiet());
    }
}

#[test]
fn error_codes_are_the_abi() {
    assert_eq!(Error::BadPointer.code(), -2);
    assert_eq!(Error::TooLong.code(), -3);
    assert_eq!(Error::BadHandle.code(), -4);
    assert_eq!(Error::NoRight.code(), -5);
    assert_eq!(Error::Dead.code(), -6);
    assert_eq!(Error::PeerDied.code(), -7);
    assert_eq!(Error::NoCaller.code(), -8);
    assert_eq!(Error::Busy.code(), -9);
    assert_eq!(Error::BufferTooSmall.code(), -10);
    assert_eq!(Error::NoSpace.code(), -11);
    assert_eq!(Error::BadArgument.code(), -12);
}
