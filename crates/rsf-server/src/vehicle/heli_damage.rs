//! Helicopter collision damage on vanilla's recorded runs (clock `heli_damage`, tools/tap
//! ClockTap): `ProcessCollision`'s impact sum (contact velocities, the upside-down ×5) is physics
//! and pinned; `DelayedImpactDamage` on is ported. The crash effect is the `vehicle_collisions`
//! pin's, the impulse the pinned track's.

use bevy_ecs::prelude::*;

use crate::combat::damage::EXPLOSION;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Outcome;
use crate::entity::Transform;

/// port: BaseHelicopter.DelayedImpactDamage — `pending × MaxHealth()` as Explosion from the
/// helicopter itself at its origin, no protection (the force multiplier is zeroed: no push).
/// `max`: vanilla's `MaxHealth()` when recorded.
#[crate::probe::hit]
pub fn delayed_impact_damage(world: &mut World, heli: Entity, pending: f32, max: Option<f32>) {
    let max = max.unwrap_or_else(|| crate::combat::health_port::max_health(world, heli));
    let amount = (f64::from(pending) * f64::from(max)) as f32;
    let mut info = hit_info(world, heli, heli, amount);
    if crate::combat::structure::hurt(world, heli, &mut info) == Outcome::Died {
        on_died(world, heli);
    }
}

fn hit_info(world: &World, heli: Entity, target: Entity, amount: f32) -> HitInfo {
    let at = world.get::<Transform>(heli).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into());
    let mut info = HitInfo::new_damage(Some(heli), target, EXPLOSION, amount, at, rsf_physics::Vec3::ZERO);
    info.use_protection = false;
    info
}

/// port: PlayerHelicopter.OnDied — each seat's rider takes 1000 Explosion from the helicopter,
/// then `BaseHelicopter.OnDied` (explosion, fireballs, `Kill(Gib)`).
#[crate::probe::hit]
fn on_died(world: &mut World, heli: Entity) {
    if super::prefab(world, heli).is_some_and(|i| i.is("PlayerHelicopter")) {
        for seat in super::seats_of(world, heli) {
            let Some(p) = super::mount::mounted_on(world, seat) else { continue };
            let mut info = hit_info(world, heli, p, 1000.0);
            info.use_protection = true;
            crate::combat::player::hurt(world, p, &mut info);
        }
    }
    super::death::on_died(world, heli);
}
