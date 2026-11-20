//! `HitchTrough`'s water storage. A fresh trough's comes from the children system
//! (`children::spawn::spawn_for`); a loaded one without a `LiquidContainer` child makes it again.

use bevy_ecs::prelude::*;

use crate::deployable::ctx;
use crate::entity::Networkable;

/// port: HitchTrough.SpawnWaterStorage — `load`: a `LiquidContainer` child is the storage, none
/// spawns the template's (`SetParent` + `Spawn`).
#[crate::probe::hit]
pub fn spawn_water_storage(world: &mut World, e: Entity) {
    let kids = crate::children::children_of(world, e);
    if !kids.iter().any(|&c| ctx::is(world, c, "LiquidContainer")) {
        crate::children::spawn::spawn_class(world, e, "LiquidContainer");
    }
}

/// HitchTrough.PostServerLoad's `SpawnWaterStorage(load: true)` for every trough, in net id
/// order. TODO AttemptToHitch (hitching is not modelled).
pub fn post_server_load(world: &mut World) {
    let mut ts: Vec<(u64, Entity)> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    ts.retain(|&(_, e)| ctx::is(world, e, "HitchTrough"));
    ts.sort_unstable();
    for (_, e) in ts {
        spawn_water_storage(world, e);
    }
}
