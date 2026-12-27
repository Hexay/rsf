//! Group membership and subscriptions: Facepunch.Network's `Group`, `Subscriber` and the
//! `Networkable` group transitions, plus the `BasePlayer` visibility callbacks.

use std::collections::{BTreeMap, HashMap};

use bevy_ecs::prelude::*;
use bytes::Bytes;
use rsf_net::{DestroyMode, EntityDestroy, GroupDestroy, GroupEnter, GroupLeave};

use super::net_queue::NetworkQueue;
use super::tiles::push_unique;
use super::visibility::VisibilityGrid;
use super::{NetId, Networkable};
use crate::net::{ConnId, Outbox, SendInfo, encode};

/// Who is in, and who watches, each group. Vecs keep vanilla's `ListHashSet` insertion order.
#[derive(Resource, Debug, Default)]
pub struct Groups {
    members: BTreeMap<u32, Vec<NetId>>,
    subscribers: BTreeMap<u32, Vec<ConnId>>,
    /// Entities inside their `ServerInit` (`lifecycle::server_init`; nested spawns stack): `!isSpawned`.
    spawning: Vec<Entity>,
}

impl Groups {
    pub fn begin_server_init(&mut self, e: Entity) {
        self.spawning.push(e);
    }

    pub fn end_server_init(&mut self) {
        self.spawning.pop();
    }

    pub fn is_spawning(&self, e: Entity) -> bool {
        self.spawning.contains(&e)
    }

    pub fn members(&self, group: u32) -> &[NetId] {
        self.members.get(&group).map_or(&[], Vec::as_slice)
    }

    /// Every group that has (or had) members, by id.
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.members.keys().copied()
    }

    pub fn subscribers(&self, group: u32) -> &[ConnId] {
        self.subscribers.get(&group).map_or(&[], Vec::as_slice)
    }

    /// `Group.subscribers`: null until the group's first subscriber, an empty list after its last.
    pub fn subscriber_list(&self, group: u32) -> Option<&[ConnId]> {
        self.subscribers.get(&group).map(Vec::as_slice)
    }

    /// The vector bench's: a list without anyone in it, and every such list gone again.
    pub fn open_subscriber_list(&mut self, group: u32) {
        self.subscribers.entry(group).or_default();
    }

    pub fn drop_empty_subscriber_lists(&mut self) {
        self.subscribers.retain(|_, v| !v.is_empty());
    }

    /// Every group `conn` is subscribed to, by id.
    pub fn groups_of(&self, conn: ConnId) -> Vec<u32> {
        self.subscribers
            .iter()
            .filter(|(_, s)| s.contains(&conn))
            .map(|(&g, _)| g)
            .collect()
    }

    /// port: Network.Visibility.Group.Join
    #[crate::probe::hit]
    pub fn join(&mut self, group: u32, id: NetId) {
        push_unique(self.members.entry(group).or_default(), id);
    }

    /// Only the members `keep` holds for, in their order.
    pub fn retain(&mut self, keep: impl Fn(NetId) -> bool) {
        self.members.values_mut().for_each(|v| v.retain(|&id| keep(id)));
        self.members.retain(|_, v| !v.is_empty());
    }

    /// `id` joins `group` behind the members from slot `from` on, but ahead of those `behind` holds for.
    pub fn join_between(&mut self, group: u32, id: NetId, from: usize, behind: impl Fn(NetId) -> bool) {
        let v = self.members.entry(group).or_default();
        if v.contains(&id) {
            return;
        }
        let (after, before): (Vec<NetId>, Vec<NetId>) = v.split_off(from).into_iter().partition(|&m| behind(m));
        v.extend(before);
        v.push(id);
        v.extend(after);
    }

    /// `id` to just before (or after) `anchor` when on its other side: a pinned slot order vanilla
    /// reached through leaves a replay doesn't carry (`npc::AheadOfParent`).
    pub fn move_next_to(&mut self, group: u32, id: NetId, anchor: NetId, before: bool) {
        let Some(v) = self.members.get_mut(&group) else { return };
        let (Some(i), Some(a)) = (v.iter().position(|&m| m == id), v.iter().position(|&m| m == anchor)) else { return };
        if (i > a) == before {
            let m = v.remove(i);
            v.insert(a, m);
        }
    }

    /// `group`'s members in `order` (ids not in it skipped), ours' unrecorded ones after in their
    /// order (`group_pins::seed_order`). Returns (recorded but absent, ours unrecorded).
    pub fn seed_order(&mut self, group: u32, order: &[NetId]) -> (usize, usize) {
        let Some(v) = self.members.get_mut(&group) else { return (order.len(), 0) };
        let (have, recorded): (std::collections::HashSet<NetId>, std::collections::HashSet<NetId>) =
            (v.iter().copied().collect(), order.iter().copied().collect());
        let mut seeded: Vec<NetId> = order.iter().copied().filter(|id| have.contains(id)).collect();
        let (absent, before) = (order.len() - seeded.len(), seeded.len());
        seeded.extend(v.iter().copied().filter(|id| !recorded.contains(id)));
        let rest = seeded.len() - before;
        *v = seeded;
        (absent, rest)
    }

    /// port: Network.Visibility.Group.Leave (`networkables` is a ListHashSet)
    #[crate::probe::hit]
    pub fn leave(&mut self, group: u32, id: NetId) {
        if let Some(v) = self.members.get_mut(&group) {
            list_hash_set_remove(v, id);
            if v.is_empty() {
                self.members.remove(&group);
            }
        }
    }

    /// port: Network.Visibility.Subscriber.Subscribe(Group)
    #[crate::probe::hit]
    pub fn subscribe(&mut self, group: u32, conn: ConnId) {
        push_unique(self.subscribers.entry(group).or_default(), conn);
    }

    /// port: Network.Visibility.Subscriber.Unsubscribe (`Group.subscribers` is a List)
    #[crate::probe::hit]
    pub fn unsubscribe(&mut self, group: u32, conn: ConnId) {
        if let Some(v) = self.subscribers.get_mut(&group) {
            v.retain(|c| *c != conn);
        }
    }
}

