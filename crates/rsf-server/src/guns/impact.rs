//! `ItemModProjectile.ServerProjectileHit` where an accepted projectile hit stops (or reaches the
//! impact-spawn depth): `ItemModProjectileSpawn`'s impact spawn (explosive 5.56's 5%
//! `fireball_small`, `weapons::fireball`), then the ammo's `mods` — `ItemModProjectileRadialDamage`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use crate::base::door::DoorState;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::closest_point;
use crate::entity::guards::visible_from;
use crate::entity::Transform;
use crate::truth::projectile::AmmoDef;
use crate::truth::projectile_mods::RadialDamage;
use crate::weapons::explosive::radius::vis_entities;

/// `antihack.projectile_impactspawndepth`.
pub const IMPACT_SPAWN_DEPTH: i32 = 1;
/// `Vis.Entities` mask of `ItemModProjectileRadialDamage`.
const RADIAL_MASK: i32 = 1_237_003_025;

/// OnProjectileAttack's call rule: a stopped projectile within the depth, or one passing through
/// exactly at it.
pub fn calls_impact(integrity: f32, hits: i32) -> bool {
    if integrity <= 0.0 {
        hits <= IMPACT_SPAWN_DEPTH
    } else {
        hits == IMPACT_SPAWN_DEPTH
    }
}

/// port: ItemModProjectile.ServerProjectileHit — the subclass's spawn first, then each mod.
#[crate::probe::hit]
pub fn server_projectile_hit(world: &mut World, ammo: &AmmoDef, info: &HitInfo) {
    if let Some(s) = &ammo.impact_spawn {
        crate::weapons::fireball::create_on_impact(world, s, info);
    }
    for r in &ammo.radial {
        radial_damage(world, r, info);
    }
}

/// port: BaseEntity.IsVisibleAndCanSeeLegacy — both ways to the centre, else to the closest point.
#[crate::probe::hit]
fn visible_both_ways(world: &World, e: Entity, p: PVec3) -> bool {
    let both = |t: PVec3| visible_from(world, e, p, t, f32::INFINITY) && visible_from(world, e, t, p, f32::INFINITY);
    both(crate::entity::bounds::center_point(world, e)) || both(closest_point(world, e, p))
}

/// port: ItemModProjectileRadialDamage.ServerProjectileHit — no shields or seismic sensors;
/// `ShouldSingleHitSharedParentEntity` is only true under boats, which are not modelled.
#[crate::probe::hit]
fn radial_damage(world: &mut World, r: &RadialDamage, info: &HitInfo) {
    let pos = info.hit_position_world;
    if let Some(fx) = &r.effect {
        crate::weapons::effects::run_broadcast(world, fx, pos, info.hit_normal_world);
    }
    let velocity = info.projectile.as_ref().map_or(PVec3::ZERO, |p| p.velocity);
    let back = pos - normalized(velocity) * 0.1;
    let start = info
        .initiator
        .and_then(|i| world.get::<Transform>(i))
        .map_or(PVec3::ZERO, |t| t.position.into());
    for t in vis_entities(world, pos, r.radius, RADIAL_MASK) {
        let skip = (r.only_doors && world.get::<DoorState>(t).is_none())
            || (Some(t) == info.hit_entity && r.ignore_hit_object);
        if skip || world.get_entity(t).is_err() {
            continue;
        }
        let closest = closest_point(world, t, pos);
        let d = crate::entity::tick_history::magnitude(closest - pos) / r.radius;
        let toward = pos - normalized(closest - pos) * 0.1;
        if d > 1.0 || !visible_both_ways(world, t, back) || !visible_both_ways(world, t, toward) {
            continue;
        }
        let at = world.get::<Transform>(t).map_or(pos, |x| x.position.into());
        let mut h = HitInfo::new_damage(info.initiator, t, r.damage.0, r.damage.1 * (1.0 - d), at, start);
        crate::melee::on_attacked(world, t, &mut h);
    }
}
