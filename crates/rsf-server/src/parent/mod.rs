//! Player parenting to moving entities (`TriggerParent`): see docs/server/PARENTING.md.
//! A parented player's `Transform` stays its world pose (every other system reads that); its
//! `transform.localPosition` is `Player::parent.local`, which the AntiHack tick path, snapshots
//! and `EntityPosition` use, and the world pose follows the parent every frame (`follow`).

pub mod antihack;
pub mod boat_triggers;
pub(crate) mod checks;
pub(crate) mod contacts;
pub(crate) mod contents;
pub mod disk;
pub(crate) mod host_gone;
mod moved;
pub mod rotation;
pub mod trigger;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use crate::entity::antihack::AntiHack;
use crate::entity::bounds::world_frame;
use crate::entity::network::send_network_update_immediate;
use crate::deployable::ctx;
use crate::entity::player::{Player, life, update_network_group};
use crate::entity::{Networkable, Transform, colliders};
use crate::sim::SimTime;

/// `BaseEntity.parentEntity` of a player and its `transform.localPosition` and `localRotation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parent {
    pub entity: Entity,
    /// The parent's net id (`parentEntity.uid`).
    pub uid: u64,
    pub local: PVec3,
    pub turn: Quat,
}

/// The parent's `localToWorldMatrix` as a pose (scale is not modelled).
pub fn frame(world: &World, parent: Entity) -> (PVec3, Quat) {
    world_frame(world, parent)
}

pub fn to_world(world: &World, parent: Entity, local: PVec3) -> PVec3 {
    let (p, q) = frame(world, parent);
    p + q.rotate(local)
}

pub fn to_local(world: &World, parent: Entity, pos: PVec3) -> PVec3 {
    let (p, q) = frame(world, parent);
    q.rotate_inv(pos - p)
}

pub fn of(world: &World, player: Entity) -> Option<Parent> {
    world.get::<Player>(player)?.parent
}

/// The players in `e.children`: the rider of a seat that parents it, and those standing on `e`.
/// TODO(exact): several sort by net id (`children::links::in_add_order`), not by when they came aboard.
pub fn passengers(world: &mut World, e: Entity) -> Vec<Entity> {
    let mut all: Vec<Entity> = crate::entity::net_cached::with_query::<(Entity, &Player), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, p)| p.parent.is_some_and(|p| p.entity == e)).map(|(c, _)| c).collect()
    });
    let rider = world.get::<crate::vehicle::mount::Rider>(e).map(|r| r.0);
    all.extend(rider.filter(|_| !crate::vehicle::mountable_port::should_reposition_per_frame(world, e)));
    all
}

/// `parentEntity.uid` (0 = none): what a tick's `parentID` must equal.
pub fn uid(world: &World, player: Entity) -> u64 {
    of(world, player).map_or(0, |p| p.uid)
}

/// The pose the network carries: `localPosition` and the parent's id while parented.
pub fn network_position(p: &Player, tf: &Transform) -> (crate::math::Vec3, Option<u64>) {
    match p.parent {
        Some(par) => (par.local.into(), Some(par.uid)),
        None => (tf.position, None),
    }
}

/// port: BaseEntity.SetParent(BaseEntity,bool,bool) (entity, worldPositionStays: true, sendImmediate: true) for a player,
/// with BasePlayer.OnParentChanging (`TransformState`: the tick path into the new parent's space).
/// The bone is 0 (`TriggerParent.Parent`).
#[crate::probe::hit]
pub fn set_parent(world: &mut World, player: Entity, new: Option<Entity>) {
    if change_parent(world, player, new) {
        crate::determinism::spawnlog::parented(world, player, new);
        update_network_group(world, player);
        send_network_update_immediate(world, player);
        crate::entity::held_children::send_children_network_update_immediate(world, player);
    }
}

/// The players parented to `parent` (any order).
pub fn riders_of(world: &mut World, parent: Entity) -> Vec<Entity> {
    crate::entity::net_cached::with_query::<(Entity, &Networkable, &Player), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, p)| p.parent.is_some_and(|p| p.entity == parent)).map(|(e, _, _)| e).collect()
    })
}

/// port: BasePlayer.OnParentRemoved, from the parent's `DoServerDestroy` — an NPC is killed; a player
/// `SetParent(null)`s while the parent's transform still maps the tick path back to world space.
#[crate::probe::hit]
pub fn on_parent_removed(world: &mut World, player: Entity) {
    if crate::npc::is(world, player) {
        crate::entity::kill::kill(world, player);
    } else {
        set_parent(world, player, None);
    }
}

/// A rider's `SetParent(seat)`: the trigger parent is dropped and the mount's own update carries
/// the change (riders are not parented to their seat here, `vehicle::Mounted`).
pub fn drop_for_mount(world: &mut World, player: Entity) {
    change_parent(world, player, None);
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.turned = None;
    }
}