/// port: ListHashSet.Remove(T) — the last element takes the removed one's place.
#[crate::probe::hit]
pub fn list_hash_set_remove<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if let Some(i) = v.iter().position(|y| *y == x) {
        v.swap_remove(i);
    }
}

/// `Networkable.subscriber` of a connected player, plus the per-connection snapshot state.
#[derive(Component, Debug)]
pub struct Subscriber {
    pub conn: ConnId,
    /// `subscriber.subscribed`, in subscription order.
    pub subscribed: Vec<u32>,
    /// `Networkable.updateSubscriptions`.
    pub update: bool,
    /// `BasePlayer.SnapshotQueue`: entities still to send.
    pub snapshot_queue: NetworkQueue,
    /// `BasePlayer.networkQueue[Update]`: `SendNetworkUpdate`s waiting for this player's next
    /// update (`entity::admission`).
    pub update_queue: NetworkQueue,
    /// `connection.validate.entityUpdates`: the `Entities` ordering counter.
    pub entity_updates: u32,
    /// `BasePlayer.lastSubscriptionTick`, seconds.
    pub last_subscription_tick: f32,
    /// When (sim time) this player's last `SendEntityUpdates` ran and what it sent
    /// (`animal::puppet::step`).
    pub flushed: Option<(std::time::Duration, Vec<Entity>)>,
    /// In `BasePlayer.playersRecordingClientDemos` (`super::demo_snapshot`); a disconnect takes it out.
    pub recording_demo: bool,
}

