//! A player saved on a seat, after a disk load.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, PROTECTED};
use crate::entity::{NetId, NetIndex};
use crate::vehicle::dismount::dismount_player;
use crate::vehicle::mount::{anchor_position, mount_player, mounted_on};
use crate::world::sav::SavFile;

/// Every loaded player's `PostServerLoad`, once the children have their colliders (the dismount point needs them).
/// TODO(exact): vanilla runs it among the other entities' `PostServerLoad`, all in file order.
pub fn post_server_load(world: &mut World, sav: &SavFile) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    for rec in sav.entities.iter().filter(|r| crate::parent::disk::is_player(r)) {
        let mounted = rec.base_player.as_deref().map_or(0, |b| b.mounted.0);
        let uid = rec.base_networkable.as_deref().map_or(0, |b| b.uid.0);
        let index = &world.resource::<NetIndex>().0;
        let (player, seat) = (index.get(&NetId(uid)).copied(), index.get(&NetId(mounted)).copied());
        if let (Some(player), Some(seat)) = (player, seat) {
            handle_mounted_on_load(world, player, seat);
        }
    }
}

/// port: BasePlayer.HandleMountedOnLoad
#[crate::probe::hit]
fn handle_mounted_on_load(world: &mut World, player: Entity, seat: Entity) {
    if !crate::deployable::ctx::is(world, seat, "BaseMountable") {
        return;
    }
    if mounted_on(world, seat).is_none() {
        let anchor = anchor_position(world, seat).into();
        mount_player(world, player, seat, anchor);
    }
    if mounted_on(world, seat) == Some(player) && !allow_sleeper_mounting(world, player, seat) {
        dismount_player(world, player, seat, None);
    }
}

/// port: BasePlayer.AllowSleeperMounting
#[crate::probe::hit]
fn allow_sleeper_mounting(world: &World, player: Entity, seat: Entity) -> bool {
    let info = crate::deployable::ctx::prefab(world, seat);
    info.and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|v| v.allow_sleeper_mounting)
        || crate::entity::player_flags::is_loading_after_transfer(world, player)
        || flags::has(world, player, PROTECTED)
}
