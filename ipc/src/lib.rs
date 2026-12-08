//! Capabilities and the rendezvous of messages (ADR 0043).
//!
//! No architecture code, no `unsafe` and no memory of the user: the capability
//! table of a process, the pool of endpoints, who waits on what, and what a
//! death changes. The kernel moves the bytes and the registers and calls this
//! crate for the decisions on tables, waits and deaths, tested on the host; the
//! rights reduction and the move of a message are the kernel's, shown by the
//! boot test.

#![no_std]

use sched::{MAX_THREADS, ThreadIndex};

/// Slots in the capability table of one process.
pub const MAX_SLOTS: usize = 32;
/// Endpoints in the kernel's pool.
pub const MAX_ENDPOINTS: usize = 64;
/// Endpoints one process may have created and not seen freed.
pub const ENDPOINT_QUOTA: usize = 4;
/// The most bytes a message holds.
pub const MAX_MESSAGE: usize = 256;

/// What a call may return when it is refused. The values are the ABI (ADR 0039
/// has `-1` for an unknown call; ADR 0043 the others).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BadPointer,
    TooLong,
    BadHandle,
    NoRight,
    Dead,
    PeerDied,
    NoCaller,
    Busy,
    BufferTooSmall,
    NoSpace,
    BadArgument,
}

impl Error {
    pub const fn code(self) -> i64 {
        match self {
            Self::BadPointer => -2,
            Self::TooLong => -3,
            Self::BadHandle => -4,
            Self::NoRight => -5,
            Self::Dead => -6,
            Self::PeerDied => -7,
            Self::NoCaller => -8,
            Self::Busy => -9,
            Self::BufferTooSmall => -10,
            Self::NoSpace => -11,
            Self::BadArgument => -12,
        }
    }
}

/// A set of rights. An operation needs all the bits it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rights(u8);

impl Rights {
    pub const NONE: Self = Self(0);
    pub const SEND: Self = Self(1);
    pub const RECV: Self = Self(2);
    pub const DUP: Self = Self(4);
    pub const MINT: Self = Self(8);
    pub const TRANSFER: Self = Self(16);
    pub const ALL: Self = Self(31);

    /// The rights a program asked for, or `None` when it names a bit that is not a right.
    pub fn from_bits(bits: u64) -> Option<Self> {
        (bits & !u64::from(Self::ALL.0) == 0).then_some(Self(bits as u8))
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, needed: Self) -> bool {
        self.0 & needed.0 == needed.0
    }

    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

/// The name of a capability as a program sees it: the slot in its own table in
/// the low 8 bits and the slot's generation above them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle(pub u64);

impl Handle {
    pub const fn new(slot: usize, generation: u32) -> Self {
        Self((generation as u64) << 8 | slot as u64)
    }

    fn slot(self) -> usize {
        (self.0 & 0xff) as usize
    }

    fn generation(self) -> u64 {
        self.0 >> 8
    }
}

/// An endpoint of the pool; the generation tells a freed and reused one apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndpointId {
    index: u8,
    generation: u32,
}

/// What a slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capability {
    pub endpoint: EndpointId,
    pub rights: Rights,
    /// Set when minted, never changed, never read by the kernel.
    pub badge: u64,
}

#[derive(Clone, Copy)]
struct Slot {
    /// Increases each time the slot is freed. Never 0, so handle 0 is never valid.
    generation: u32,
    capability: Option<Capability>,
}

/// The capabilities of one process.
pub struct CapTable {
    slots: [Slot; MAX_SLOTS],
}

impl CapTable {
    pub const fn new() -> Self {
        Self {
            slots: [Slot {
                generation: 1,
                capability: None,
            }; MAX_SLOTS],
        }
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.in_use() == 0
    }

    pub fn in_use(&self) -> usize {
        self.slots.iter().filter(|s| s.capability.is_some()).count()
    }

    pub fn has_space(&self) -> bool {
        self.slots.iter().any(|s| s.capability.is_none())
    }