/// The parent swap itself; false when nothing changed.
fn change_parent(world: &mut World, player: Entity, new: Option<Entity>) -> bool {
    let Some(old) = world.get::<Player>(player).map(|p| p.parent) else { return false };
    if old.map(|p| p.entity) == new || new == Some(player) {
        return false;
    }
    let Some(pos) = world.get::<Transform>(player).map(|t| PVec3::from(t.position)) else { return false };
    let rot = crate::entity::bounds::rotation_of(world, player);
    let next = new.map(|e| Parent {
        entity: e,
        uid: world.get::<Networkable>(e).map_or(0, |n| n.id.0),
        local: to_local(world, e, pos),
        turn: rotation::local_under(world, e, rot),
    });
    tracing::debug!(
        "SetParent player {:?}: {:?} -> {:?}",
        world.get::<Networkable>(player).map(|n| n.id.0),
        old.map(|p| p.uid),
        next.map(|p| p.uid)
    );
    transform_state(world, player, old.map(|p| p.entity), new);
    crate::entity::body_facing::transform_state(world, player, old.map(|p| p.entity), new);
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.parent = next;
        p.turned = Some(rot);
    }
    crate::children::links::relink(world, player, old.map(|p| p.entity), new);
    true
}

/// port: BasePlayer.TransformState — the pending tick path re-expressed from the old parent's
/// space (world when none) in the new one's.
#[crate::probe::hit]
fn transform_state(world: &mut World, player: Entity, old: Option<Entity>, new: Option<Entity>) {
    let Some(path) = world.get::<AntiHack>(player).map(|a| a.state.path.points().to_vec()) else { return };
    let moved: Vec<PVec3> = path
        .into_iter()
        .map(|p| old.map_or(p, |o| to_world(world, o, p)))
        .map(|p| new.map_or(p, |n| to_local(world, n, p)))
        .collect();
    if let Some(mut ah) = world.get_mut::<AntiHack>(player) {
        ah.state.path = rsf_antihack::path::TickPath::from_points(&moved);
    }
}

/// port: TriggerParent.Unparent's player part after `SetParent(null)`: `UpdateUnparentTime` and
/// 5 s pauses of the flyhack, speedhack and tick-distance checks, of the vehicle noclip when a
/// vehicle is in the way. Not ported: a sleeper's fall.
#[crate::probe::hit]
pub fn unparent(world: &mut World, player: Entity) {
    if of(world, player).is_some() {
        set_parent(world, player, None);
    } else {
        // a killed host's: `SetParent(null)` sends an unparented player too
        send_network_update_immediate(world, player);
        crate::entity::held_children::send_children_network_update_immediate(world, player);
    }
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut ah) = world.get_mut::<AntiHack>(player) {
        ah.state.player.unparent_time = now;
        ah.state.pause_flyhack(5.0);
        ah.state.pause_speedhack(5.0);
        ah.state.pause_tick_distance(5.0);
    }
    if let Some(at) = world.get::<Transform>(player).map(|t| t.position) {
        crate::vehicle::dismount::pause_vehicle_noclip_at(world, player, at);
    }
}

/// TriggerParent.Unparent's end for a player left clipping another entity: to `mountable`'s dismount
/// position, or dead without one.
fn clip_dismount(world: &mut World, player: Entity, mountable: Entity) {
    let Some(to) = crate::vehicle::dismount_pos::get_dismount_position(world, mountable, player) else {
        // TODO(exact): vanilla's KillPlayerDelayed is an Invoke(0), after the frame's other triggers
        if world.get::<Player>(player).is_some_and(|p| p.lifestate == life::ALIVE) {
            crate::combat::commands::suicide(world, player);
        }
        return;
    };
    crate::vehicle::mount::move_position(world, player, to.into());
    rotation::reset(world, player);
    send_network_update_immediate(world, player);
    ctx::rpc_player(world, player, player, "ForcePositionTo", ctx::Args::new().vec3([to.x, to.y, to.z]));
}

/// A validated move of a parented player: the new `localPosition`; returns its world position.
pub fn set_local(world: &mut World, player: Entity, local: PVec3) -> Option<PVec3> {
    let par = of(world, player)?;
    let pos = to_world(world, par.entity, local);
    world.get_mut::<Player>(player)?.parent = Some(Parent { local, ..par });
    Some(pos)
}

/// A player put at the world position `to`: `localPosition` under its parent; returns it as the tick path holds it.
pub fn moved_to(world: &mut World, player: Entity, to: PVec3) -> PVec3 {
    let Some(par) = of(world, player) else { return to };
    let local = to_local(world, par.entity, to);
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.parent = Some(Parent { local, ..par });
    }
    local
}

/// Per frame, after the parents moved: each parented player's world pose follows its parent
/// (Unity's transform hierarchy); a parent gone is `OnParentRemoved` → `SetParent(null)`.
pub fn follow(world: &mut World) {
    let mut parented: Vec<(u64, Entity, Parent)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Player), (), _>(world, |q, world| {
        q.iter(world).filter_map(|(e, n, p)| Some((n.id.0, e, p.parent?))).collect()
    });
    parented.sort_unstable_by_key(|p| p.0);
    for (_, e, par) in parented {
        if world.get::<Transform>(par.entity).is_none() {
            set_parent(world, e, None);
            continue;
        }
        let pos = to_world(world, par.entity, par.local);
        let Some(mut tf) = world.get_mut::<Transform>(e) else { continue };
        if PVec3::from(tf.position) != pos {
            tf.position = pos.into();
            colliders::move_colliders(world, e);
        }
    }
}
