//! port: TriggerParent (+ Enclosed, DelayedExit) for players: the physics step's enter/leave,
//! `ShouldParent`, and `RunOnTick`'s per-frame re-check of the contents. The occupancy lives on
//! the player (`Player::parent_triggers`), not on the host: no component or resource is added.

use bevy_ecs::prelude::*;
use rsf_physics::layers::{layer, mask::SERVER_PLAYERS};
use rsf_physics::{Obb, QueryFilter, Vec3 as PVec3, Volume};

use crate::entity::net_cached::{net_cached, with_query};
use crate::entity::player::{Player, flags, life};
use crate::entity::{Networkable, Transform};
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

fn triggers(world: &World, host: Entity) -> &[ParentTrigger] {
    world
        .get::<Networkable>(host)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map_or(&[], |p| &p.components.parent_triggers[..])
}

fn trigger(world: &World, host: Entity, i: usize) -> Option<ParentTrigger> {
    triggers(world, host).get(i).cloned()
}

/// The entities whose prefab carries a `TriggerParent`, by net id.
fn hosts(world: &mut World) -> std::sync::Arc<Vec<(u64, Entity)>> {
    net_cached(world, (), |world| {
        let mut v: Vec<(u64, Entity)> = world
            .query::<(Entity, &Networkable)>()
            .iter(world)
            .filter(|(_, n)| world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|p| !p.components.parent_triggers.is_empty()))
            .map(|(e, n)| (n.id.0, e))
            .collect();
        v.sort_unstable();
        v
    })
}

/// The trigger's box in world space, `padding` added to its size (`Bounds.Expand`).
fn obb(world: &World, host: Entity, t: &ParentTrigger, padding: f32) -> Obb {
    let (pos, rot) = super::frame(world, host);
    let half = (t.size + PVec3::ONE * padding) * 0.5;
    Obb { center: pos + rot.rotate(t.center), rotation: rot.mul_native(t.rotation), half }
}

/// port: TriggerParentEnclosed.IsInside — `OBB.Contains` of the player's trigger point
/// (`TriggerPoint`: position + `NoClipOffset`) or pivot.
fn is_inside(world: &World, player: Entity, host: Entity, t: &ParentTrigger) -> bool {
    let Some(pos) = world.get::<Transform>(player).map(|tf| PVec3::from(tf.position)) else { return false };
    let at = if t.pivot_point { pos } else { pos + rsf_antihack::noclip::noclip_offset() };
    let b = obb(world, host, t, t.padding);
    let d = b.rotation.rotate_inv(at - b.center);
    d.x.abs() <= b.half.x && d.y.abs() <= b.half.y && d.z.abs() <= b.half.z
}

/// port: TriggerParent.ShouldParent for a player. Not ported: `TriggerParentExclusion`, swimming,
/// the clipping and object-under-feet checks, the mounted player's dismount-position test.
fn should_parent(world: &World, player: Entity, host: Entity, t: &ParentTrigger, bypass_other: bool) -> bool {
    let Some(p) = world.get::<Player>(player) else { return false };
    let mounted = world.get::<crate::vehicle::Mounted>(player).is_some();
    if !bypass_other && !t.override_other_triggers && (mounted || p.parent.is_some_and(|par| par.entity != host)) {
        return false;
    }
    if (!t.parent_mounted_players && mounted) || (!t.parent_sleepers && p.has(flags::SLEEPING)) {
        return false;
    }
    if t.parent_sleepers && p.has(flags::SERVER_FALL) && !p.has(flags::RECEIVING_SNAPSHOT) {
        return false;
    }
    !t.enclosed() || is_inside(world, player, host, t)
}

/// port: TriggerParent.Parent
fn parent(world: &mut World, player: Entity, host: Entity) {
    if super::of(world, player).map(|p| p.entity) != Some(host) {
        super::set_parent(world, player, Some(host));
    }
}

/// port: TriggerParent.Unparent — another trigger the player is in that would take it
/// (`FindSuitableParent`), else `SetParent(null)` and the AntiHack pauses.
fn unparent(world: &mut World, player: Entity, host: Entity) {
    if super::of(world, player).map(|p| p.entity) != Some(host) {
        return;
    }
    let others = world.get::<Player>(player).map(|p| p.parent_triggers.inside.clone()).unwrap_or_default();
    let other = others.iter().find(|c| {
        c.host != host && trigger(world, c.host, c.trigger).is_some_and(|t| should_parent(world, player, c.host, &t, true))
    });
    match other {
        Some(c) => super::set_parent(world, player, Some(c.host)),
        None => super::unparent(world, player),
    }
}

