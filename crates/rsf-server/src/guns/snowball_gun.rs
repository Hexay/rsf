//! `SnowballGun`: a `BaseProjectile` loaded with one snowball, which fills the magazine with the gun's
//! own ammo (`OverrideProjectile`).

use bevy_ecs::prelude::*;

use super::load::try_reload;
use super::magazine::{Magazine, set_ammo_count, weapon_fields};
use crate::entity::held::owner_player;
use crate::entity::inventory;
use crate::entity::network::send_network_update_immediate;
use crate::truth::ItemDefinitions;

/// `SnowballInventoryItem` and `SnowballAmmoItem`, which a weapon rack loads for it.
pub const INVENTORY_ITEM: &str = "snowball";
pub const AMMO_ITEM: &str = "ammo.snowballgun";

pub fn is_snowball_gun(world: &World, w: Entity) -> bool {
    crate::deployable::ctx::prefab(world, w).is_some_and(|p| p.is("SnowballGun"))
}

fn override_projectile(world: &World, w: Entity) -> Option<i32> {
    let name = weapon_fields(world, w)?.override_projectile?;
    Some(world.resource::<ItemDefinitions>().by_name(&name)?.itemid)
}

/// port: BaseProjectile.get_PrimaryMagazineAmmo — the itemid, 0: none.
/// port: SnowballGun.get_PrimaryMagazineAmmo
#[crate::probe::hit]
pub fn primary_magazine_ammo(world: &World, w: Entity) -> i32 {
    override_projectile(world, w).unwrap_or_else(|| world.get::<Magazine>(w).map_or(0, |m| m.ammo_type))
}

/// port: BaseProjectile.get_CanRefundAmmo
/// port: SnowballGun.get_CanRefundAmmo
#[crate::probe::hit]
pub fn can_refund_ammo(world: &World, w: Entity) -> bool {
    !is_snowball_gun(world, w)
}

/// port: SnowballGun.TryReloadMagazine
#[crate::probe::hit]
pub fn try_reload_magazine(world: &mut World, player: Entity, w: Entity) -> bool {
    if !try_reload(world, player, w, 1, can_refund_ammo(world, w)) {
        return false;
    }
    let capacity = world.get::<Magazine>(w).map_or(0, |m| m.capacity);
    set_ammo_count(world, w, capacity);
    let ammo = override_projectile(world, w).unwrap_or(0);
    if let Some(mut m) = world.get_mut::<Magazine>(w) {
        m.ammo_type = ammo;
    }
    send_network_update_immediate(world, w);
    crate::item::removes::do_removes(world);
    if let Some(owner) = owner_player(world, w) {
        inventory::server_update(world, owner);
    }
    true
}
