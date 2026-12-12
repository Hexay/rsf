//! `ConnectionQueue` (ConnectionQueue.cs): the join queue and rejoin-reserved slots. Breadth pass:
//! unwired (`handshake::approve` still joins at once). Clock = `realtimeSinceStartup` (`now`).
//! Side effects vanilla does in place (state writes, `ServerMgr.JoinGame`, QueueUpdate sends)
//! are returned as `QueueEffect`s, in vanilla's order.

use rsf_net::QueueUpdate;

use super::ConnState;
use crate::net::ConnId;
use crate::users::UserGroup;

/// The `Network.Connection` fields the queue reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueuedConn {
    pub id: ConnId,
    pub userid: u64,
    pub skip_queue: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QueueEffect {
    SetState(ConnId, ConnState),
    /// `ServerMgr.JoinGame(connection)`.
    JoinGame(ConnId),
    Send(ConnId, QueueUpdate),
}

/// `ReservedServerSlot`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReservedSlot {
    pub user_id: u64,
    pub expiry: f32,
}

/// What `CanJumpQueue` reads besides the connection: `DeveloperList` and `ServerUsers`.
#[derive(Debug, Clone, Copy)]
pub struct JumpInfo {
    pub developer: bool,
    pub group: Option<UserGroup>,
}

#[derive(Debug, Clone, Default)]
pub struct ConnectionQueue {
    pub queue: Vec<QueuedConn>,
    pub joining: Vec<QueuedConn>,
    pub reserved_slots: Vec<ReservedSlot>,
    pub next_cleanup_reserved_slots: f32,
    pub next_message_time: f32,
}

impl ConnectionQueue {
    /// port: ConnectionQueue.get_ReservedCount
    #[crate::probe::hit]
    pub fn reserved_count(&self) -> i32 {
        self.reserved_slots.len() as i32
    }

    /// port: ConnectionQueue.get_Queued
    #[crate::probe::hit]
    pub fn queued(&self) -> i32 {
        self.queue.len() as i32
    }

    /// port: ConnectionQueue.get_Joining
    #[crate::probe::hit]
    pub fn joining_count(&self) -> i32 {
        self.joining.len() as i32
    }

    /// port: ConnectionQueue.IsServerFull — `ServerMgr.AvailableSlots - Joining <= 0`
    /// (`server_mgr_port::available_slots`).
    #[crate::probe::hit]
    pub fn is_server_full(&self, available_slots: i32) -> bool {
        available_slots - self.joining_count() <= 0
    }

    /// port: ConnectionQueue.SkipQueue
    #[crate::probe::hit]
    pub fn skip_queue(&mut self, userid: u64, fx: &mut Vec<QueueEffect>) {
        if let Some(c) = self.queue.iter().find(|c| c.userid == userid).copied() {
            self.join_game(c, fx);
        }
    }

    /// port: ConnectionQueue.Join
    #[crate::probe::hit]
    pub fn join(&mut self, c: QueuedConn, jump: JumpInfo, available_slots: i32, now: f32, fx: &mut Vec<QueueEffect>) {
        self.next_message_time = 0.0;
        if (self.queued() == 0 && !self.is_server_full(available_slots)) || self.can_jump_queue(c, jump, now) {
            self.join_game(c, fx);
            return;
        }
        fx.push(QueueEffect::SetState(c.id, ConnState::InQueue));
        self.queue.push(c);
    }

    /// port: ConnectionQueue.Cycle — `available_slots` is re-read per `IsServerFull` (the parameter
    /// is unused by vanilla).
    #[crate::probe::hit]
    pub fn cycle(&mut self, available_slots: impl Fn(&Self) -> i32, now: f32, fx: &mut Vec<QueueEffect>) {
        if now > self.next_cleanup_reserved_slots {
            self.next_cleanup_reserved_slots = now + 1.0;
            self.cleanup_expired_reserved_slots(now);
        }
        if !self.queue.is_empty() {
            self.send_queue_updates(now, fx);
            if !self.is_server_full(available_slots(self)) {
                let c = self.queue[0];
                self.join_game(c, fx);
            }
        }
    }

    /// port: ConnectionQueue.SendQueueUpdates — every 10 s, each queued connection its position.
    #[crate::probe::hit]
    pub fn send_queue_updates(&mut self, now: f32, fx: &mut Vec<QueueEffect>) {
        if self.next_message_time > now {
            return;
        }
        self.next_message_time = now + 10.0;
        for (i, c) in self.queue.iter().enumerate() {
            fx.push(send_queue_update(c.id, self.queued(), i as i32));
        }
    }

