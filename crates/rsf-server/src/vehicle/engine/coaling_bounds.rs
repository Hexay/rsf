//! Where a coaling tower unloads and where a wagon can be unloaded: their BoxColliders from fieldposes.json.

use bevy_ecs::prelude::*;
use rsf_physics::{Obb, QueryFilter, Vec3, Volume, v3};

use super::train_sets::car;
use crate::entity::bounds::world_frame;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::unity as u;
use crate::physics::Physics;
use crate::truth::field_poses::{FieldPose, FieldShape};

/// `BoxCollider.bounds`: the world box around the field's collider.
fn bounds(world: &World, e: Entity, p: &FieldPose) -> Option<(Vec3, Vec3)> {
    let FieldShape::Box { center, size } = p.shape else { return None };
    let (pos, rot) = world_frame(world, e);
    let turn = rot.mul_native(p.rotation);
    let scaled = |v: Vec3| v3(v.x * p.lossy_scale.x, v.y * p.lossy_scale.y, v.z * p.lossy_scale.z);
    let half = scaled(size) * 0.5;
    let axes = [v3(half.x, 0.0, 0.0), v3(0.0, half.y, 0.0), v3(0.0, 0.0, half.z)].map(|a| u::rotate(turn, a));
    let reach = axes.iter().fold(Vec3::ZERO, |r, a| r + v3(a.x.abs(), a.y.abs(), a.z.abs()));
    let at = pos + u::rotate(rot, p.position) + u::rotate(turn, scaled(center));
    Some((at - reach, at + reach))
}

fn field_poses<'w>(world: &'w World, e: Entity, field: &str) -> &'w [Option<FieldPose>] {
    let Some(n) = world.get::<Networkable>(e) else { return &[] };
    world.resource::<crate::truth::Prefabs>().field_poses.all(n.prefab_id, field)
}

pub fn unloading_bounds(world: &World, tower: Entity) -> Option<(Vec3, Vec3)> {
    bounds(world, tower, field_poses(world, tower, "unloadingBounds").first()?.as_ref()?)
}

/// `UnloadingPos`
pub fn unloading_pos(world: &World, tower: Entity) -> Vec3 {
    unloading_bounds(world, tower).map_or(Vec3::ZERO, |(lo, hi)| (lo + hi) * 0.5)
}

/// port: TrainCarUnloadable.IsLinedUpToUnload
#[crate::probe::hit]
pub fn is_lined_up_to_unload(world: &World, wagon: Entity, unloader: (Vec3, Vec3)) -> bool {
    let (lo, hi) = unloader;
    let meets = |(a, b): (Vec3, Vec3)| lo.x <= b.x && hi.x >= a.x && lo.y <= b.y && hi.y >= a.y && lo.z <= b.z && hi.z >= a.z;
    field_poses(world, wagon, "unloadingAreas").iter().flatten().filter_map(|p| bounds(world, wagon, p)).any(meets)
}

/// port: TrainCarUnloadable.MinDistToUnloadingArea
#[crate::probe::hit]
pub fn min_dist_to_unloading_area(world: &World, wagon: Entity, point: Vec3) -> f32 {
    let areas = field_poses(world, wagon, "unloadingAreas").iter().flatten().filter_map(|p| bounds(world, wagon, p));
    areas.map(|(lo, hi)| flat((lo + hi) * 0.5 - point).length()).fold(f32::MAX, f32::min)
}

pub fn flat(v: Vec3) -> Vec3 {
    v3(v.x, 0.0, v.z)
}

/// The train cars in `WagonDetector`: its box is `unloadingBounds`', its layer mask Vehicle_World.
pub fn cars_inside(world: &World, tower: Entity) -> Vec<Entity> {
    const VEHICLE_WORLD: i32 = 1 << 15;
    let Some(Some(FieldPose { rotation, shape: FieldShape::Box { size, .. }, .. })) = field_poses(world, tower, "unloadingBounds").first() else {
        return Vec::new();
    };
    let turn = world_frame(world, tower).1.mul_native(*rotation);
    let volume = Volume::Box(Obb { center: unloading_pos(world, tower), rotation: turn, half: *size * 0.5 });
    let phys = world.resource::<Physics>();
    let mut refs = Vec::new();
    phys.world.trigger_overlap(&volume, &QueryFilter::mask(VEHICLE_WORLD), &mut refs);
    let mut out = Vec::new();
    for owner in refs.into_iter().filter_map(|r| Some(phys.world.describe(r)?.1)) {
        let ent = world.resource::<NetIndex>().0.get(&NetId(owner)).copied();
        if let Some(c) = ent.filter(|&c| car(world, c).is_some() && !out.contains(&c)) {
            out.push(c);
        }
    }
    out
}
