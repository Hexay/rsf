//! The `npcs` section of `rsf.pins` (gather::pins): the recording's player-type NPCs, read off
//! vanilla's stream by tools/replay (`npcs.rs`). Times are on the pins' clock, as `animals`'.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::animal::pins::{Regroup, RpcPin, Step};
use crate::animal::puppet;
use crate::entity::groups::Groups;
use crate::entity::id_pins::pinned_entity;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIds, NetIndex, Networkable};

/// Before ours spawns the NPC `prefab` under `id` (None: the next one): a pin placed under that very id as that prefab
/// is the same NPC, so what the pin placed goes, its children too, sent to no one, and their ids are free again.
pub fn yield_to_own(world: &mut World, id: Option<NetId>, prefab: u32) {
    let id = id.unwrap_or_else(|| NetId(world.resource::<NetIds>().last() + 1));
    if puppet::late::withdraw(world, id, prefab) {
        return;
    }
    let Some(e) = pinned_entity(world, id.0).filter(|&e| super::is(world, e)) else { return };
    if world.get::<Networkable>(e).is_none_or(|n| n.prefab_id != prefab) || !puppet::is_puppet(world, id.0) {
        return;
    }
    let mut parts = vec![e];
    let mut i = 0;
    while let Some(&p) = parts.get(i) {
        parts.extend(super::children(world, p));
        i += 1;
    }
    for p in parts.into_iter().rev() {
        let Some(n) = world.get::<Networkable>(p).cloned() else { continue };
        let mut items = NetIds::default();
        if let Some(r) = world.get::<Restored>(p) {
            crate::persist::load::register_uids(&mut items, &r.0);
        }
        let mut ids = world.resource_mut::<NetIds>();
        ids.forget(n.id);
        items.registered().for_each(|i| ids.forget(NetId(i)));
        if let Some(g) = n.group {
            world.resource_mut::<Groups>().leave(g, n.id);
        }
        world.resource_mut::<NetIndex>().0.remove(&n.id);
        crate::entity::colliders::remove_colliders(world, p);
        world.despawn(p);
    }
}

/// Ours spawned the NPC `e` under a pin's id: the pin's recorded sends stop, an AI's only where ours' spawn sends them.
// TODO(exact): the rest of an AI's, whose moves ours doesn't make in a replay without live brains
pub fn own_spawned(world: &mut World, e: Entity) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let ai = ["HumanNPC", "ScarecrowNPC", "BasePet"].iter().any(|t| crate::deployable::ctx::is(world, e, t));
    if pinned_entity(world, id) != Some(e) {
        return;
    }
    if ai {
        puppet::drop_spawn_containers(world, id);
    } else {
        puppet::release(world, id);
    }
}

/// A later snapshot whose state changed (flags, model state, held entity …).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SnapPin {
    pub t: f64,
    /// Hex `ProtoBuf.Entity`.
    pub snapshot: String,
}

/// One NPC (or one of its children: `parent` set) as vanilla networked it: its first snapshot,
/// then its puppet track (`animal::puppet`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NpcPin {
    pub uid: u64,
    pub prefab: u32,
    /// The NPC a child (held entity) hangs off; 0 for an NPC.
    #[serde(default)]
    pub parent: u64,
    /// Hex `ProtoBuf.Entity`: what it spawns as.
    pub snapshot: String,
    /// Vanilla's spawn inside the window (the tap's `spawn` record), on its children too; None: it stood at the start.
    #[serde(default)]
    pub at: Option<f64>,
    #[serde(default)]
    pub start: Option<Step>,
    #[serde(default)]
    pub track: Vec<Step>,
    #[serde(default)]
    pub leaves: Vec<f64>,
    #[serde(default)]
    pub regroups: Vec<Regroup>,
    #[serde(default)]
    pub rpcs: Vec<RpcPin>,
    #[serde(default)]
    pub snaps: Vec<SnapPin>,
    /// A child's first vanilla send, when later than its parent's: limited till then.
    #[serde(default)]
    pub first: Option<f64>,
    /// That send's frame (`Time.time`).
    #[serde(default)]
    pub first_tt: Option<f32>,
    /// From each time on, whether its group slot is ahead of its parent's (`npc::AheadOfParent`).
    #[serde(default)]
    pub ahead: Vec<(f64, bool)>,
}

/// A grenade an NPC's AI threw (`ThrownWeapon.ServerThrow`): spawned at vanilla's pose with
/// vanilla's uid, flown along vanilla's track, set off at its explosion (`npc::throws`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ThrowPin {
    pub t: f64,
    pub uid: u64,
    pub prefab: u32,
    pub thrower: u64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// Its first snapshot's network group.
    #[serde(default)]
    pub group: u32,
    #[serde(default)]
    pub track: Vec<Step>,
    #[serde(default)]
    pub boom: Option<f64>,
}