    /// Steps 1 and 2 of ADR 0043: the slot exists and is in use, and the
    /// generation matches. The two failures are not told apart.
    pub fn get(&self, handle: Handle) -> Result<Capability, Error> {
        let slot = self.slots.get(handle.slot()).ok_or(Error::BadHandle)?;
        match slot.capability {
            Some(capability) if u64::from(slot.generation) == handle.generation() => Ok(capability),
            _ => Err(Error::BadHandle),
        }
    }

    /// Puts `capability` in the first free slot.
    pub fn insert(&mut self, capability: Capability) -> Result<Handle, Error> {
        let (index, slot) = self
            .slots
            .iter_mut()
            .enumerate()
            .find(|(_, slot)| slot.capability.is_none())
            .ok_or(Error::NoSpace)?;
        slot.capability = Some(capability);
        Ok(Handle::new(index, slot.generation))
    }

    /// Frees the slot: the handle, and every copy of its value, is stale from now on.
    pub fn remove(&mut self, handle: Handle) -> Result<Capability, Error> {
        let capability = self.get(handle)?;
        let slot = &mut self.slots[handle.slot()];
        slot.capability = None;
        // Never 0: a wrapped generation would make handle 0 valid.
        slot.generation = slot.generation.wrapping_add(1).max(1);
        Ok(capability)
    }
}

impl Default for CapTable {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy)]
struct Endpoint {
    generation: u32,
    live: bool,
    /// Whose quota it counts against; cleared when that thread dies.
    creator: Option<ThreadIndex>,
    /// Capabilities that name it, by right.
    holders: u16,
    senders: u16,
    receivers: u16,
}

/// What a thread is waiting for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Idle,
    /// Queued as a caller on an endpoint, not yet received.
    Calling {
        endpoint: EndpointId,
        order: u64,
    },
    /// Blocked in `recv`.
    Receiving {
        endpoint: EndpointId,
        order: u64,
    },
    /// Received by `server`, which has not replied.
    AwaitingReply {
        server: ThreadIndex,
    },
}

#[derive(Clone, Copy)]
struct ThreadState {
    wait: Wait,
    /// The caller this thread received and has not answered.
    pending: Option<ThreadIndex>,
}

/// A thread the kernel must wake with `error` as its call's result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wake {
    pub thread: ThreadIndex,
    pub error: Error,
}

/// What `call` found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallStart {
    /// A server is blocked in `recv` on the endpoint: deliver to it.
    Receiver(ThreadIndex),
    /// No server waits: the caller is queued and must block.
    Queued,
}

/// What `recv` found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecvStart {
    /// A caller is queued: take its message.
    Caller(ThreadIndex),
    /// Nothing to take: the receiver is queued and must block.
    Queued,
}

pub struct Ipc {
    endpoints: [Endpoint; MAX_ENDPOINTS],
    threads: [ThreadState; MAX_THREADS],
    next_order: u64,
}

impl Ipc {
    pub const fn new() -> Self {
        Self {
            endpoints: [Endpoint {
                generation: 1,
                live: false,
                creator: None,
                holders: 0,
                senders: 0,
                receivers: 0,
            }; MAX_ENDPOINTS],
            threads: [ThreadState {
                wait: Wait::Idle,
                pending: None,
            }; MAX_THREADS],
            next_order: 0,
        }
    }

    pub fn endpoints_in_use(&self) -> usize {
        self.endpoints.iter().filter(|e| e.live).count()
    }

    pub fn wait_of(&self, thread: ThreadIndex) -> Wait {
        self.threads[thread].wait
    }

    #[cfg(test)]
    pub fn pending_of(&self, thread: ThreadIndex) -> Option<ThreadIndex> {
        self.threads[thread].pending
    }

    /// Whether no thread waits and no call is pending: the state of a system
    /// with every process gone.
    pub fn is_quiet(&self) -> bool {
        self.threads
            .iter()
            .all(|t| t.wait == Wait::Idle && t.pending.is_none())
    }

    fn endpoint(&self, id: EndpointId) -> Option<&Endpoint> {
        let endpoint = &self.endpoints[usize::from(id.index)];
        (endpoint.live && endpoint.generation == id.generation).then_some(endpoint)
    }

