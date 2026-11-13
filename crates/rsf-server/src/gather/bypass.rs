//! The hotspot-bypass check the tree and ore minigames share.

use bevy_ecs::prelude::*;

use super::dispenser::Dispenser;
use crate::combat::hit::HitInfo;
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::truth::ItemDefinitions;

/// `info.Weapon.TryGetOwnerPlayer(out p) && ResourceGatherItemConfig.instance
/// .CanItemBypassHotspotGathering(resourceDispenser.gatherType, info.Weapon
/// .GetOwnerItemDefinition(p), out itemData)` — the bypassing tool's `hotspotGatherBonusScale`.
pub fn hotspot_bypass(world: &World, e: Entity, info: &HitInfo) -> Option<f32> {
    let t = world.get::<Dispenser>(e)?.gather_type;
    let weapon = info.weapon?;
    let player = owner_player(world, weapon)?;
    let uid = world.get::<Held>(weapon)?.item_uid;
    let itemid = world.get::<PlayerInventory>(player)?.containers.item(uid)?.itemid;
    world.resource::<ItemDefinitions>().hotspot_bypass.scale(t, itemid)
}
