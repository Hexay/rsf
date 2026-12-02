//! `TriggerHurtEx` and `TriggerMovement` on networked hosts (cacti, barricades, fires, …), on
//! [`super::hurt`]'s physics-step clock; each record's state is a [`Slot`] in the host's
//! `HurtState`. Same-step enters go in net id order, as `hurt_volume::occupants`'.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3, v3};

use super::hurt::HurtState;
use super::hurt_contents::Contents;
use super::hurt_ex_fields::{Damage, Kind, TYPES, hurt_ex, kind, on, reach, records, volumes};
use crate::combat::hit::HitInfo;
use crate::entity::net_cached::net_cached;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::physics::Physics;
use crate::truth::{Prefabs, StringPool};

/// `Invoke(ProcessQueues, 0.1f)`.
const PROCESS_DELAY: f32 = 0.1;
/// Beyond its colliders' reach, how far a player's origin can be from a host and still overlap.
const PLAYER_EXTENT: f32 = 2.5;

/// One record's `entityContents` and, for a HurtEx, its queues and invokes.
#[derive(Debug, Clone)]
pub struct Slot {
    kind: Kind,
    contents: Contents,
    add: Vec<Entity>,
    leave: Vec<Entity>,
    process_at: Option<f32>,
    next_tick: Option<f32>,
    /// `entityInfo`: occupant → `lastPosition`.
    info: Contents<Vec3>,
}

impl Slot {
    fn new(kind: Kind) -> Self {
        Self { kind, contents: Contents::default(), add: Vec::new(), leave: Vec::new(), process_at: None, next_tick: None, info: Contents::default() }
    }

    fn idle(&self) -> bool {
        self.contents.is_empty() && self.process_at.is_none() && self.info.is_empty()
    }

    /// In this `IHurtTrigger`'s contents (`BasePlayer.EligibleForWounding`).
    pub(super) fn hurts(&self, e: Entity) -> bool {
        matches!(self.kind, Kind::HurtEx { .. }) && self.contents.contains(e)
    }

    /// port: TriggerBase.OnEntityLeave
    /// port: TriggerHurtEx.OnEntityLeave
    /// port: TriggerHurtEx.OnEmpty
    #[crate::probe::hit]
    fn leave(&mut self, e: Entity, now: f32) {
        self.contents.retain(|p| p != e);
        if matches!(self.kind, Kind::HurtEx { .. }) {
            self.leave.push(e);
            self.process_at = Some(now + PROCESS_DELAY);
        }
        if self.contents.is_empty() {
            self.next_tick = None;
        }
    }

    /// port: TriggerBase.OnEntityEnter
    /// port: TriggerHurtEx.OnEntityEnter
    /// port: TriggerHurtEx.OnObjects
    #[crate::probe::hit]
    fn enter(&mut self, e: Entity, now: f32) {
        let first = self.contents.is_empty();
        self.contents.enter(e, now);
        if let Kind::HurtEx { repeat_rate } = self.kind {
            self.add.push(e);
            self.process_at = Some(now + PROCESS_DELAY);
            if first {
                self.next_tick = Some(now + repeat_rate);
            }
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
#[crate::probe::hit]
fn interested(world: &World, kind: Kind, e: Entity) -> bool {
    match kind {
        Kind::Movement { .. } => true,
        Kind::HurtEx { .. } => {
            let combat = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("BaseCombatEntity"));
            combat && !crate::npc::is(world, e)
        }
    }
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
            let gone: Vec<Entity> = st.contents.iter().map(|(p, _)| p).filter(|p| !now_inside.contains(p)).collect();
            for p in gone {
                st.leave(p, now);
            }
            for p in now_inside {
                if !st.contents.contains(p) {
                    st.enter(p, now);
                }
            }
        }
        put(world, host, slots);
    }
}

/// port: BasePlayer.RemovePlayerRigidbody's `RemoveFromTriggers` for HurtEx and Movement.
#[crate::probe::hit]
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    let now = crate::determinism::start::time(world);
    let Some(mut q) = world.try_query::<&mut HurtState>() else { return };
    for mut s in q.iter_mut(world) {
        for st in s.1.iter_mut().filter(|st| st.contents.contains(player)) {
            st.leave(player, now);
        }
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

fn slot_mut(world: &mut World, host: Entity, i: usize) -> Option<Mut<'_, Slot>> {
    world.get_mut::<HurtState>(host).and_then(|s| s.filter_map_unchanged(|s| s.1.get_mut(i)))
}

