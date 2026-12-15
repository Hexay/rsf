//! The engine side of rsf-io's `purifier`: `SpawnStorageEnt`'s link to the storage child (spawned
//! from children.json, or restored), the campfire's `Cook` and `CheckCoolDown`.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::{IoState, node_id, with_io};
use crate::children::SpawnedBy;

fn is_purifier(world: &World, id: u64) -> bool {
    matches!(world.resource::<IoState>().io.nodes.get(&id).map(|n| &n.kind), Some(Kind::Liquid(x)) if x.purifier.is_some())
}

fn is_plain_liquid(world: &World, id: u64) -> bool {
    matches!(world.resource::<IoState>().io.nodes.get(&id).map(|n| &n.kind), Some(Kind::Liquid(x)) if x.purifier.is_none())
}

/// port: WaterPurifier.SpawnStorageEnt(bool) — `false`: a fresh liquid child of a purifier's spawn is
/// its `purifiedWaterStorage`.
#[crate::probe::hit]
pub fn link_spawned(world: &mut World, child: Entity, child_id: u64) {
    let Some(root) = world.get::<SpawnedBy>(child).map(|s| s.0) else { return };
    let Some(pid) = node_id(world, root).filter(|&p| is_purifier(world, p)) else { return };
    if is_plain_liquid(world, child_id) {
        with_io(world, |io| rsf_io::purifier::link_storage(io, pid, child_id));
    }
}

/// port: WaterPurifier.SpawnStorageEnt(bool) — `true`:
/// restored purifiers: a liquid child of its parent (campfire); a powered one's is
/// [`powered_spawn_storage_loaded`].
#[crate::probe::hit]
pub fn link_restored(world: &mut World) {
    let mut ents: Vec<(u64, Entity)> = world.resource::<IoState>().ents.iter().map(|(&id, &e)| (id, e)).collect();
    ents.sort_unstable_by_key(|x| x.0);
    let purifiers: Vec<(u64, Entity)> = ents.iter().copied().filter(|(id, _)| is_purifier(world, *id)).collect();
    for (pid, pe) in purifiers {
        let powered = matches!(&world.resource::<IoState>().io.n(pid).kind, Kind::Liquid(x) if rsf_io::virt::powered_purifier(x));
        if powered {
            powered_spawn_storage_loaded(world, pe);
            continue;
        }
        let Some(owner) = crate::children::parent_of(world, pe) else { continue };
        let found = ents.iter().find(|&&(id, e)| id != pid && is_plain_liquid(world, id) && crate::children::parent_of(world, e) == Some(owner));
        if let Some(&(sid, _)) = found {
            with_io(world, |io| rsf_io::purifier::link_storage(io, pid, sid));
        }
    }
}

/// port: PoweredWaterPurifier.SpawnStorageEnt (true) — a liquid child of the purifier.
#[crate::probe::hit]
pub fn powered_spawn_storage_loaded(world: &mut World, e: Entity) {
    let Some(pid) = node_id(world, e) else { return };
    // vanilla's loop over `children` has no break: the last one wins
    let found = world
        .resource::<IoState>()
        .ents
        .iter()
        .filter(|&(&id, &c)| id != pid && is_plain_liquid(world, id) && crate::children::parent_of(world, c) == Some(e))
        .map(|(&id, _)| id)
        .max();
    if let Some(sid) = found {
        with_io(world, |io| rsf_io::purifier::link_storage(io, pid, sid));
    }
}

/// The oven's FireMod slot `e` gets `Cook(dt)` (a WaterPurifier; anything else ignores it).
pub fn cook(world: &mut World, e: Entity, dt: f32) {
    let Some(id) = node_id(world, e).filter(|&id| is_purifier(world, id)) else { return };
    with_io(world, |io| rsf_io::purifier::cook(io, id, dt));
}

/// `CheckCoolDown`: the parent oven's On.
pub fn check_cool_down(world: &mut World, e: Entity, id: u64) {
    let on = crate::children::parent_of(world, e).is_some_and(|p| crate::base::flags::has(world, p, crate::base::flags::ON));
    with_io(world, |io| rsf_io::purifier::check_cool_down(io, id, on));
}
