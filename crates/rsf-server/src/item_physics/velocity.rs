//! The throw velocities vanilla hands `Item.Drop`. Their `Vector3Ex.Range(-0.5, 0.5)` noise is
//! drawn only when a replay recorded the site's draws (tools/tap `RandTap`); else it is left out
//! (its mean), so no draw shifts the shared stream. Never parented, so no inherited velocity.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::combat::player::body_forward;

/// `Vector3Ex.Range(-0.5, 0.5)` in `site`: x, y, z in that order.
fn noise(world: &mut World, site: &str) -> PVec3 {
    if !crate::rand::recorded(world, site) {
        return PVec3::ZERO;
    }
    let x = crate::rand::range(world, site, -0.5, 0.5);
    let y = crate::rand::range(world, site, -0.5, 0.5);
    let z = crate::rand::range(world, site, -0.5, 0.5);
    rsf_physics::v3(x, y, z)
}

/// port: PlayerInventory.GetDropVelocity — the body's forward turned by the client's `angle`
/// about up (`directionalDropEnabled`), its pitch kept, × 4, plus the noise.
pub fn item_cmd_drop(world: &mut World, player: Entity, angle: f32) -> PVec3 {
    crate::entity::body_facing::apply_recorded(world, player);
    let f = body_forward(world, player);
    let (s, c) = angle.to_radians().sin_cos();
    rsf_physics::v3(f.x * c + f.z * s, f.y, -f.x * s + f.z * c) * 4.0 + noise(world, "PlayerInventory.GetDropVelocity")
}

/// port: BasePlayer.GetDropVelocity — the body's forward × 4 plus the noise (`GiveItem` overflow).
pub fn player_drop(world: &mut World, player: Entity) -> PVec3 {
    crate::entity::body_facing::apply_recorded(world, player);
    body_forward(world, player) * 4.0 + noise(world, "BasePlayer.GetDropVelocity")
}

/// port: BasePlayer.Die's active-item throw — `(x, 0.2, z).normalized × 3` from its two draws.
pub fn death_throw(x: f32, z: f32) -> PVec3 {
    let v = rsf_physics::v3(x, 0.2, z);
    let len = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if len > 1e-5 { v * (3.0 / len) } else { PVec3::ZERO }
}