impl Subscriber {
    pub fn new(conn: ConnId) -> Self {
        Self {
            conn,
            subscribed: Vec::new(),
            update: true,
            snapshot_queue: NetworkQueue::default(),
            update_queue: NetworkQueue::default(),
            entity_updates: 0,
            last_subscription_tick: f32::NEG_INFINITY,
            flushed: None,
            recording_demo: false,
        }
    }

    /// port: BasePlayer.SendSnapshots (one entity)
    #[crate::probe::hit]
    pub fn queue(&mut self, id: NetId) {
        self.snapshot_queue.add(id);
    }
}

/// The subscribing player of each connection.
#[derive(Resource, Debug, Default)]
pub struct SubscriberIndex(pub HashMap<ConnId, Entity>);

/// `BaseEntity.globalBroadcast` set for good (cargo planes, supply drops): the global group, and
/// `TransformChanged` skips `ValidBounds`.
#[derive(Component, Debug, Clone, Copy)]
pub struct GlobalBroadcast;

pub fn set_global_broadcast(world: &mut World, e: Entity) {
    set_global_broadcast_in(world, e, crate::entity::visibility::GLOBAL_GROUP);
}

/// [`set_global_broadcast`] into `GetGlobalNetworkGroup(globalNetworkBehavior)`'s group.
pub fn set_global_broadcast_in(world: &mut World, e: Entity, group: u32) {
    world.entity_mut(e).insert(GlobalBroadcast);
    switch_group(world, e, group);
}

/// port: Networkable.SwitchGroup (+ OnGroupTransition, OnNetworkGroupChange's cache
/// invalidation) — moves `e` to `new`, re-subscribes a
/// moving subscriber first (so it never loses sight of itself), then viewers that gain sight
/// get it queued and viewers that lose sight get `EntityDestroy`.
#[crate::probe::hit]
pub fn switch_group(world: &mut World, e: Entity, new: u32) -> bool {
    switch_group_then(world, e, new, |_| {})
}

/// [`switch_group`] with `on_change` (`handler.OnNetworkGroupChange`: children following) run
/// after the join and before the viewers' transition.
pub fn switch_group_then(world: &mut World, e: Entity, new: u32, on_change: impl FnOnce(&mut World)) -> bool {
    let Some(net) = world.get::<Networkable>(e) else {
        return false;
    };
    let (id, old) = (net.id, net.group);
    if old == Some(new) {
        return false;
    }
    {
        let mut g = world.resource_mut::<Groups>();
        if let Some(o) = old {
            g.leave(o, id);
        }
        g.join(new, id);
    }
    if let Some(mut net) = world.get_mut::<Networkable>(e) {
        net.group = Some(new);
    }
    super::net_cache::invalidate(world, e);
    on_subscription_change(world, e);
    on_change(world);
    let (entered, left) = {
        let g = world.resource::<Groups>();
        match old {
            None => (g.subscribers(new).to_vec(), Vec::new()),
            Some(o) => diff(g.subscribers(o), g.subscribers(new)),
        }
    };
    if old.is_some() || !entered.is_empty() {
        on_network_subscribers_enter(world, e, &entered);
    }
    if old.is_some() {
        on_network_subscribers_leave(world, e, &left);
    }
    true
}

/// `(in b not a, in a not b)`, in `b`'s then `a`'s order (`ListHashSet.Compare`).
pub fn diff<T: PartialEq + Copy>(a: &[T], b: &[T]) -> (Vec<T>, Vec<T>) {
    let added = b.iter().filter(|x| !a.contains(x)).copied().collect();
    let removed = a.iter().filter(|x| !b.contains(x)).copied().collect();
    (added, removed)
}

/// port: Networkable.OnSubscriptionChange — a subscriber always watches its own group, then the
/// near ring at once (`UpdateHighPrioritySubscriptions`); the far ring waits for the next pass.
#[crate::probe::hit]
pub fn on_subscription_change(world: &mut World, e: Entity) {
    let Some(group) = world.get::<Networkable>(e).and_then(|n| n.group) else {
        return;
    };
    let Some(mut sub) = world.get_mut::<Subscriber>(e) else {
        return;
    };
    sub.update = true;
    if !sub.subscribed.contains(&group) {
        subscribe(world, e, group);
    }
    update_high_priority_subscriptions(world, e, group);
}