    /// Steps 1 to 4 of ADR 0043, the same for every call that needs a right: the
    /// slot and its generation, a live endpoint, the rights. `cap_close` and the
    /// move of a capability in a message use only the slot and generation.
    pub fn check(
        &self,
        table: &CapTable,
        handle: Handle,
        needed: Rights,
    ) -> Result<Capability, Error> {
        let capability = table.get(handle)?;
        self.endpoint(capability.endpoint).ok_or(Error::BadHandle)?;
        if !capability.rights.contains(needed) {
            return Err(Error::NoRight);
        }
        Ok(capability)
    }

    fn count_of(&self, creator: ThreadIndex) -> usize {
        self.endpoints
            .iter()
            .filter(|e| e.live && e.creator == Some(creator))
            .count()
    }

    /// A new endpoint with one capability's worth of references (all rights),
    /// which the caller must insert into a table that has room. `creator`'s
    /// quota is charged when there is one; the kernel's own endpoints have none.
    pub fn create(&mut self, creator: Option<ThreadIndex>) -> Result<EndpointId, Error> {
        if let Some(creator) = creator
            && self.count_of(creator) >= ENDPOINT_QUOTA
        {
            return Err(Error::NoSpace);
        }
        let index = self
            .endpoints
            .iter()
            .position(|e| !e.live)
            .ok_or(Error::NoSpace)?;
        let endpoint = &mut self.endpoints[index];
        endpoint.live = true;
        endpoint.creator = creator;
        endpoint.holders = 0;
        endpoint.senders = 0;
        endpoint.receivers = 0;
        Ok(EndpointId {
            index: index as u8,
            generation: endpoint.generation,
        })
    }

    /// A capability with `rights` now names `id`: the caller has put it in a table.
    pub fn capability_added(&mut self, id: EndpointId, rights: Rights) {
        let endpoint = &mut self.endpoints[usize::from(id.index)];
        assert!(endpoint.live && endpoint.generation == id.generation);
        endpoint.holders += 1;
        if rights.contains(Rights::SEND) {
            endpoint.senders += 1;
        }
        if rights.contains(Rights::RECV) {
            endpoint.receivers += 1;
        }
    }

    /// A capability left its table (closed, or its holder died). The last `RECV`
    /// holder gone wakes the callers queued with `Dead`; the last `SEND` holder
    /// gone wakes the servers blocked in `recv`; the last holder gone frees the endpoint.
    pub fn capability_removed(
        &mut self,
        id: EndpointId,
        rights: Rights,
        wake: &mut impl FnMut(Wake),
    ) {
        let endpoint = &mut self.endpoints[usize::from(id.index)];
        assert!(endpoint.live && endpoint.generation == id.generation);
        endpoint.holders -= 1;
        let mut dead_callers = false;
        let mut dead_receivers = false;
        if rights.contains(Rights::SEND) {
            endpoint.senders -= 1;
            dead_receivers = endpoint.senders == 0;
        }
        if rights.contains(Rights::RECV) {
            endpoint.receivers -= 1;
            dead_callers = endpoint.receivers == 0;
        }
        let freed = endpoint.holders == 0;
        if freed {
            endpoint.live = false;
            endpoint.creator = None;
            endpoint.generation = endpoint.generation.wrapping_add(1).max(1);
        }
        for (thread, state) in self.threads.iter_mut().enumerate() {
            let waiting = match state.wait {
                Wait::Calling { endpoint, .. } if dead_callers => endpoint == id,
                Wait::Receiving { endpoint, .. } if dead_receivers => endpoint == id,
                _ => false,
            };
            if waiting {
                state.wait = Wait::Idle;
                wake(Wake {
                    thread,
                    error: Error::Dead,
                });
            }
        }
    }

    /// The oldest thread whose wait `matches`.
    fn oldest(&self, matches: impl Fn(&Wait) -> Option<u64>) -> Option<ThreadIndex> {
        self.threads
            .iter()
            .enumerate()
            .filter_map(|(thread, state)| matches(&state.wait).map(|order| (order, thread)))
            .min()
            .map(|(_, thread)| thread)
    }

    fn next_order(&mut self) -> u64 {
        self.next_order += 1;
        self.next_order
    }

