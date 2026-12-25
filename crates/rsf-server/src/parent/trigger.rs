//! port: TriggerParent (+ Enclosed, DelayedExit) for players: the physics step's enter/leave,
//! `ShouldParent`, and `RunOnTick`'s per-frame re-check of the contents. The occupancy lives on
//! the player (`Player::parent_triggers`), not on the host: no component or resource is added.

use bevy_ecs::prelude::*;
use rsf_physics::layers::{layer, mask::SERVER_PLAYERS};
use rsf_physics::{ColliderRef, QueryFilter, Volume};

use super::checks::{associated, is_clipping, obb, shape, should_parent};
use crate::entity::net_cached::{net_cached, with_query};
use crate::entity::player::{Player, flags, life};
use crate::entity::Networkable;
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::truth::parent_triggers::{Kind, ParentTrigger};

/// `TriggerParentDelayedExit`'s grace after the physics exit.
const DELAYED_EXIT: f32 = 1.0;

/// One trigger's `entityContents` membership of a player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub host: Entity,
    pub trigger: usize,
    /// A DelayedExit trigger's physics exit, waiting (`entityContentsWaitingForLeave`).
    pub left: Option<f32>,
}

/// The parenting triggers a player is in, and the overlap the previous physics step saw.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contacts {
    pub inside: Vec<Contact>,
    seen: Vec<(Entity, usize)>,
}

pub(crate) fn triggers(world: &World, host: Entity) -> &[ParentTrigger] {
    world
        .get::<Networkable>(host)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map_or(&[], |p| &p.components.parent_triggers[..])
}

fn trigger(world: &World, host: Entity, i: usize) -> Option<ParentTrigger> {
    triggers(world, host).get(i).cloned()
}

/// Own `net_cached` slot (see its gotcha): `()` is `vehicle::mod.rs`' mountables slot.
#[derive(PartialEq)]
struct HostsKey;

/// The entities whose prefab carries a `TriggerParent`, by net id.
pub(crate) fn hosts(world: &mut World) -> std::sync::Arc<Vec<(u64, Entity)>> {
    net_cached(world, HostsKey, |world| {
        let mut v: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable), (), _>(world, |q, world| {
            let prefabs = world.resource::<Prefabs>();
            let mut hosting = rustc_hash::FxHashMap::<u32, bool>::default();
            q.iter(world)
                .filter(|(_, n)| *hosting.entry(n.prefab_id).or_insert_with(|| prefabs.get(n.prefab_id).is_some_and(|p| !p.components.parent_triggers.is_empty())))
                .map(|(e, n)| (n.id.0, e))
                .collect()
        });
        v.sort_unstable();
        v
    })
}

/// port: TriggerParent.Parent
#[crate::probe::hit]
fn parent(world: &mut World, player: Entity, host: Entity) {
    if super::of(world, player).map(|p| p.entity) != Some(host) {
        super::set_parent(world, player, Some(host));
    }
}

/// port: TriggerParent.Unparent — another trigger the player is in that would take it
/// (`FindSuitableParent`), else `SetParent(null)` and the AntiHack pauses.
#[crate::probe::hit]
fn unparent(world: &mut World, player: Entity, host: Entity, t: Option<&ParentTrigger>) {
    if super::of(world, player).map(|p| p.entity) != Some(host) {
        return;
    }
    if let Some(c) = find_suitable_parent(world, player) {
        return parent(world, player, c.host);
    }
    super::unparent(world, player);
    if let Some(m) = t.filter(|t| t.do_clipping_check).and_then(|t| associated(world, host, t))
        && is_clipping(world, player, Some(m), false)
    {
        super::clip_dismount(world, player, m);
    }
}

/// port: BaseEntity.FindSuitableParent — the first trigger the player is in that would take it, the current
/// parent's own other triggers included (the excavator's core → its arms), a waiting leave not (`LeaveTrigger` ran).
#[crate::probe::hit]
fn find_suitable_parent(world: &World, player: Entity) -> Option<Contact> {
    let p = world.get::<Player>(player)?;
    p.parent_triggers.inside.iter().filter(|c| c.left.is_none()).copied().find(|c| {
        trigger(world, c.host, c.trigger).is_some_and(|t| should_parent(world, player, c.host, &t, true, false))
    })
}

fn contacts_mut(world: &mut World, player: Entity) -> Option<Mut<'_, Contacts>> {
    world.get_mut::<Player>(player).map(|p| p.map_unchanged(|p| &mut p.parent_triggers))
}

