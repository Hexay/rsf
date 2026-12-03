//! `TriggerHurtEx`, `TriggerMovement`, `TriggerMount` and `TriggerLadder` on networked hosts
//! (cacti, barricades, fires, car modules, ladders, trains, …), on
//! [`super::hurt`]'s physics-step clock; each record's state is a [`Slot`] in the host's
//! `HurtState`. Same-step enters go in net id order, as `hurt_volume::occupants`'.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3};

use super::hurt::HurtState;
use super::hurt_contents::Contents;
use super::hurt_ex_fields::{Kind, TYPES, kind, on, reach, records, volumes};
use crate::entity::net_cached::net_cached;
use crate::entity::player::Player;
use crate::entity::player_triggers;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::physics::Physics;
use crate::truth::Prefabs;

/// `Invoke(ProcessQueues, 0.1f)`.
const PROCESS_DELAY: f32 = 0.1;
/// Beyond its colliders' reach, how far a player's origin can be from a host and still overlap.
const PLAYER_EXTENT: f32 = 2.5;

/// `Invoke(CheckForMount, 3.6f)`.
pub(super) const MOUNT_CHECK_DELAY: f32 = 3.6;

/// One record's `entityContents` and, for a HurtEx / Mount, its queues and invokes.
#[derive(Debug, Clone)]
pub struct Slot {
    pub(super) kind: Kind,
    pub(super) contents: Contents,
    pub(super) add: Vec<Entity>,
    pub(super) leave: Vec<Entity>,
    /// The pending one-shot invoke: HurtEx `ProcessQueues`, Mount `CheckForMount`.
    pub(super) process_at: Option<f32>,
    pub(super) next_tick: Option<f32>,
    /// `entityInfo`: occupant → `lastPosition`.
    pub(super) info: Contents<Vec3>,
    /// TriggerMount's `entryInfo`: occupant → (`entryTime`, `entryPos`).
    pub(super) entry: Contents<(f32, Vec3)>,
}

impl Slot {
    fn new(kind: Kind) -> Self {
        let (contents, info, entry) = (Contents::default(), Contents::default(), Contents::default());
        Self { kind, contents, add: Vec::new(), leave: Vec::new(), process_at: None, next_tick: None, info, entry }
    }

    fn idle(&self) -> bool {
        self.contents.is_empty() && self.process_at.is_none() && self.info.is_empty() && self.entry.is_empty()
    }

    /// In this `IHurtTrigger`'s contents (`BasePlayer.EligibleForWounding`).
    pub(super) fn hurts(&self, e: Entity) -> bool {
        matches!(self.kind, Kind::HurtEx { .. }) && self.contents.contains(e)
    }

    /// port: TriggerBase.OnEntityLeave
    /// port: TriggerHurtEx.OnEntityLeave
    /// port: TriggerHurtEx.OnEmpty
    /// port: TriggerMount.OnEntityLeave
    #[crate::probe::hit]
    fn leave(&mut self, e: Entity, now: f32) {
        self.contents.retain(|p| p != e);
        match self.kind {
            Kind::HurtEx { .. } => {
                self.leave.push(e);
                self.process_at = Some(now + PROCESS_DELAY);
            }
            Kind::Mount => self.entry.remove(e),
            Kind::Movement { .. } | Kind::Ladder => {}
        }
        if self.contents.is_empty() {
            self.next_tick = None;
        }
    }

    /// port: TriggerBase.OnEntityEnter
    /// port: TriggerHurtEx.OnEntityEnter
    /// port: TriggerHurtEx.OnObjects
    /// port: TriggerMount.OnEntityEnter
    #[crate::probe::hit]
    fn enter(&mut self, e: Entity, now: f32, pos: Vec3) {
        let first = self.contents.is_empty();
        self.contents.enter(e, now);
        match self.kind {
            Kind::HurtEx { repeat_rate } => {
                self.add.push(e);
                self.process_at = Some(now + PROCESS_DELAY);
                if first {
                    self.next_tick = Some(now + repeat_rate);
                }
            }
            Kind::Mount => {
                self.entry.enter(e, (now, pos));
                self.process_at = Some(now + MOUNT_CHECK_DELAY);
            }
            Kind::Movement { .. } | Kind::Ladder => {}
        }
    }
}

#[derive(PartialEq)]
struct HostsKey;

/// Hosts whose prefab has an active record of [`TYPES`], in net id order, with its reach.
fn all_hosts(world: &mut World) -> std::sync::Arc<Vec<(u64, Entity, f32)>> {
    net_cached(world, HostsKey, |world| {
        let mut q = world.query::<(Entity, &Networkable)>();
        let Some(prefabs) = world.get_resource::<Prefabs>() else { return Vec::new() };
        let mut v: Vec<(u64, Entity, f32)> = q
            .iter(world)
            .filter_map(|(e, n)| {
                let recs = prefabs.get(n.prefab_id)?.components.trigger_records.iter().filter(|r| r.active && TYPES.contains(&r.ty.as_str()));
                recs.map(reach).reduce(f32::max).map(|r| (n.id.0, e, r))
            })
            .collect();
        v.sort_unstable_by_key(|h| h.0);
        v
    })
}

/// The hosts worth a step: occupied, or within reach of a player.
fn hosts_due(world: &mut World) -> Vec<Entity> {
    let all = all_hosts(world);
    let players: Vec<Vec3> = world.query_filtered::<&Transform, With<Player>>().iter(world).map(|t| t.position.into()).collect();
    all.iter()
        .filter(|&&(_, e, r)| {
            let busy = world.get::<HurtState>(e).is_some_and(|s| s.1.iter().any(|x| !x.idle()));
            let at = crate::entity::bounds::position(world, e).unwrap_or_default();
            busy || players.iter().any(|&p| (p - at).length() <= r + PLAYER_EXTENT)
        })
        .map(|&(_, e, _)| e)
        .collect()
}

