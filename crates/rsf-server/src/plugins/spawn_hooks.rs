//! Oxide hooks on deploying, farming and respawning (docs/server/PLUGINS-HOOKS.md). Slots
//! (dotnet/RsfHost/PlayerHooks.cs): OnPlayerRespawn's spawn point is `position` + yaw's f32 bits
//! in `ints[0]`; a replacement bag comes back as its net id in `value`.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::{call, call_full};
use super::view;
use crate::entity::respawn::SpawnPoint;

/// OnItemDeployed(deployer, parent, deployed) — Deployer.DoDeploy_Slot, the child spawned and
/// slotted, before UseItemAmount.
pub fn item_deployed(world: &mut World, deployer: Entity, parent: Entity, deployed: Entity) {
    if subscribed(Hook::OnItemDeployed) {
        let third = view::info(world, deployed);
        call(world, Hook::OnItemDeployed, deployer, Some(parent), Args { third, ..Args::default() });
    }
}

/// OnGrowableGather(growable, player, eat) — start of GrowableEntity.PickFruit: non-null skips it.
pub fn growable_gather(world: &mut World, growable: Entity, player: Entity, eat: bool) -> bool {
    subscribed(Hook::OnGrowableGather)
        && call(world, Hook::OnGrowableGather, growable, Some(player), Args { ints: [i32::from(eat), 0, 0], ..Args::default() })
}

/// OnPlayerRespawn(player, spawnPoint) — BasePlayer.Respawn before RespawnAt: a returned
/// SpawnPoint replaces `point`.
pub fn player_respawn(world: &mut World, player: Entity, point: &mut SpawnPoint) {
    if !subscribed(Hook::OnPlayerRespawn) {
        return;
    }
    let args = Args { position: [point.pos.x, point.pos.y, point.pos.z], ints: [point.yaw.to_bits() as i32, 0, 0], ..Args::default() };
    if let Some(out) = call_full(world, Hook::OnPlayerRespawn, player, None, args).filter(|o| o.handled) {
        let [x, y, z] = out.position;
        *point = SpawnPoint { pos: crate::math::Vec3::new(x, y, z), yaw: f32::from_bits(out.ints[0] as u32) };
    }
}

/// OnPlayerRespawn(player, bag) — SleepingBag.SpawnPlayer, the bag found: a returned bag
/// replaces it (its net id; `None` when it is not one).
pub fn bag_respawn(world: &mut World, player: Entity, bag: Entity) -> Option<u64> {
    if !subscribed(Hook::OnPlayerRespawn) {
        return None;
    }
    call_full(world, Hook::OnPlayerRespawn, player, Some(bag), Args::default()).filter(|o| o.handled && o.id != 0).map(|o| o.id)
}