/// port: Networkable.UpdateHighPrioritySubscriptions — only adds (no room groups in M1).
#[crate::probe::hit]
fn update_high_priority_subscriptions(world: &mut World, e: Entity, group: u32) {
    let near = world.resource::<VisibilityGrid>().visible_from_near(group);
    let near = super::secondary::add_secondary(world, e, near);
    let Some(sub) = world.get::<Subscriber>(e) else {
        return;
    };
    let (added, _) = diff(&sub.subscribed, &near);
    for g in added {
        subscribe(world, e, g);
    }
}

/// `subscriber.Subscribe` + `OnNetworkGroupEnter`.
pub fn subscribe(world: &mut World, e: Entity, group: u32) {
    let Some(mut sub) = world.get_mut::<Subscriber>(e) else {
        return;
    };
    sub.subscribed.push(group);
    let conn = sub.conn;
    world.resource_mut::<Groups>().subscribe(group, conn);
    enter_visibility(world, e, group);
}

/// port: BasePlayer.EnterVisibility — `GroupEnter` (ServerMgr.OnEnterVisibility), then every
/// member of the group queued for a snapshot.
#[crate::probe::hit]
pub fn enter_visibility(world: &mut World, e: Entity, group: u32) {
    let members = world.resource::<Groups>().members(group).to_vec();
    let Some(mut sub) = world.get_mut::<Subscriber>(e) else {
        return;
    };
    let conn = sub.conn;
    // TODO(exact): same-frame order of boot-spawned children (catapult seat/ammo_storage, clocks3-loot-w8) is their join order, which follows bevy table order; matches vanilla by luck (fix-snapqueue, det scenario)
    for id in members {
        sub.queue(id);
    }
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &GroupEnter(group), SendInfo::RELIABLE);
}

/// port: ServerMgr.OnLeaveVisibility — `GroupLeave` then `GroupDestroy`.
#[crate::probe::hit]
pub fn leave_visibility(outbox: &mut Outbox, conn: ConnId, group: u32) {
    outbox.send_payload(conn, &GroupLeave(group), SendInfo::RELIABLE);
    outbox.send_payload(conn, &GroupDestroy(group), SendInfo::RELIABLE);
}

/// port: BaseNetworkable.OnNetworkSubscribersEnter — `QueueUpdate(NetworkQueue.Update)` for each:
/// the update queue, not the SnapshotQueue.
#[crate::probe::hit]
pub fn on_network_subscribers_enter(world: &mut World, e: Entity, connections: &[ConnId]) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else { return };
    for conn in connections {
        let Some(&viewer) = world.resource::<SubscriberIndex>().0.get(conn) else { continue };
        if let Some(mut sub) = world.get_mut::<Subscriber>(viewer) {
            sub.update_queue.add(id);
        }
    }
}

/// port: BaseNetworkable.OnNetworkSubscribersLeave
#[crate::probe::hit]
pub fn on_network_subscribers_leave(world: &mut World, e: Entity, connections: &[ConnId]) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else { return };
    if !connections.is_empty() {
        destroy_on(world, connections, id);
    }
}

/// `EntityDestroy` of `id`, mode None, to `conns`.
pub fn destroy_on(world: &mut World, conns: &[ConnId], id: NetId) {
    let msg = EntityDestroy {
        id: id.0,
        mode: DestroyMode::NONE,
    };
    if let Some(data) = encode(&msg) {
        broadcast(world, conns, &data);
    }
}

fn broadcast(world: &mut World, conns: &[ConnId], data: &Bytes) {
    world
        .resource_mut::<Outbox>()
        .broadcast(conns.iter().copied(), data, SendInfo::RELIABLE);
}
