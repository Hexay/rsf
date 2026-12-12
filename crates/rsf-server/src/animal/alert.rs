//! `NPCNetworking.FLAG_IS_ALERT` (`Reserved6`): the client's `NPCAnimController` damps
//! `prowlWeight` toward it. Brained animals set it as vanilla's `NPCNetworking.Tick` does; a
//! replay's puppets take it from vanilla's snapshots (`Step::alert`, docs/server/ANIMALS.md § Pins).
//! Which prefabs carry `NPCNetworking` is not in the truth dump: BasicAnimalFsm brains are taken to,
//! critters not.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, RESERVED6};
use crate::entity::groups::Groups;
use crate::entity::{Networkable, NetworkDirty};

/// `SetFlagLocal(Reserved6, on)`.
pub fn set_alert(world: &mut World, e: Entity, on: bool) {
    flags::ensure_store(world, e);
    flags::set_local(world, e, RESERVED6, on);
}

/// port: NPCNetworking.Tick
/// `alert` = its `Senses.FindTarget`. Only the alert trigger: the look direction / swim depth
/// change (`npcTargetState`, not serialized by ours) sends no update here.
#[crate::probe::hit]
pub fn tick(world: &mut World, e: Entity, alert: bool) {
    let group = world.get::<Networkable>(e).and_then(|n| n.group);
    let watched = group.is_some_and(|g| !world.resource::<Groups>().subscribers(g).is_empty());
    if watched && flags::has(world, e, RESERVED6) != alert {
        set_alert(world, e, alert);
        world.entity_mut(e).insert(NetworkDirty);
    }
}
