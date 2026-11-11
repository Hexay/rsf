//! A gun's state from a save (ours and vanilla's alike: `ballistaGun` is the same on disk and on
//! the network) and its first turn once everything has loaded.

use bevy_ecs::prelude::*;

use super::{Gun, Magazine, aim, commit, owner};
use crate::persist::load::SavedRecord;
use crate::truth::ItemDefinitions;

/// port: BallistaGun.Load (server, fromDisk) — the saved magazine (`Magazine.Load`: an unknown
/// ammo item is none), reload progress and aim.
#[crate::probe::hit]
pub(super) fn load(world: &World, e: Entity, gun: &mut Gun) {
    let Some(g) = world.get::<SavedRecord>(e).and_then(|r| r.0.ballista_gun.as_deref()) else { return };
    if let Some(m) = g.magazine.as_deref() {
        let known = world.resource::<ItemDefinitions>().get(m.ammo_type).is_some();
        gun.magazine = Magazine { capacity: m.capacity, contents: m.contents, ammo_type: if known { m.ammo_type } else { 0 } };
    }
    gun.reload_progress = g.reload_progress;
    gun.aim_dir = crate::math::Vec3::from_proto(&g.aim_dir).into();
}

/// port: BallistaGun.PostServerLoad — a gun free to turn snaps to its loaded aim.
#[crate::probe::hit]
pub fn post_load(world: &mut World, e: Entity) {
    if !owner::can_rotate(world, e) {
        return;
    }
    let Some(mut gun) = world.get::<Gun>(e).cloned() else { return };
    aim::rotate_ballista(world, e, &mut gun, 1000.0);
    commit(world, e, gun);
}
