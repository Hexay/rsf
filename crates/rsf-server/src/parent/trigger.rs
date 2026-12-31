//! port: TriggerParent (+ Enclosed, DelayedExit) for players: the physics step's enter/leave,
//! `ShouldParent`, and `RunOnTick`'s per-frame re-check of the contents. The occupancy lives on
//! the content ([`super::contacts`]), not on the host.

use bevy_ecs::prelude::*;

use super::checks::{associated, is_clipping, overlaps, should_parent};
use super::contacts::{self, get_mut as contacts_mut, touched};
use crate::entity::kill::is_dying;
use crate::entity::net_cached::{net_cached, with_query};
use crate::entity::player::{Player, flags, life};
use crate::entity::Networkable;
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
    /// When it joined `BaseEntity.triggers`; an enter that ends a waiting leave joins anew.
    pub entered: f32,
    /// `LastTriggerWorldPos`, see [`super::moved`].
    pub(super) last_pos: rsf_physics::Vec3,
}

/// The parenting triggers a content is in. A component on corpses and dropped containers only ([`super::contacts`]).
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct Contacts {
    pub inside: Vec<Contact>,
    pub(super) old_local: super::moved::OldLocal,
}

/// The host prefab's own, or a `PlayerBoat`'s blocks' ([`super::boat_triggers`]).
pub(crate) fn triggers(world: &World, host: Entity) -> &[ParentTrigger] {
    let Some(p) = world.get::<Networkable>(host).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { return &[] };
    if p.is("PlayerBoat") {
        return world.get::<crate::vehicle::Vehicle>(host).map_or(&[], |v| &v.block_triggers);
    }
    &p.components.parent_triggers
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
                .filter(|(_, n)| *hosting.entry(n.prefab_id).or_insert_with(|| prefabs.get(n.prefab_id).is_some_and(|p| !p.components.parent_triggers.is_empty() || p.is("PlayerBoat"))))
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
    if crate::children::parent_of(world, host) == Some(player) || current(world, player) == Some(host) {
        return;
    }
    if is_player(world, player) {
        super::set_parent(world, player, Some(host));
    } else {
        crate::children::parenting::set_parent(world, player, Some(host), 0, true, true);
    }
}

fn is_player(world: &World, e: Entity) -> bool {
    world.get::<Player>(e).is_some()
}

/// `GetParentEntity()` of a content.
pub(super) fn current(world: &World, e: Entity) -> Option<Entity> {
    if is_player(world, e) { super::of(world, e).map(|p| p.entity) } else { crate::children::parent_of(world, e) }
}

/// port: TriggerParent.Unparent — another trigger the player is in that would take it
/// (`FindSuitableParent`), else `SetParent(null)` and the AntiHack pauses.
#[crate::probe::hit]
fn unparent(world: &mut World, player: Entity, host: Entity, t: Option<&ParentTrigger>) {
    // Gotcha: `ent.GetParentEntity() != Entity` with a killed host's null `Entity` lets an unparented content through
    let under = if is_dying(world, host) { None } else { Some(host) };
    if current(world, player) != under {
        return;
    }
    if let Some(c) = find_suitable_parent(world, player) {
        return parent(world, player, c.host);
    }
    if !is_player(world, player) {
        return crate::children::parenting::set_parent(world, player, None, 0, true, true);
    }
    super::unparent(world, player);
    if let Some((m, t)) = t.filter(|t| t.do_clipping_check).and_then(|t| Some((associated(world, host, t)?, t)))
        && is_clipping(world, player, Some(m), false, t.expensive_clipping)
    {
        super::clip_dismount(world, player, m);
    }
}

/// port: BaseEntity.FindSuitableParent — the first trigger the player is in that would take it, the current
/// parent's own other triggers included (the excavator's core → its arms), a waiting leave not (`LeaveTrigger` ran).
#[crate::probe::hit]
fn find_suitable_parent(world: &mut World, player: Entity) -> Option<Contact> {
    contacts::inside(world, player).into_iter().filter(|c| c.left.is_none()).find(|c| {
        !is_dying(world, c.host) && trigger(world, c.host, c.trigger).is_some_and(|t| should_parent(world, player, c.host, &t, true, false))
    })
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
    let last_pos = super::moved::last_trigger_pos(world, host, i);
    let entered = crate::determinism::start::time(world);
    let Some(mut c) = contacts_mut(world, player) else { return };
    match c.inside.iter_mut().find(|c| c.host == host && c.trigger == i) {
        Some(c) => (c.left, c.entered) = (None, entered),
        None => c.inside.push(Contact { host, trigger: i, left: None, entered, last_pos }),
    }
}

