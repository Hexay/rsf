//! The throw velocities vanilla hands `Item.Drop`. Their `Vector3Ex.Range(-0.5, 0.5)` noise is
//! drawn when a replay recorded the site's draws (tools/tap `RandTap`) or a lockstep stream
//! (`rand::shared`) runs; else it is left out (its mean). Never parented, so no inherited velocity.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::combat::player::body_forward;

/// `Vector3Ex.Range(-0.5, 0.5)` in `site`: x, y, z in that order.
fn noise(world: &mut World, site: &str) -> PVec3 {
    if !crate::rand::recorded(world, site) {
        if !world.contains_resource::<crate::rand::shared::Shared>() {
            return PVec3::ZERO;
        }
        let [x, y, z] = crate::rand::vector3_range(world, site, -0.5, 0.5);
        return rsf_physics::v3(x, y, z);
    }
    let x = crate::rand::range(world, site, -0.5, 0.5);
    let y = crate::rand::range(world, site, -0.5, 0.5);
    let z = crate::rand::range(world, site, -0.5, 0.5);
    rsf_physics::v3(x, y, z)
}

/// port: PlayerInventory.GetDropVelocity — the body's forward turned by the client's `angle`
/// about up (`directionalDropEnabled`), its pitch kept, × 4, plus the noise.
#[crate::probe::hit]
pub fn item_cmd_drop(world: &mut World, player: Entity, angle: f32) -> PVec3 {
    crate::entity::body_facing::apply_recorded(world, player);
    let f = body_forward(world, player);
    let u = crate::math::unity::rotate(crate::math::unity::angle_axis(angle, PVec3::UP), rsf_physics::v3(f.x, 0.0, f.z));
    rsf_physics::v3(u.x, f.y, u.z) * 4.0 + noise(world, "PlayerInventory.GetDropVelocity")
}

/// port: BasePlayer.GetDropVelocity — the body's forward × 4 plus the noise (`GiveItem` overflow).
#[crate::probe::hit]
pub fn player_drop(world: &mut World, player: Entity) -> PVec3 {
    crate::entity::body_facing::apply_recorded(world, player);
    body_forward(world, player) * 4.0 + noise(world, "BasePlayer.GetDropVelocity")
}

/// port: BaseCorpse.SetupRigidBody's launch — `Vector3Ex.Range(-1, 1) + up` and
/// `Vector3Ex.Range(-10, 10)`; their means, `up` and zero, when the site's draws are unrecorded
/// and no lockstep stream (`rand::shared`) runs.
#[crate::probe::hit]
pub fn corpse_launch(world: &mut World) -> (PVec3, PVec3) {
    const SITE: &str = "BaseCorpse.SetupRigidBody";
    let up = rsf_physics::v3(0.0, 1.0, 0.0);
    if !crate::rand::recorded(world, SITE) && !world.contains_resource::<crate::rand::shared::Shared>() {
        return (up, PVec3::ZERO);
    }
    let mut r = |a: f32, b: f32| crate::rand::range(world, SITE, a, b);
    let v = rsf_physics::v3(r(-1.0, 1.0), r(-1.0, 1.0), r(-1.0, 1.0));
    let w = rsf_physics::v3(r(-10.0, 10.0), r(-10.0, 10.0), r(-10.0, 10.0));
    (rsf_physics::v3(v.x, v.y + 1.0, v.z), w)
}

/// port: BaseCorpse.ServerInit — `SetupRigidBody` launches a loaded corpse as it does a fresh one (`isLoadingSave`
/// isn't asked). A running server's saved corpse has its recorded motion instead (`physx::saved`).
#[crate::probe::hit]
pub fn loaded_corpse(world: &mut World, e: Entity) {
    let booting = world.contains_resource::<crate::stability::LoadingSave>() && !crate::vehicle::attached_modules::live_save(world);
    if !booting || !crate::deployable::ctx::is(world, e, "BaseCorpse") {
        return;
    }
    let (_v, _w) = corpse_launch(world);
    #[cfg(feature = "physx")]
    if super::physx::enabled(world) {
        super::physx::launch_spinning(world, e, _v, _w);
    }
}

/// port: BasePlayer.OnKilled's corpse push — `AddForce((attackNormal + up × 0.5).normalized ×
/// 1, VelocityChange)` (player_corpse is no ragdoll); none without a HitInfo. A suicide's pooled
/// HitInfo has `PointEnd` zero, so it pushes away from the world origin. Mounted deaths' ragdoll
/// velocity is not added.
#[crate::probe::hit]
pub fn corpse_push(info: Option<&crate::combat::hit::HitInfo>) -> Option<PVec3> {
    let n = info?.attack_normal();
    Some(rsf_physics::math::unity::normalized_managed(rsf_physics::v3(n.x, n.y + 0.5, n.z)))
}

/// port: BasePlayer.Die's active-item throw — `(x, 0.2, z).normalized × 3` from its two draws.
#[crate::probe::hit]
pub fn death_throw(x: f32, z: f32) -> PVec3 {
    let v = rsf_physics::v3(x, 0.2, z);
    let len = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if len > 1e-5 { v * (3.0 / len) } else { PVec3::ZERO }
}
