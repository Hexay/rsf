//! `VehicleModuleStorage.TrySpawnExplosion`: a crude-oil fuel tank hit by explosive damage
//! (`VehicleModuleStorage.Hurt`, before the base Hurt) burns 100 oil and blows up at once through
//! its `crudeExplosionEntity` (an incendiary boulder: fireballs, Heat radius damage). Vectors:
//! data/vectors/server/hurt-crude.

use bevy_ecs::prelude::*;

use super::ballista::pose::entity_chain;
use crate::combat::damage::EXPLOSION;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::StoredRotation;
use crate::loot::LootInventory;
use crate::math::unity::transform::{world_position, world_rotation};
use crate::truth::modular_car::CrudeExplosion;
use crate::truth::{ItemDefinitions, Prefabs};

fn crude(world: &World, module: Entity) -> Option<CrudeExplosion> {
    super::prefab(world, module)?.fields.base.modular.as_ref()?.crude.clone()
}

/// `(float)lastExplosionSpawned`: never zeroed, the TimeSince's 0 stamp.
fn since_last_explosion(world: &World, module: Entity) -> f32 {
    let at = world.get::<super::Vehicle>(module).map_or(0.0, |v| v.last_explosion_spawned);
    crate::determinism::start::time(world) - at
}

/// `storageUnitInstance` when it is a `LiquidContainer`: its `GetLiquidItem()` (`itemList[0]`)
/// as (uid, shortname, amount).
fn liquid_item(world: &mut World, module: Entity, c: &CrudeExplosion) -> Option<(Entity, u64, String, i32)> {
    let kids = crate::children::parented_children(world, module);
    let unit = super::loot::storage_among(world, c.storage_unit.as_deref()?, module, &kids)?;
    if !super::prefab(world, unit)?.is("LiquidContainer") {
        return None;
    }
    let item = world.get::<LootInventory>(unit)?.0.items.first()?.clone();
    let short = world.resource::<ItemDefinitions>().get(item.itemid)?.shortname.clone();
    Some((unit, item.uid, short, item.amount))
}

/// port: VehicleModuleStorage.TrySpawnExplosion — more than `minimumTimeBetweenExplosions` since
/// the last, more than `explosionThreshold` Explosion damage, a crude storage holding at least
/// `oilToConsumePerExplosion`: that much used and the clock zeroed, then inline (inside Hurt, not
/// deferred) `crudeExplosionEntity` created at the module's world pose, spawned, given the module's
/// `creatorEntity` and exploded (its draws: `TimedExplosive.ServerInit`'s fuse and
/// `FlameExplosive.FlameExplode`'s, per-site), then `crudeExplosionEffect` at it.
#[crate::probe::hit]
pub(crate) fn try_spawn_explosion(world: &mut World, module: Entity, info: &HitInfo) {
    let Some(c) = crude(world, module) else { return };
    let armed = since_last_explosion(world, module) > c.minimum_time_between_explosions;
    if !(armed && info.damage_types.get(EXPLOSION) > c.explosion_threshold) {
        return;
    }
    let Some((unit, uid, short, amount)) = liquid_item(world, module, &c) else { return };
    if short != "crude.oil" || amount < c.oil_to_consume_per_explosion {
        return;
    }
    super::engine::torpedo::use_storage_item_amount(world, unit, uid, c.oil_to_consume_per_explosion);
    let now = crate::determinism::start::time(world);
    if let Some(mut v) = world.get_mut::<super::Vehicle>(module) {
        v.last_explosion_spawned = now;
    }
    let Some(prefab) = c.entity.as_deref().and_then(|p| world.resource::<Prefabs>().id_of(p)) else { return };
    let chain = entity_chain(world, module);
    let (pos, rot) = (world_position(&chain), StoredRotation::new(world_rotation(&chain)));
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(x) = crate::entity::spawn::create_prefab_with(world, None, prefab, pos.into(), rot.euler, one, rot) else { return };
    let creator = world.get::<crate::entity::base_misc_port::CreatorEntity>(module).and_then(|c| c.0);
    crate::weapons::explosive::spawn_and_explode(world, x, creator);
    if let Some(fx) = c.effect.as_deref() {
        crate::combat::effects::run_at(world, fx, pos, rsf_physics::Vec3::ZERO, 0);
    }
}

crate::probe::inventory::submit! {
    // a TimeSince: the Time.time it was zeroed at
    crate::watch::Field {
        path: "lastExplosionSpawned",
        read: |w, e| crude(w, e).and(w.get::<super::Vehicle>(e)).map(|v| crate::probe::V::F32(v.last_explosion_spawned)),
        set: Some(|w, e, v| {
            let x = rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))?;
            w.get_mut::<super::Vehicle>(e).ok_or("no Vehicle")?.last_explosion_spawned = x;
            Ok(())
        }),
    }
}
