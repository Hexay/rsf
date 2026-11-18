//! Fall damage: the client reports its landing speed (`OnPlayerLanded`); the server's own
//! `ServerFall` (sleepers, incapacitated: `entity::server_fall`) lands through it too.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::damage;
use super::hit::HitInfo;
use crate::entity::Transform;

/// `BasePlayer.fallDamageEffect` [inferred: the pool's only fall-damage effect prefab].
const FALL_DAMAGE_FX: &str = "assets/bundled/prefabs/fx/player/fall-damage.prefab";

/// port: BasePlayer.OnPlayerLanded — `FromOwner`; NaN or infinite speeds are ignored.
#[crate::probe::hit]
pub fn on_player_landed(world: &mut World, e: Entity, velocity: f32) {
    if velocity.is_finite() {
        apply_fall_damage_from_velocity(world, e, velocity);
    }
}

/// port: BasePlayer.ApplyFallDamageFromVelocity — no clotting modifiers or invisibility here.
#[crate::probe::hit]
pub fn apply_fall_damage_from_velocity(world: &mut World, e: Entity, velocity: f32) {
    if crate::entity::player::is_god(world, e) {
        return;
    }
    let f = crate::math::mathf::inverse_lerp(-15.0, -100.0, velocity);
    if f == 0.0 || crate::plugins::device_hooks::player_land(world, e, f) {
        return;
    }
    super::metabolism::add_bleeding(world, e, f * 0.5);
    let amount = f * 500.0;
    let at: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    let mut hit = HitInfo::new_damage(None, e, damage::FALL, amount, at, PVec3::ZERO);
    super::player::hurt(world, e, &mut hit);
    if amount > 20.0 {
        super::effects::run_at(world, FALL_DAMAGE_FX, at, PVec3::ZERO, 0);
    }
}