/// port: TriggerHurtEx.DoDamage
#[crate::probe::hit]
fn do_damage(world: &mut World, host: Entity, at: Vec3, e: Entity, d: &Damage, multiply: f32) {
    if !d.types.is_empty() && world.get::<Networkable>(e).is_some() {
        let point_end = crate::entity::bounds::position(world, e).unwrap_or_default();
        let mut info = HitInfo { initiator: Some(host), did_hit: true, point_start: at, point_end, ..Default::default() };
        info.damage_types.add(&d.types);
        info.damage_types.scale_all(multiply);
        if d.simple {
            crate::combat::hurt_call::hurt_info(world, e, &mut info);
        } else {
            crate::melee::on_attacked(world, e, &mut info);
        }
    }
    if let Some(fx) = &d.effect {
        let closest = world.resource::<StringPool>().get("closest");
        crate::combat::effects::run_on(world, fx, e, closest, at, v3(0.0, 1.0, 0.0), 0, 0);
    }
}

/// port: TriggerHurtEx.ProcessQueues
#[crate::probe::hit]
fn process_queues(world: &mut World, host: Entity, i: usize, f: &super::hurt_ex_fields::HurtEx) {
    let Some((add, leave)) = slot_mut(world, host, i).map(|mut s| (std::mem::take(&mut s.add), std::mem::take(&mut s.leave))) else { return };
    for e in add {
        if !crate::entity::is_valid(world, Some(e)) {
            continue;
        }
        if f.enabled {
            do_damage(world, host, f.at, e, &f.enter, 1.0);
        }
        let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
        if let Some(mut s) = slot_mut(world, host, i) {
            s.info.enter(e, pos);
        }
    }
    for e in leave {
        if !crate::entity::is_valid(world, Some(e)) {
            continue;
        }
        if f.enabled {
            do_damage(world, host, f.at, e, &f.leave, 1.0);
        }
        if let Some(mut s) = slot_mut(world, host, i) {
            s.info.retain(|p| p != e);
        }
    }
}

/// port: TriggerHurtEx.OnTick
#[crate::probe::hit]
fn on_tick(world: &mut World, host: Entity, i: usize, f: &super::hurt_ex_fields::HurtEx) {
    process_queues(world, host, i, f);
    // OnTick copies `entityInfo` in the dictionary's order.
    let Some(list) = slot_mut(world, host, i).map(|s| s.info.iter().collect::<Vec<_>>()) else { return };
    for (e, last) in list {
        if !crate::entity::is_valid(world, Some(e)) {
            continue;
        }
        let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
        let magnitude = crate::math::unity::magnitude(pos - last);
        if magnitude > 0.01 {
            if let Some(mut s) = slot_mut(world, host, i) {
                s.info.set(e, pos);
            }
            if f.enabled {
                do_damage(world, host, f.at, e, &f.on_move, magnitude);
            }
        }
        if f.enabled {
            do_damage(world, host, f.at, e, &f.timer, f.repeat_rate);
        }
    }
}

/// The HurtEx invokes due this frame: `ProcessQueues` (0.1 s after an enter or leave), then the
/// repeating `OnTick`. Runs after `hurt::ticks`; a replay step between vanilla's frames holds them.
pub fn ticks(world: &mut World) {
    if crate::clocks::grid::between_frames(world) {
        return;
    }
    let now = crate::determinism::start::time(world);
    let mut busy: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable, &HurtState)>()
        .iter(world)
        .filter(|(_, _, s)| s.1.iter().any(|x| x.process_at.is_some() || x.next_tick.is_some()))
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    busy.sort_unstable();
    for (_, host) in busy {
        let count = world.get::<HurtState>(host).map_or(0, |s| s.1.len());
        for i in 0..count {
            let Some((Kind::HurtEx { repeat_rate }, process, tick)) = slot_mut(world, host, i).map(|s| (s.kind, s.process_at, s.next_tick)) else { continue };
            let process_due = process.is_some_and(|t| t <= now);
            let tick_due = tick.is_some_and(|t| t <= now);
            if !process_due && !tick_due {
                continue;
            }
            let Some(rec) = records(world, host).get(i).copied() else { continue };
            let f = hurt_ex(world, host, rec);
            if process_due {
                if let Some(mut s) = slot_mut(world, host, i) {
                    s.process_at = None;
                }
                process_queues(world, host, i, &f);
            }
            if let Some(due) = tick.filter(|_| tick_due) {
                if let Some(mut s) = slot_mut(world, host, i) {
                    s.next_tick = Some(crate::entity::invoke_handler::reschedule(now, due, repeat_rate));
                }
                on_tick(world, host, i, &f);
            }
        }
    }
}
