//! `BaseSubmarine`'s torpedo launch (`rsf_vehicle::sub`'s fire decision asks it) from truth's
//! `torpedoFiringPoint` (a dump without it: the sub's origin and forward); a projectile prefab we
//! cannot create still counts as fired (the item is used), as vanilla's always is.

use bevy_ecs::prelude::*;

use crate::loot::LootInventory;

/// port: BaseMountable.TryFireProjectile(StorageContainer,AmmoTypes,…) — the storage's last
/// torpedo with an amount, its `ItemModProjectile` prefab fired, then `UseItem()`.
#[crate::probe::hit]
pub fn try_fire(world: &mut World, sub: Entity, driver: Option<Entity>, min_speed: f32) -> bool {
    let Some(info) = crate::vehicle::prefab(world, sub).cloned() else { return false };
    let Some(storage) = crate::vehicle::loot::child_storage(world, &info, sub, "torpedoStoragePrefab") else { return false };
    let Some(c) = world.get::<LootInventory>(storage) else { return false };
    let ammo = c.0.items.iter().rev().filter(|i| i.amount > 0).find_map(|i| Some((i.uid, crate::guns::magazine::ammo_def(world, i.itemid)?)));
    let Some((uid, def)) = ammo else { return false };
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(&def.projectile_object) else { return false };
    let (root, q) = crate::entity::bounds::world_frame(world, sub);
    let (pos, dir) = match info.components.torpedo_point {
        Some((p, r)) => (root + q.rotate(p), q.mul_native(r).rotate(rsf_physics::v3(0.0, 0.0, 1.0))),
        None => (root, q.rotate(rsf_physics::v3(0.0, 0.0, 1.0))),
    };
    crate::vehicle::fire_projectile::fire_projectile(world, sub, prefab, pos, dir, driver, 1.0, min_speed);
    let Some(mut c) = world.get_mut::<LootInventory>(storage) else { return true };
    let Some(i) = c.0.items.iter().position(|i| i.uid == uid) else { return true };
    let used_up = crate::item::take::use_item(&mut c.0.items[i], 1);
    c.0.dirty = true;
    if used_up {
        // listed at 0 until DoRemoves: `HasAmmo` (Reserved6) still sees it
        c.0.items[i].amount = 0;
        crate::item::removes::queue_loot(world, storage, uid);
    }
    true
}