    /// port: ConnectionQueue.RemoveConnection
    #[crate::probe::hit]
    pub fn remove_connection(&mut self, id: ConnId) {
        if remove_first(&mut self.queue, id) {
            self.next_message_time = 0.0;
        }
        remove_first(&mut self.joining, id);
    }

    /// port: ConnectionQueue.TryAddReservedSlot — `rejoin_delay` is `ConVar.Server.rejoin_delay`.
    #[crate::probe::hit]
    pub fn try_add_reserved_slot(&mut self, userid: u64, can_reserve_slot: bool, state: ConnState, rejoin_delay: i32, now: f32) {
        if can_reserve_slot && matches!(state, ConnState::Connected | ConnState::Welcoming) {
            self.add_reservation(userid, rejoin_delay, now);
        }
    }

    /// port: ConnectionQueue.JoinGame
    #[crate::probe::hit]
    pub fn join_game(&mut self, c: QueuedConn, fx: &mut Vec<QueueEffect>) {
        remove_first(&mut self.queue, c.id);
        fx.push(QueueEffect::SetState(c.id, ConnState::Welcoming));
        self.remove_reserved_slot(c.userid);
        self.next_message_time = 0.0;
        self.joining.push(c);
        fx.push(QueueEffect::JoinGame(c.id));
    }

    /// port: ConnectionQueue.JoinedGame
    #[crate::probe::hit]
    pub fn joined_game(&mut self, id: ConnId) {
        self.remove_connection(id);
    }

    /// port: ConnectionQueue.AddReservation
    #[crate::probe::hit]
    pub fn add_reservation(&mut self, user_id: u64, rejoin_delay: i32, now: f32) {
        let i = match self.find_queue_spot(user_id) {
            Some(i) => i,
            None => {
                self.reserved_slots.push(ReservedSlot { user_id: 0, expiry: 0.0 });
                self.reserved_slots.len() - 1
            }
        };
        self.reserved_slots[i] = ReservedSlot { user_id, expiry: now + rejoin_delay as f32 };
    }

    /// port: ConnectionQueue.CleanupExpiredReservedSlots
    #[crate::probe::hit]
    pub fn cleanup_expired_reserved_slots(&mut self, now: f32) {
        // gotcha: `!(now > expiry)` keeps a NaN expiry, as vanilla's `now > expiry` removal does.
        self.reserved_slots.retain(|s| now.partial_cmp(&s.expiry) != Some(std::cmp::Ordering::Greater));
    }

    /// port: ConnectionQueue.FindQueueSpot — the slot's index.
    #[crate::probe::hit]
    pub fn find_queue_spot(&self, user_id: u64) -> Option<usize> {
        self.reserved_slots.iter().position(|s| s.user_id == user_id)
    }

    /// port: ConnectionQueue.RemoveReservedSlot
    #[crate::probe::hit]
    pub fn remove_reserved_slot(&mut self, user_id: u64) {
        self.reserved_slots.retain(|s| s.user_id != user_id);
    }

    /// port: ConnectionQueue.CanJumpQueue
    #[crate::probe::hit]
    pub fn can_jump_queue(&self, c: QueuedConn, jump: JumpInfo, now: f32) -> bool {
        if c.skip_queue || jump.developer {
            return true;
        }
        if matches!(jump.group, Some(UserGroup::Moderator | UserGroup::Owner | UserGroup::SkipQueue)) {
            return true;
        }
        self.reserved_slots.iter().any(|s| s.user_id == c.userid && s.expiry > now)
    }

    /// port: ConnectionQueue.IsQueued
    #[crate::probe::hit]
    pub fn is_queued(&self, userid: u64) -> bool {
        self.queue.iter().any(|c| c.userid == userid)
    }

    /// port: ConnectionQueue.IsJoining
    #[crate::probe::hit]
    pub fn is_joining(&self, userid: u64) -> bool {
        self.joining.iter().any(|c| c.userid == userid)
    }
}

/// port: ConnectionQueue.SendQueueUpdate — `(ushort)Queued, (ushort)position`.
#[crate::probe::hit]
pub fn send_queue_update(id: ConnId, queued: i32, position: i32) -> QueueEffect {
    QueueEffect::Send(id, QueueUpdate { queued: queued as u16, position: position as u16 })
}

/// `List.Remove`: the first match only.
fn remove_first(v: &mut Vec<QueuedConn>, id: ConnId) -> bool {
    match v.iter().position(|c| c.id == id) {
        Some(i) => {
            v.remove(i);
            true
        }
        None => false,
    }
}
