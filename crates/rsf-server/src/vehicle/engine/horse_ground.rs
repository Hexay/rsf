//! `RidableHorse.UpdateGroundNormal`'s ground samples for a horse without the world check's pins:
//! one ray down per `groundSampleOffsets` element (fieldposes.json), as the fixed step's body.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use crate::entity::Networkable;
use crate::math::unity::{angle_v, normalized_v, transform};

/// `GamePhysics.Trace` mask of the samples.
const GROUND_MASK: i32 = 1503731969;
const UP: Vec3 = v3(0.0, 1.0, 0.0);

#[derive(Default)]
pub struct Ground {
    /// `isGrounded`: two hits or more
    pub grounded: bool,
    /// The mean angle of the sample normals to their average
    pub normal_variation: f32,
    pub last_sample_hit: bool,
    /// Up for a miss
    pub normals: [[f32; 3]; 5],
}

/// `None`: no prefab samples or no physics. The rest of RidableHorse.UpdateGroundNormal is `rsf_vehicle::horse_move`'s
/// and `horse_drive`'s.
pub fn sample(world: &World, e: Entity) -> Option<Ground> {
    let n = world.get::<Networkable>(e)?;
    let offsets = world.resource::<crate::truth::Prefabs>().field_poses.all(n.prefab_id, "groundSampleOffsets");
    let physics = world.get_resource::<crate::physics::Physics>()?;
    if offsets.is_empty() {
        return None;
    }
    let (pos, rot) = crate::entity::bounds::world_frame(world, e);
    let root = transform::local(pos, rot);
    let (mut hits, mut last, mut sum) = (0, false, Vec3::ZERO);
    let mut normals = Vec::with_capacity(offsets.len());
    for (i, o) in offsets.iter().enumerate() {
        let origin = transform::transform_point(&[root], o.as_ref()?.position) + UP;
        let normal = match physics.game().trace(origin, -UP, 0.0, 1.2, GROUND_MASK, Some(n.id.0)) {
            Some(h) => {
                hits += 1;
                last |= i == offsets.len() - 1;
                h.normal
            }
            None => UP,
        };
        normals.push(normal);
        sum = sum + normal;
    }
    let count = normals.len() as f32; // as-ok: a handful of samples
    let mean = normalized_v(v3(sum.x / count, sum.y / count, sum.z / count));
    let total = normals.iter().fold(0.0f32, |t, &v| t + angle_v(v, mean));
    let normals = std::array::from_fn(|i| rsf_unity::arr::arr(normals.get(i).copied().unwrap_or(UP)));
    Some(Ground { grounded: hits >= 2, normal_variation: total / count, last_sample_hit: last, normals })
}
