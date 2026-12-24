//! `BaseMountable.TryFireProjectile` from a vehicle's ammo storage: the submarine's torpedoes
//! (`rsf_vehicle::sub`'s fire decision asks it; truth's `torpedoFiringPoint`, a dump without it:
//! the sub's origin and forward) and the attack heli's rockets (`rockets`). A projectile prefab
//! we cannot create still counts as fired (the item is used), as vanilla's always is.

use bevy_ecs::prelude::*;

use crate::loot::LootInventory;

/// The submarine's torpedo launch.
pub fn try_fire(world: &mut World, sub: Entity, driver: Option<Entity>, min_speed: f32) -> bool {
    let Some(info) = crate::vehicle::prefab(world, sub).cloned() else { return false };
    let Some(storage) = crate::vehicle::loot::child_storage(world, &info, sub, "torpedoStoragePrefab") else { return false };
    let (root, q) = crate::entity::bounds::world_frame(world, sub);
    let (pos, dir) = match info.components.torpedo_point {
        Some((p, r)) => (root + q.rotate(p), q.mul_native(r).rotate(rsf_physics::v3(0.0, 0.0, 1.0))),
        None => (root, q.rotate(rsf_physics::v3(0.0, 0.0, 1.0))),
    };
    // the storage only takes torpedoes: every item is ammo
    try_fire_projectile(world, sub, storage, |_| true, pos, dir, driver, min_speed)
}

/// port: BaseMountable.TryFireProjectile(StorageContainer,AmmoTypes,Vector3,Vector3,BasePlayer,float,float,out ServerProjectile) — the storage's last
/// listed ammo (`ammo`: FindAmmo + FilterServerProjectileAmmo) with an amount, its
/// `ItemModProjectile` prefab fired (launch offset 1), then `UseItem()`.
#[allow(clippy::too_many_arguments)]
#[crate::probe::hit]
pub fn try_fire_projectile(
    world: &mut World,
    mountable: Entity,
    storage: Entity,
    ammo: impl Fn(i32) -> bool,
    pos: rsf_physics::Vec3,
    dir: rsf_physics::Vec3,
    shooter: Option<Entity>,
    min_speed: f32,
) -> bool {
    try_fire_projectile_ent(world, mountable, storage, ammo, pos, dir, shooter, 1.0, min_speed).is_some()
}

/// [`try_fire_projectile`] with the projectile and the launch offset: `None` = nothing fired;
/// `Some(None)` = fired, no entity made.
#[allow(clippy::too_many_arguments)]
pub fn try_fire_projectile_ent(
    world: &mut World,
    mountable: Entity,
    storage: Entity,
    ammo: impl Fn(i32) -> bool,
    pos: rsf_physics::Vec3,
    dir: rsf_physics::Vec3,
    shooter: Option<Entity>,
    launch_offset: f32,
    min_speed: f32,
) -> Option<Option<Entity>> {
    let c = world.get::<LootInventory>(storage)?;
    let pick = c.0.items.iter().rev().filter(|i| i.amount > 0 && ammo(i.itemid)).find_map(|i| Some((i.uid, crate::guns::magazine::ammo_def(world, i.itemid)?)));
    let (uid, def) = pick?;
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(&def.projectile_object)?;
    let proj = crate::vehicle::fire_projectile::fire_projectile(world, mountable, prefab, pos, dir, shooter, launch_offset, min_speed);
    use_storage_item(world, storage, uid);
    Some(proj)
}

/// `Item.UseItem()` on a storage's item: [`use_storage_item_amount`] of one.
pub fn use_storage_item(world: &mut World, storage: Entity, uid: u64) {
    use_storage_item_amount(world, storage, uid, 1);
}

/// `Item.UseItem(amount)` on a storage's item: dirty when some is left; used up, it is `Remove`d (its held
/// entity killed) and stays listed at 0 until DoRemoves (`HasAmmo`, Reserved6, still sees it).
pub fn use_storage_item_amount(world: &mut World, storage: Entity, uid: u64, amount: i32) {
    let n = crate::plugins::item_hooks::item_use_in(world, storage, uid, amount);
    let Some(mut c) = world.get_mut::<LootInventory>(storage) else { return };
    let Some(i) = c.0.items.iter().position(|i| i.uid == uid) else { return };
    let used_up = crate::item::take::use_item(&mut c.0.items[i], n);
    if !used_up {
        c.0.dirty |= n > 0;
        return;
    }
    let item = c.0.items[i].clone();
    if item.position != -1 {
        crate::building::pay::remove_item(world, &item);
        crate::item::removes::queue_loot(world, storage, uid);
    }
}