fn contacts_mut(world: &mut World, player: Entity) -> Option<Mut<'_, Contacts>> {
    world.get_mut::<Player>(player).map(|p| p.map_unchanged(|p| &mut p.parent_triggers))
}

/// port: TriggerParent.OnEntityEnter (DelayedExit: a waiting leave is cancelled).
fn on_enter(world: &mut World, player: Entity, host: Entity, i: usize) {
    let Some(t) = trigger(world, host, i) else { return };
    if should_parent(world, player, host, &t, false) {
        parent(world, player, host);
    }
    let Some(mut c) = contacts_mut(world, player) else { return };
    match c.inside.iter_mut().find(|c| c.host == host && c.trigger == i) {
        Some(c) => c.left = None,
        None => c.inside.push(Contact { host, trigger: i, left: None }),
    }
}

/// port: TriggerParent.OnEntityLeave (a sleeper stays parented when `parentSleepers`).
fn leave(world: &mut World, player: Entity, host: Entity, i: usize) {
    if let Some(mut c) = contacts_mut(world, player) {
        c.inside.retain(|c| !(c.host == host && c.trigger == i));
    }
    let sleeping = world.get::<Player>(player).is_some_and(|p| p.has(flags::SLEEPING));
    if !(trigger(world, host, i).is_some_and(|t| t.parent_sleepers) && sleeping) {
        unparent(world, player, host);
    }
}

/// `PlayerCanReparent`: another trigger would take the player.
fn can_reparent(world: &World, player: Entity, host: Entity) -> bool {
    let Some(p) = world.get::<Player>(player) else { return false };
    p.parent_triggers.inside.iter().any(|c| {
        c.host != host && trigger(world, c.host, c.trigger).is_some_and(|t| should_parent(world, player, c.host, &t, true))
    })
}

/// The physics exit: DelayedExit holds an awake, alive player that no other trigger takes.
fn on_exit(world: &mut World, player: Entity, host: Entity, i: usize, now: f32) {
    let delayed = trigger(world, host, i).is_some_and(|t| t.kind == Kind::DelayedExit);
    let held = world.get::<Player>(player).is_some_and(|p| p.lifestate == life::ALIVE && !p.has(flags::SLEEPING));
    if delayed && held && !can_reparent(world, player, host) {
        if let Some(mut c) = contacts_mut(world, player)
            && let Some(c) = c.inside.iter_mut().find(|c| c.host == host && c.trigger == i)
        {
            c.left.get_or_insert(now);
        }
        return;
    }
    leave(world, player, host, i);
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
            phys.world.overlap(&Volume::Box(obb(world, host, t, 0.0)), &QueryFilter::mask(SERVER_PLAYERS), &mut refs);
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
    let step = crate::vehicle::hurt::physics_step_due(world);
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
fn run_on_tick(world: &mut World, player: Entity, now: f32) {
    let Some(inside) = world.get::<Player>(player).map(|p| p.parent_triggers.inside.clone()) else { return };
    for k in inside {
        if world.get_entity(k.host).is_err() {
            leave(world, player, k.host, k.trigger);
            continue;
        }
        let Some(t) = trigger(world, k.host, k.trigger) else { continue };
        let should = should_parent(world, player, k.host, &t, false);
        if let Some(left) = k.left {
            let sleeping = world.get::<Player>(player).is_some_and(|p| p.has(flags::SLEEPING));
            if sleeping || can_reparent(world, player, k.host) || !should || now - left > DELAYED_EXIT {
                leave(world, player, k.host, k.trigger);
                continue;
            }
        }
        if should {
            parent(world, player, k.host);
        } else {
            unparent(world, player, k.host);
        }
    }
}

/// `ForceUpdateTriggers` after a teleport: the triggers the player no longer overlaps leave now.
pub fn force_update(world: &mut World, player: Entity) {
    let Some(inside) = world.get::<Player>(player).map(|p| p.parent_triggers.inside.clone()) else { return };
    if inside.is_empty() {
        return;
    }
    let hosts: Vec<(u64, Entity)> = inside.iter().map(|k| (0, k.host)).collect();
    let found = overlaps(world, &hosts);
    for k in inside {
        if !found.contains(&(player, k.host, k.trigger)) {
            if let Some(mut c) = contacts_mut(world, player) {
                c.seen.retain(|s| *s != (k.host, k.trigger));
            }
            leave(world, player, k.host, k.trigger);
        }
    }
}
