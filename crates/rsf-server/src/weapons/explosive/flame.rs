//! `FlameExplosive` (fire rockets, incendiary catapult boulders, molotovs, heli napalm): its
//! explosion first scatters `numToCreate` fireballs off a cone around the surface normal.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use crate::entity::Transform;
use crate::entity::bounds::rotation_of;
use crate::math::curve::evaluate;
use crate::rand;
use crate::truth::Prefabs;
use crate::truth::weapon::FlameFields;

const SITE: &str = "FlameExplosive.FlameExplode";
/// `WaterSystem.OceanLevel` at rest (no waves or water volumes).
const OCEAN_LEVEL: f32 = 0.0;

/// port: FlameExplosive.Explode / ProjectileImpact — the surface normal: the impact's, else up
/// (`forceUpForExplosion`) or backwards.
#[crate::probe::hit]
pub fn surface_normal(world: &World, e: Entity, f: &FlameFields) -> PVec3 {
    if let Some(n) = world.get::<super::Explosive>(e).and_then(|x| x.hit_normal) {
        return n;
    }
    if f.force_up {
        PVec3::UP
    } else {
        -rotation_of(world, e).rotate(rsf_physics::v3(0.0, 0.0, 1.0))
    }
}

/// port: FlameExplosive.FlameExplode — before the base `Explode`: unless it is under the ocean
/// with `blockCreateUnderwater`, each fireball spawns at the explosive, flung along a cone of
/// `spreadAngle × spreadCurve(i/n)` at `Range(min, max) × velocityCurve(i/n × Range(1, 1.1))`.
/// Deviation: `SetDelayedVelocity` applies 0.1 s after the spawn; ours from the spawn.
#[crate::probe::hit]
pub fn flame_explode(world: &mut World, e: Entity, f: &FlameFields) {
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    if f.block_create_underwater && pos.y < OCEAN_LEVEL {
        return;
    }
    crate::entity::colliders::remove_colliders(world, e);
    let normal = surface_normal(world, e, f);
    let Some(prefab) = f.create_on_explode.as_deref().and_then(|p| world.resource::<Prefabs>().id_of(p)) else {
        return;
    };
    let mut i = 0;
    while (i as f32) < f.num_to_create {
        let num = i as f32 / f.num_to_create;
        let dir = super::super::launcher::aim_cone_direction(world, f.spread_angle * evaluate(&f.spread_curve, num), normal);
        // `Quaternion.Euler(0, Range(0, 360), 0)`, then FireBall.ServerInit resets the rotation.
        let _yaw = rand::range(world, SITE, 0.0, 360.0);
        if let Some(fb) = super::super::fireball::spawn_fireball(world, prefab, pos, None) {
            let speed = rand::range(world, SITE, f.velocity.0, f.velocity.1);
            let k = evaluate(&f.velocity_curve, num * rand::range(world, SITE, 1.0, 1.1));
            crate::item_physics::launch(world, fb, normalized(dir) * speed * k);
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use crate::truth::weapon::WeaponPrefab;

    #[test]
    fn rocket_fire_fields() {
        let v = serde_json::json!({"createOnExplode": "assets/bundled/prefabs/fireball.prefab", "numToCreate": 10.0,
            "minVelocity": 2.0, "maxVelocity": 6.0, "spreadAngle": 90.0, "forceUpForExplosion": false,
            "velocityCurve": [[0.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]]});
        let chain = ["FlameExplosive", "TimedExplosive"].map(String::from);
        let f = WeaponPrefab::parse(&v, &chain).explosive.and_then(|x| x.flame).unwrap();
        assert_eq!((f.num_to_create, f.velocity, f.spread_angle, f.force_up), (10.0, (2.0, 6.0), 90.0, false));
        assert_eq!(f.create_on_explode.as_deref(), Some("assets/bundled/prefabs/fireball.prefab"));
        assert_eq!(f.spread_curve.len(), 2, "an absent curve is the C# initializer's flat 1");
    }
}