/// port: TriggerHurtEx.InterestedInObject (a combat entity, no `NPCPlayer`) and TriggerMovement's
/// (any entity; no dumped one has `losEyes`).
/// port: TriggerLadder.InterestedInObject
#[crate::probe::hit]
fn interested(world: &World, kind: Kind, e: Entity) -> bool {
    match kind {
        Kind::Movement { .. } => true,
        Kind::Ladder => world.get::<Player>(e).is_some(),
        Kind::Mount => world.get::<Player>(e).is_some() && !crate::npc::is(world, e),
        Kind::HurtEx { .. } => {
            let combat = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("BaseCombatEntity"));
            combat && !crate::npc::is(world, e)
        }
    }
}

/// port: TriggerLadder.InterestedInObjectEnterOnly
#[crate::probe::hit]
pub fn ladder_interested_enter_only(world: &World, e: Entity) -> bool {
    !crate::combat::wounded::is_wounded(world, e)
}

/// Each record's kind and the entities in its colliders now, in net id order.
fn occupants(world: &World, host: Entity) -> Vec<(Kind, Vec<Entity>)> {
    let phys = world.resource::<Physics>().clone();
    records(world, host)
        .into_iter()
        .map(|r| {
            let k = kind(r);
            if !on(world, host, r) {
                return (k, Vec::new());
            }
            let mut refs = Vec::new();
            for v in volumes(world, host, r) {
                phys.world.trigger_overlap(&v, &QueryFilter::mask(r.interest_layers), &mut refs);
            }
            let mut owners: Vec<u64> = refs.into_iter().filter_map(|c| phys.world.describe(c).map(|(_, o)| o)).collect();
            owners.sort_unstable();
            owners.dedup();
            let index = &world.resource::<NetIndex>().0;
            let found = owners.iter().filter_map(|o| index.get(&NetId(*o)).copied());
            let alive = |&e: &Entity| world.get::<Player>(e).is_none() || super::hurt_volume::collider_on(world, e);
            (k, found.filter(|&e| e != host && alive(&e) && interested(world, k, e)).collect())
        })
        .collect()
}

fn take(world: &mut World, host: Entity) -> Vec<Slot> {
    world.get_mut::<HurtState>(host).map(|mut s| std::mem::take(&mut s.1)).unwrap_or_default()
}

/// Puts the slots back; a host never occupied gets no `HurtState`.
fn put(world: &mut World, host: Entity, slots: Vec<Slot>) {
    if let Some(mut s) = world.get_mut::<HurtState>(host) {
        s.1 = slots;
    } else if !slots.iter().all(Slot::idle) && world.get_entity(host).is_ok() {
        world.entity_mut(host).insert(HurtState(Vec::new(), slots));
    }
}

/// port: TriggerBase.OnTriggerEnter
/// port: TriggerBase.OnTriggerExit
/// For HurtEx and Movement, at each physics step (after `hurt::frame`, which decides the step).
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    if !super::hurt::physics_stepped(world) {
        return;
    }
    let now = crate::determinism::start::time(world);
    for host in hosts_due(world) {
        let inside = occupants(world, host);
        let mut slots = take(world, host);
        for (i, (k, now_inside)) in inside.into_iter().enumerate() {
            if slots.len() <= i {
                slots.push(Slot::new(k));
            }
            let st = &mut slots[i];
            let ladder = k == Kind::Ladder;
            let gone: Vec<Entity> = st.contents.iter().map(|(p, _)| p).filter(|p| !now_inside.contains(p)).collect();
            for p in gone {
                st.leave(p, now);
                if ladder {
                    player_triggers::leave_trigger(world, p, true);
                }
            }
            for p in now_inside {
                if !st.contents.contains(p) && (!ladder || ladder_interested_enter_only(world, p)) {
                    st.enter(p, now, crate::entity::bounds::position(world, p).unwrap_or_default());
                    if ladder {
                        player_triggers::enter_trigger(world, p, true);
                    }
                }
            }
        }
        put(world, host, slots);
    }
}

/// `hurt::remove_from_triggers`'s half for these records (that fn carries the port tag).
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    let now = crate::determinism::start::time(world);
    let Some(mut q) = world.try_query::<&mut HurtState>() else { return };
    let mut ladders = 0;
    for mut s in q.iter_mut(world) {
        for st in s.1.iter_mut().filter(|st| st.contents.contains(player)) {
            st.leave(player, now);
            ladders += usize::from(st.kind == Kind::Ladder);
        }
    }
    for _ in 0..ladders {
        player_triggers::leave_trigger(world, player, true);
    }
}

/// The strongest drag of the TriggerMovements holding `e` (`state_port::get_movement_modify`).
pub fn movement_drag(world: &World, e: Entity) -> f32 {
    let Some(mut q) = world.try_query::<&HurtState>() else { return 0.0 };
    let drags = q.iter(world).flat_map(|s| s.1.iter()).filter_map(|st| match st.kind {
        Kind::Movement { drag } if st.contents.contains(e) => Some(drag),
        _ => None,
    });
    drags.fold(0.0, f32::max)
}

pub(super) fn slot_mut(world: &mut World, host: Entity, i: usize) -> Option<Mut<'_, Slot>> {
    world.get_mut::<HurtState>(host).and_then(|s| s.filter_map_unchanged(|s| s.1.get_mut(i)))
}
