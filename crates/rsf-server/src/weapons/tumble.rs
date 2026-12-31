//! The start spin of a thrown weapon (`ThrownWeapon.DoThrowImpl`, `ServerThrow`: `tumbleVelocity`), and how a
//! replay names the throw a recorded spin belongs to.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::truth::weapon::ThrownFields;

/// The rand site of a player's throw; a replay's calls of it carry their throw's [`throw_tag`].
pub const DO_THROW_IMPL: &str = "ThrownWeapon.DoThrowImpl";

/// Names one throw by its `DoThrow` arguments (FNV-1a), the same in a recording and its replay: a throw takes
/// its own recorded spin or none.
pub fn throw_tag(args: &[u8]) -> u64 {
    args.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// `if (tumbleVelocity > 0f) SetAngularVelocity(new Vector3(Range(-1f, 1f) x3) * tumbleVelocity)`: the spin,
/// `draw` one of its three draws. The sphere (no PhysX) doesn't turn.
pub(crate) fn tumble(world: &mut World, e: Entity, f: &ThrownFields, velocity: PVec3, draw: impl Fn(&mut World) -> f32) -> PVec3 {
    if f.tumble_velocity <= 0.0 {
        return PVec3::ZERO;
    }
    let [x, y, z] = std::array::from_fn(|_| draw(world));
    let spin = rsf_physics::v3(x, y, z) * f.tumble_velocity;
    #[cfg(feature = "physx")]
    crate::item_physics::physx::thrown::launch(world, e, velocity, spin);
    #[cfg(not(feature = "physx"))]
    let _ = (e, velocity);
    spin
}