/// port: TriggerParent.OnEntityEnter (DelayedExit: a waiting leave is cancelled).
#[crate::probe::hit]
fn on_enter(world: &mut World, player: Entity, host: Entity, i: usize) {
    let Some(t) = trigger(world, host, i) else { return };
    if t.kind == Kind::Exclusion {
        // TriggerParentExclusion.InterestedInObject
        // TODO(exact): vanilla drops this enter for good; here it is retried each step until off the ladder
        if t.ignore_if_on_ladder && crate::entity::standing::on_ladder(world, player) {
            return;
        }
    } else {
        if should_parent(world, player, host, &t, false, false) {
            parent(world, player, host);
        }
        crate::plugins::trigger_hooks::entity_enter(world, crate::plugins::trigger_hooks::TriggerKind::Parent, host, player);
    }
    let Some(mut c) = contacts_mut(world, player) else { return };
    match c.inside.iter_mut().find(|c| c.host == host && c.trigger == i) {
        Some(c) => c.left = None,
        None => c.inside.push(Contact { host, trigger: i, left: None }),
    }
}

/// port: TriggerParent.OnEntityLeave (a sleeper stays parented when `parentSleepers`).
#[crate::probe::hit]
fn leave(world: &mut World, player: Entity, host: Entity, i: usize) {
    let t = trigger(world, host, i);
    let exclusion = t.as_ref().is_some_and(|t| t.kind == Kind::Exclusion);
    if !exclusion {
        crate::plugins::trigger_hooks::entity_leave(world, crate::plugins::trigger_hooks::TriggerKind::Parent, host, player);
    }
    if let Some(mut c) = contacts_mut(world, player) {
        c.inside.retain(|c| !(c.host == host && c.trigger == i));
    }
    if exclusion {
        return;
    }
    let sleeping = world.get::<Player>(player).is_some_and(|p| p.has(flags::SLEEPING));
    if !(t.as_ref().is_some_and(|t| t.parent_sleepers) && sleeping) {
        unparent(world, player, host, t.as_ref());
    }
}

/// The physics exit: DelayedExit holds an awake, alive player that no other trigger takes (`PlayerCanReparent`).
fn on_exit(world: &mut World, player: Entity, host: Entity, i: usize, now: f32) {
    if let Some(mut c) = contacts_mut(world, player)
        && let Some(c) = c.inside.iter_mut().find(|c| c.host == host && c.trigger == i)
    {
        c.left = Some(now);
    }
    let delayed = trigger(world, host, i).is_some_and(|t| t.kind == Kind::DelayedExit);
    let held = world.get::<Player>(player).is_some_and(|p| p.lifestate == life::ALIVE && !p.has(flags::SLEEPING));
    if !delayed || !held || find_suitable_parent(world, player).is_some() {
        leave(world, player, host, i);
    }
}

/// port: BaseEntity.RemoveFromTriggers for the parenting triggers (a death's `DisablePlayerCollider`).
#[crate::probe::hit]
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    let Some(mut c) = contacts_mut(world, player) else { return };
    c.seen.clear();
    for k in c.inside.clone() {
        leave(world, player, k.host, k.trigger);
    }
}

/// The players whose server colliders overlap a trigger interested in the player layer.
fn overlaps(world: &World, hosts: &[(u64, Entity)]) -> Vec<(Entity, Entity, usize)> {
    let phys = world.resource::<Physics>().clone();
    let mut out = Vec::new();
    for &(_, host) in hosts {
        for (i, t) in triggers(world, host).iter().enumerate() {
            if t.interest_layers & (1 << layer::PLAYER_SERVER) == 0 {
                continue;
            }
            let mut refs = Vec::new();
            phys.world.trigger_overlap(&Volume::Box(obb(world, host, t, 0.0)), &QueryFilter::mask(SERVER_PLAYERS), &mut refs);
            if t.mesh.is_some() && !refs.is_empty() {
                let hull = shape(world, &phys, host, t);
                refs.retain(|r| {
                    let ColliderRef::Dynamic(h) = *r else { return false };
                    hull.as_ref().zip(phys.world.dynamic(h)).is_some_and(|(hull, c)| hull.touches(&c.geom))
                });
            }
            for owner in refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)) {
                if let Some(&p) = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(owner)) {
                    out.push((p, host, i));
                }
            }
        }
    }
    out
}

