//! The throw velocities vanilla hands `Item.Drop`. Their `Vector3Ex.Range(-0.5, 0.5)` noise is
//! left out (its mean): no RNG draw per drop. Never parented, so no inherited velocity.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::combat::player::body_forward;

/// port: PlayerInventory.GetDropVelocity — the body's forward turned by the client's `angle`
/// about up (`directionalDropEnabled`), its pitch kept, × 4.
pub fn item_cmd_drop(world: &World, player: Entity, angle: f32) -> PVec3 {
    let f = body_forward(world, player);
    let (s, c) = angle.to_radians().sin_cos();
    rsf_physics::v3(f.x * c + f.z * s, f.y, -f.x * s + f.z * c) * 4.0
}

/// port: BasePlayer.GetDropVelocity — the body's forward × 4 (`GiveItem` overflow).
pub fn player_drop(world: &World, player: Entity) -> PVec3 {
    body_forward(world, player) * 4.0
}

/// port: BasePlayer.Die's active-item throw — `(x, 0.2, z).normalized × 3` from its two draws.
pub fn death_throw(x: f32, z: f32) -> PVec3 {
    let v = rsf_physics::v3(x, 0.2, z);
    let len = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if len > 1e-5 { v * (3.0 / len) } else { PVec3::ZERO }
}
