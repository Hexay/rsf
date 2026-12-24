//! `JunkPileWater.UpdateMovementFixedTick`: a floating pile rides the waves while a player is near
//! (`junk_water` starts and stops it).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use crate::entity::Networkable;
use crate::math::{mathf, unity};
use crate::truth::Prefabs;
use crate::world::ocean_waves::Waves;

/// `JunkPileWater.buoyancyAmplitude` (every prefab's).
const AMPLITUDE: f32 = 1.0;

/// port: JunkPileWater.SimpleBuoyancyUpdate — the pose `body` is moved to. `points`: the
/// `buoyancyPoints`' `localPosition`; `surface(at, waves)` = `WaterLevel.GetWaterSurface(at, waves,
/// volumes: false)`; `base_rotation` None = `first`.
#[crate::probe::hit]
pub fn simple_buoyancy_update(
    points: &[Vec3],
    position: Vec3,
    rotation: Quat,
    base_rotation: &mut Option<Quat>,
    movement_multiplier: f32,
    amplitude: f32,
    surface: impl Fn(Vec3, bool) -> f32,
) -> (Vec3, Quat) {
    let &[l0, l1, l2, ..] = points else {
        return (v3(position.x, surface(position, true), position.z), rotation);
    };
    let float = |l: Vec3| {
        let p = l + position;
        v3(p.x, surface(p, true), p.z)
    };
    let (a, b, c) = (float(l0), float(l1), float(l2));
    let target = v3(position.x, a.y - l0.y, position.z);
    let n = unity::cross_v(c - a, b - a);
    let tilt = unity::euler_angles(unity::native::look_rotation(v3(n.x, n.z, n.y), v3(0.0, 1.0, 0.0)));
    let level = unity::euler(v3(0.0 - tilt.x, 0.0, 0.0 - tilt.y));
    let base = *base_rotation.get_or_insert_with(|| unity::euler(v3(0.0, unity::euler_angles(rotation).y, 0.0)));
    let pos = unity::lerp_v(position, target, movement_multiplier);
    let rot = unity::native::lerp(rotation, unity::mul(level, base), movement_multiplier);
    if mathf::approximately(amplitude, 1.0) {
        return (pos, rot);
    }
    let calm = v3(target.x, surface(a, false), target.z);
    (unity::lerp_v(calm, target, amplitude), unity::native::slerp(base, rot, amplitude))
}

/// The pile's step, unless it `isSinking`.
/// TODO(exact): `body.MovePosition` / `MoveRotation` land with the next physics step, ours at once; the
/// points' poses are the root's frame, `localPosition` the `Buoyancy` child's (taken as identity).
pub(super) fn update_movement(world: &mut World, pile: Entity, base_rotation: &mut Option<Quat>) {
    let Some(prefab) = world.get::<Networkable>(pile).map(|n| n.prefab_id) else { return };
    let Some(at) = crate::entity::bounds::position(world, pile) else { return };
    let rot = crate::entity::bounds::transform_rotation(world, pile);
    let points: Vec<Vec3> = world.resource::<Prefabs>().field_poses.all(prefab, "buoyancyPoints").iter().flatten().map(|p| p.position).collect();
    let surface = |p: Vec3, waves: bool| {
        if waves { crate::world::water_points::sample(world, &[p], Waves::Update)[0].water } else { crate::events::cargo::water_surface(world, p) }
    };
    let (pos, rot) = simple_buoyancy_update(&points, at, rot, base_rotation, 1.0, AMPLITUDE, surface);
    crate::entity::root_pose::write(world, pile, pos, rot);
}
