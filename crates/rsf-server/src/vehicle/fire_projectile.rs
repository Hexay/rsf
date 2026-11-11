//! `BaseMountable.FireProjectile`: a mounted weapon's (cannon, mortar, later the catapult)
//! server-flown projectile, a `ServerProjectile` `TimedExplosive` spawned ahead of its fire point.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3 as PVec3};

use crate::entity::spawn::create_prefab;
use crate::math::unity as u;
use crate::physics::Physics;
use crate::probe::{self, Site};
use crate::weapons::explosive::Explosive;
use crate::weapons::flight::Body;
use crate::weapons::server_projectile;

/// The launch raycast's mask (`ServerProjectile.mask`'s value).
const LAUNCH_MASK: i32 = 1_237_003_025;

/// port: BaseMountable.FireProjectile(GameObjectRef,Vector3,Vector3,BasePlayer,float,float,out ServerProjectile)
/// — `prefab` is the resolved `GameObjectRef` (the caller applies
/// `ItemModProjectile.GetOverrideProjectile`). `None` only for a prefab we cannot create.
/// `OwnerID` is not kept (it is networked only to disk; flying projectiles are not saved).
#[allow(clippy::too_many_arguments)]
#[crate::probe::hit]
pub fn fire_projectile(
    world: &mut World,
    mountable: Entity,
    prefab: u32,
    firing_pos: PVec3,
    firing_dir: PVec3,
    shooter: Option<Entity>,
    launch_offset: f32,
    min_speed: f32,
) -> Option<Entity> {
    let probe = probe::call(world, "BaseMountable.FireProjectile", |w| Site {
        ent: probe::ent(w, mountable),
        user: shooter.and_then(|s| probe::user(w, s)),
        v: vec![
            ("firingPos", firing_pos.into()),
            ("firingDir", firing_dir.into()),
            ("launchOffset", launch_offset.into()),
            ("minSpeed", min_speed.into()),
        ],
    });
    let e = fire(world, prefab, firing_pos, firing_dir, shooter, launch_offset, min_speed);
    probe::ret(probe, e.is_some());
    e
}

/// Created `launch_offset` along the aim (0.1 m short of a hit within it), at the prefab's
/// `initialVelocity + dir × speed` raised to `min_speed` along the aim, `creatorEntity` the
/// shooter, spawned (the spawn hit check may blow it up at once).
fn fire(
    world: &mut World,
    prefab: u32,
    firing_pos: PVec3,
    firing_dir: PVec3,
    shooter: Option<Entity>,
    mut launch_offset: f32,
    min_speed: f32,
) -> Option<Entity> {
    let filter = QueryFilter::mask(LAUNCH_MASK);
    if let Some(h) = world.resource::<Physics>().world.raycast(firing_pos, firing_dir, launch_offset, &filter) {
        launch_offset = h.distance - 0.1;
    }
    let at = firing_pos + firing_dir * launch_offset;
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = create_prefab(world, prefab, at.into(), crate::math::Vec3::ZERO, one)?;
    let sp = Body::new(world, e, PVec3::ZERO).def.server_projectile.unwrap_or_default();
    let mut v = sp.initial_velocity + firing_dir * sp.speed;
    if min_speed > 0.0 {
        let short = u::dot_v(v, firing_dir) - min_speed;
        if short < 0.0 {
            v = v + firing_dir * (0.0 - short);
        }
    }
    let body = server_projectile::initialize_velocity(world, e, v);
    world.entity_mut(e).insert((Explosive::new(shooter), body));
    server_projectile::spawn(world, e);
    Some(e)
}