/// port: TriggerParent.OnEntityLeave (a sleeper stays parented when `parentSleepers`).
#[crate::probe::hit]
pub(super) fn leave(world: &mut World, player: Entity, host: Entity, i: usize) {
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
    let held = world.get::<Player>(player).is_none_or(|p| p.lifestate == life::ALIVE && !p.has(flags::SLEEPING));
    if !delayed || !held || is_player(world, player) && find_suitable_parent(world, player).is_some() {
        leave(world, player, host, i);
    }
}

/// port: BaseEntity.RemoveFromTriggers for the parenting triggers (a death's `DisablePlayerCollider`).
#[crate::probe::hit]
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    let Some(c) = contacts_mut(world, player) else { return };
    for k in c.inside.clone() {
        leave(world, player, k.host, k.trigger);
    }
}

/// The physics step's enters and leaves, before the frame's messages (`Update`); the hosts still stand where the step
/// before left them, as PhysX finds its pairs before it moves the bodies (accept-boats-v6 r1#98094, parenting-ship-r1).
pub fn step(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let now = crate::vehicle::hurt::stepped_at(world);
    let hosts = hosts(world);
    let mut found = if hosts.is_empty() { Vec::new() } else { overlaps(world, &hosts) };
    found.extend(contacts::body_overlaps(world, &hosts));
    for player in touched(world, &found) {
        let inside = contacts::inside(world, player);
        let holds = |host, i| inside.iter().any(|k| (k.host, k.trigger) == (host, i) && k.left.is_none());
        let stays = contacts::stays(world, player);
        for k in inside.iter().filter(|k| k.left.is_none() && !stays && !found.contains(&(player, k.host, k.trigger))) {
            on_exit(world, player, k.host, k.trigger, now);
        }
        for &(_, host, i) in found.iter().filter(|f| f.0 == player && !holds(f.1, f.2)) {
            on_enter(world, player, host, i);
        }
    }
}

/// Per frame (after the vehicles moved): parented players follow, then `RunOnTick` over every player's contents.
pub fn frame(world: &mut World) {
    super::follow(world);
    let now = world.resource::<SimTime>().seconds();
    for player in touched(world, &[]) {
        run_on_tick(world, player, now);
    }
}

/// port: TriggerParent.RunOnTick (`ShouldParent` → `Parent`, else `Unparent`) and
/// TriggerParentDelayedExit.TickLeaveContents for one player's contents.
#[crate::probe::hit]
fn run_on_tick(world: &mut World, player: Entity, now: f32) {
    let inside = contacts::inside(world, player);
    if inside.is_empty() {
        return;
    }
    let moved = super::moved::has_moved_in_ls(world, player);
    for k in inside {
        if world.get_entity(k.host).is_err() {
            leave(world, player, k.host, k.trigger);
            continue;
        }
        let Some(t) = trigger(world, k.host, k.trigger).filter(|t| t.kind != Kind::Exclusion) else { continue };
        let awake = super::moved::awake(world, player, &k, &t, moved);
        if !awake && k.left.is_none() {
            continue;
        }
        let should = should_parent(world, player, k.host, &t, false, true);
        if let Some(left) = k.left {
            let sleeping = world.get::<Player>(player).is_some_and(|p| p.has(flags::SLEEPING));
            // TODO(exact): TickLeaveContents also clip-tests under a trigger that doesn't itself (none does here)
            if sleeping || is_player(world, player) && find_suitable_parent(world, player).is_some() || !should || now - left > DELAYED_EXIT {
                leave(world, player, k.host, k.trigger);
                continue;
            }
        }
        if !awake {
            continue;
        }
        if should {
            parent(world, player, k.host);
        } else {
            unparent(world, player, k.host, Some(&t));
        }
    }
}

/// port: BaseEntity.ForceUpdateTriggers (`MovePosition`'s) for the parenting triggers: the ones
/// the player no longer overlaps leave, then the newly overlapped ones enter (a teleport onto a lift). A DelayedExit
/// already waiting is not in `triggers` any more (TriggerBase.cs:251): it waits on, or is entered again.
#[crate::probe::hit]
pub fn force_update(world: &mut World, player: Entity, enter: bool, exit: bool) {
    let Some(mut inside) = world.get::<Player>(player).map(|p| p.parent_triggers.inside.clone()) else { return };
    inside.retain(|k| k.left.is_none());
    let hosts = hosts(world);
    let found: Vec<(Entity, usize)> =
        if hosts.is_empty() { Vec::new() } else { overlaps(world, &hosts).into_iter().filter(|f| f.0 == player).map(|f| (f.1, f.2)).collect() };
    for k in inside.iter().filter(|_| exit) {
        if !found.contains(&(k.host, k.trigger)) {
            leave(world, player, k.host, k.trigger);
        }
    }
    for (host, i) in found.into_iter().filter(|_| enter) {
        if inside.iter().any(|k| (k.host, k.trigger) == (host, i)) {
            continue;
        }
        on_enter(world, player, host, i);
    }
}