    /// `caller` calls `endpoint`, whose capability the caller has checked.
    pub fn call(&mut self, caller: ThreadIndex, id: EndpointId) -> Result<CallStart, Error> {
        let endpoint = self.endpoint(id).ok_or(Error::BadHandle)?;
        if endpoint.receivers == 0 {
            return Err(Error::Dead);
        }
        let waiting = self.oldest(|wait| match wait {
            Wait::Receiving { endpoint, order } if *endpoint == id => Some(*order),
            _ => None,
        });
        if let Some(receiver) = waiting {
            return Ok(CallStart::Receiver(receiver));
        }
        let order = self.next_order();
        self.threads[caller].wait = Wait::Calling {
            endpoint: id,
            order,
        };
        Ok(CallStart::Queued)
    }

    /// `receiver` receives on `endpoint`.
    pub fn recv(&mut self, receiver: ThreadIndex, id: EndpointId) -> Result<RecvStart, Error> {
        if self.threads[receiver].pending.is_some() {
            return Err(Error::Busy);
        }
        let endpoint = self.endpoint(id).ok_or(Error::BadHandle)?;
        let senders = endpoint.senders;
        let queued = self.oldest(|wait| match wait {
            Wait::Calling { endpoint, order } if *endpoint == id => Some(*order),
            _ => None,
        });
        if let Some(caller) = queued {
            return Ok(RecvStart::Caller(caller));
        }
        if senders == 0 {
            return Err(Error::Dead);
        }
        let order = self.next_order();
        self.threads[receiver].wait = Wait::Receiving {
            endpoint: id,
            order,
        };
        Ok(RecvStart::Queued)
    }

    /// The message of `caller` reached `receiver`: the caller waits for the
    /// reply and the receiver owes one. `receiver` was queued, or is the thread
    /// that is receiving now; `caller` was queued, or is the thread calling now.
    pub fn delivered(&mut self, caller: ThreadIndex, receiver: ThreadIndex) {
        assert!(self.threads[receiver].pending.is_none());
        self.threads[receiver].wait = Wait::Idle;
        self.threads[receiver].pending = Some(caller);
        self.threads[caller].wait = Wait::AwaitingReply { server: receiver };
    }

    /// The delivery failed: a queued thread is released from its wait (the kernel
    /// wakes it with the error).
    pub fn abandoned(&mut self, thread: ThreadIndex) {
        self.threads[thread].wait = Wait::Idle;
    }

    /// The caller `server` owes a reply to.
    pub fn pending_caller(&self, server: ThreadIndex) -> Result<ThreadIndex, Error> {
        self.threads[server].pending.ok_or(Error::NoCaller)
    }

    /// The reply reached the caller: the call is over.
    pub fn replied(&mut self, server: ThreadIndex) -> ThreadIndex {
        let caller = self.threads[server]
            .pending
            .take()
            .expect("a pending caller");
        assert_eq!(self.threads[caller].wait, Wait::AwaitingReply { server });
        self.threads[caller].wait = Wait::Idle;
        caller
    }

    /// `thread` ends. In this order, as ADR 0043 fixes: it leaves the queue it is
    /// in or the server's pending slot, a caller it owes a reply to wakes with
    /// `PeerDied`, every capability it holds is closed, and its quota is freed.
    pub fn thread_died(
        &mut self,
        thread: ThreadIndex,
        table: &mut CapTable,
        wake: &mut impl FnMut(Wake),
    ) {
        match self.threads[thread].wait {
            Wait::AwaitingReply { server } => self.threads[server].pending = None,
            Wait::Calling { .. } | Wait::Receiving { .. } | Wait::Idle => {}
        }
        self.threads[thread].wait = Wait::Idle;
        if let Some(caller) = self.threads[thread].pending.take() {
            self.threads[caller].wait = Wait::Idle;
            wake(Wake {
                thread: caller,
                error: Error::PeerDied,
            });
        }
        for slot in 0..MAX_SLOTS {
            let generation = table.slots[slot].generation;
            if let Ok(capability) = table.remove(Handle::new(slot, generation)) {
                self.capability_removed(capability.endpoint, capability.rights, wake);
            }
        }
        for endpoint in self.endpoints.iter_mut() {
            if endpoint.creator == Some(thread) {
                endpoint.creator = None;
            }
        }
    }
}

impl Default for Ipc {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