/// Per frame (after the vehicles moved): parented players follow, the physics step's enter/leave
/// (the previous step's overlap, `hurt`'s gotcha), then `RunOnTick` over every player's contents.
pub fn frame(world: &mut World) {
    super::follow(world);
    let now = world.resource::<SimTime>().seconds();
    let hosts = hosts(world);
    let step = crate::vehicle::hurt::physics_stepped(world);
    let found = if step && !hosts.is_empty() { overlaps(world, &hosts) } else { Vec::new() };
    let players: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Player), (), _>(world, |q, world| {
        let mut v: Vec<(u64, Entity)> = q
            .iter(world)
            .filter(|(e, _, p)| !p.parent_triggers.inside.is_empty() || !p.parent_triggers.seen.is_empty() || found.iter().any(|f| f.0 == *e))
            .map(|(e, n, _)| (n.id.0, e))
            .collect();
        v.sort_unstable();
        v
    });
    for (_, player) in players {
        if step {
            let now_seen: Vec<(Entity, usize)> = found.iter().filter(|f| f.0 == player).map(|f| (f.1, f.2)).collect();
            let Some(mut c) = contacts_mut(world, player) else { continue };
            let seen = std::mem::replace(&mut c.seen, now_seen);
            let gone: Vec<Contact> = c.inside.iter().filter(|k| k.left.is_none() && !seen.contains(&(k.host, k.trigger))).copied().collect();
            let came: Vec<(Entity, usize)> = seen.iter().filter(|s| !c.inside.iter().any(|k| (k.host, k.trigger) == **s && k.left.is_none())).copied().collect();
            for k in gone {
                on_exit(world, player, k.host, k.trigger, now);
            }
            for (host, i) in came {
                on_enter(world, player, host, i);
            }
        }
        run_on_tick(world, player, now);
    }
}

/// port: TriggerParent.RunOnTick (`ShouldParent` → `Parent`, else `Unparent`) and
/// TriggerParentDelayedExit.TickLeaveContents for one player's contents.
#[crate::probe::hit]
fn run_on_tick(world: &mut World, player: Entity, now: f32) {
    let Some(inside) = world.get::<Player>(player).map(|p| p.parent_triggers.inside.clone()) else { return };
    for k in inside {
        if world.get_entity(k.host).is_err() {
            leave(world, player, k.host, k.trigger);
            continue;
        }
        let Some(t) = trigger(world, k.host, k.trigger).filter(|t| t.kind != Kind::Exclusion) else { continue };
        let should = should_parent(world, player, k.host, &t, false, true);
        if let Some(left) = k.left {
            let sleeping = world.get::<Player>(player).is_some_and(|p| p.has(flags::SLEEPING));
            if sleeping || find_suitable_parent(world, player).is_some() || !should || now - left > DELAYED_EXIT {
                leave(world, player, k.host, k.trigger);
                continue;
            }
        }
        if should {
            parent(world, player, k.host);
        } else {
            unparent(world, player, k.host, Some(&t));
        }
    }
}

/// port: BaseEntity.ForceUpdateTriggers (`MovePosition`'s) for the parenting triggers: the ones
/// the player no longer overlaps leave, then the newly overlapped ones enter (a teleport onto a lift).
#[crate::probe::hit]
pub fn force_update(world: &mut World, player: Entity, enter: bool, exit: bool) {
    let Some(inside) = world.get::<Player>(player).map(|p| p.parent_triggers.inside.clone()) else { return };
    let hosts = hosts(world);
    let found: Vec<(Entity, usize)> =
        if hosts.is_empty() { Vec::new() } else { overlaps(world, &hosts).into_iter().filter(|f| f.0 == player).map(|f| (f.1, f.2)).collect() };
    for k in inside.iter().filter(|_| exit) {
        if !found.contains(&(k.host, k.trigger)) {
            if let Some(mut c) = contacts_mut(world, player) {
                c.seen.retain(|s| *s != (k.host, k.trigger));
            }
            leave(world, player, k.host, k.trigger);
        }
    }
    for (host, i) in found.into_iter().filter(|_| enter) {
        if inside.iter().any(|k| (k.host, k.trigger) == (host, i)) {
            continue;
        }
        if let Some(mut c) = contacts_mut(world, player)
            && !c.seen.contains(&(host, i))
        {
            c.seen.push((host, i));
        }
        on_enter(world, player, host, i);
    }
}
