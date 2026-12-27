//! Water in the world: which liquid a point holds (`WaterResource`) and drinking from it
//! (`BasePlayer.SV_Drink`). The water surface is the ocean at rest (TODO: waves and the map's
//! water layer, as `metabolism::environment`); no `WaterBody` is radioactive here (TODO: the
//! Water-layer colliders `FindWaterBodyAtPos` traces).

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_physics::Vec3 as PVec3;

use crate::entity::Transform;
use crate::entity::rpc_server::RpcError;
use crate::item_mod::{LastConsume, can_consume, consume_loose};
use crate::truth::ItemDefinitions;

/// `TerrainTopology` River | Riverside | Lake | Lakeside: `WaterResource.IsFreshWater`'s mask.
pub const FRESH_TOPOLOGY: i32 = 245_760;
const OCEAN_LEVEL: f32 = 0.0;

/// port: WaterResource.SV_GetAtPoint — fresh water on river/lake topology, else salt water.
#[crate::probe::hit]
pub fn type_at(world: &World, pos: PVec3) -> Option<i32> {
    let name = if is_fresh_water(world, pos) { "water" } else { "water.salt" };
    world.resource::<ItemDefinitions>().by_name(name).map(|d| d.itemid)
}

/// port: WaterResource.IsFreshWater
#[crate::probe::hit]
pub fn is_fresh_water(world: &World, pos: PVec3) -> bool {
    world
        .get_resource::<crate::populate::Spawner>()
        .map(|s| s.layers())
        .is_some_and(|l| l.topology.topology(l.normalize(pos.x), l.normalize(pos.z)) & FRESH_TOPOLOGY != 0)
}

/// port: WaterResource.Merge — radioactive wins, then salt; else the first.
#[crate::probe::hit]
pub fn merge(world: &World, first: i32, second: i32) -> i32 {
    if first == second {
        return first;
    }
    let defs = world.resource::<ItemDefinitions>();
    let id = |n: &str| defs.by_name(n).map(|d| d.itemid);
    for n in ["water.radioactive", "water.salt"] {
        if id(n).is_some_and(|i| i == first || i == second) {
            return id(n).unwrap_or(first);
        }
    }
    first
}

/// port: WaterLevel.Test(Vector3,bool,bool,BaseEntity) — under the surface, at most 1 m under the terrain.
#[crate::probe::hit]
pub fn test(world: &World, pos: PVec3) -> bool {
    let terrain = world
        .get_resource::<crate::world::WorldInfo>()
        .map_or(0.0, |w| w.height.height(pos.x, pos.z));
    pos.y <= OCEAN_LEVEL && pos.y >= terrain - 1.0
}

/// port: LiquidContainer.SVDrink (guard `MaxDistance(3)`) — the first item of its inventory the
/// player can consume (`ItemModConsume.DoAction`, used up in place).
#[crate::probe::hit]
pub fn sv_drink_container(world: &mut World, player: Entity, target: Entity) {
    if !can_consume(world, player) || crate::plugins::combat_hooks::player_drink(world, player, target) {
        return;
    }
    let items: Vec<crate::item::Item> =
        world.get::<crate::loot::LootInventory>(target).map(|c| c.0.items.clone()).unwrap_or_default();
    for item in items {
        let def = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.consume.clone());
        let Some(def) = def.filter(|_| can_consume(world, player)) else {
            continue;
        };
        let used = crate::math::cast::f32_i32(crate::item_mod::consume_from(world, player, &item, &def).unwrap_or(0.0));
        if let Some(mut inv) = world.get_mut::<crate::loot::LootInventory>(target)
            && let Some(k) = inv.0.find(item.uid)
        {
            inv.0.items[k].amount -= used;
            if inv.0.items[k].amount <= 0 {
                inv.0.items.remove(k);
            }
            inv.0.dirty = true;
        }
        return;
    }
}

fn can_drink_mounted(world: &World, player: Entity) -> bool {
    let Some(m) = world.get::<crate::vehicle::Mounted>(player) else {
        return true;
    };
    crate::deployable::ctx::prefab(world, m.seat)
        .and_then(|p| p.fields.vehicle.as_ref().map(|v| v.can_drink_while_mounted))
        .unwrap_or(true)
}

/// port: BasePlayer.SV_Drink — the water at the point drunk as a fresh item of
/// `ItemModConsumable.amountToConsume` (taking a uid), then removed. A short read throws. The
/// mount tested is the target's (`this`), the rest the sender's.
#[crate::probe::hit]
pub fn sv_drink(world: &mut World, player: Entity, target: Entity, args: &[u8]) -> Result<(), RpcError> {
    let v = NetReader::new(args).vector3().map_err(|_| RpcError::InHandler("SV_Drink"))?;
    let pos = rsf_physics::v3(v.x, v.y, v.z);
    let at: PVec3 = world.get::<Transform>(player).map_or(PVec3::ZERO, |t| t.position.into());
    let d = pos - at;
    let near = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt() <= 5.0;
    if !pos.is_finite() || !can_consume(world, player) || !near || !test(world, pos) || !can_drink_mounted(world, target) {
        tracing::debug!(target: "rsf_server::validate", "SV_Drink refused at {pos:?} (player at {at:?})");
        return Ok(());
    }
    let Some(def) = type_at(world, pos).and_then(|id| world.resource::<ItemDefinitions>().get(id).cloned()) else {
        return Ok(());
    };
    let Some(consume) = def.consume.as_deref() else {
        return Ok(());
    };
    let Some(item) = crate::gather::give::create(world, def.itemid, consume.amount_to_consume) else {
        return Ok(());
    };
    if can_consume(world, player) {
        consume_loose(world, player, &item, consume);
    }
    let now = world.resource::<crate::sim::SimTime>().seconds();
    world.entity_mut(player).insert(LastConsume(now));
    Ok(())
}
