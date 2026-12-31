//! A submarine's `VehicleFixedUpdate` on its PhysX body: the water over it, climb, thrust and rudder
//! (`rsf_vehicle::sub_drive`), before the step's Buoyancy.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3, v3};
use rsf_unity::unity::transform::store;
use rsf_vehicle::sub::Sub;
use rsf_vehicle::sub_drive::{self, SubBody, SubDrive};

use super::{PhysxBody, Scene};
use crate::entity::Networkable;
use crate::item_physics::{FIXED_DT, live_water};
use crate::truth::Prefabs;
use crate::world::ocean_waves::Waves;

/// `PxForceMode`
const FORCE: u32 = 0;
const VELOCITY_CHANGE: u32 = 2;
/// `LayerMask.GetMask("Water")`
const WATER: i32 = 1 << 4;

fn body(world: &World, e: Entity) -> Option<u32> {
    match world.get::<PhysxBody>(e) {
        Some(&PhysxBody::Live { id, .. }) => Some(id),
        _ => None,
    }
}

/// Whether `e` is a submarine PhysX holds.
pub fn holds(world: &World, e: Entity) -> bool {
    body(world, e).is_some() && super::sub_collision::is_sub(world, e)
}

/// port: BaseSubmarine.UpdateWaterInfo— `curSubDepthY` of a submarine PhysX holds.
#[crate::probe::hit]
pub fn depth(world: &mut World, e: Entity) -> Option<f32> {
    let at = super::boat_forces::frame(world, body(world, e)?)?.p;
    Some(water_surface_y(world, at) - at.y)
}

/// port: BaseSubmarine.GetWaterSurfaceY
/// TODO(exact): water colliders our physics lacks (docs/physics/PHYSICS.md § Triggers).
#[crate::probe::hit]
fn water_surface_y(world: &mut World, at: Vec3) -> f32 {
    let filter = QueryFilter { hit_triggers: true, ..QueryFilter::mask(WATER) };
    let up = v3(0.0, 1.0, 0.0);
    let hit = world.get_resource::<crate::physics::Physics>().and_then(|p| p.world.raycast(v3(at.x, at.y - 1.5, at.z), up, 5.0, &filter));
    if let Some(hit) = hit {
        return hit.point.y;
    }
    let info = live_water::water_info_for(world, at, true, true, Waves::FixedStep);
    if info.is_valid { info.surface_level } else { at.y - 1.0 }
}

/// `VehicleFixedUpdate`'s climb, thrust and rudder of submarine `e`; none for one PhysX doesn't hold.
pub fn fixed_update(world: &mut World, e: Entity, sub: &mut Sub, d: &SubDrive, moving_or_on: bool) {
    let Some(id) = body(world, e) else { return };
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(fields) = world.resource::<Prefabs>().get(prefab).and_then(|p| p.fields.vehicle.as_ref()?.sub) else { return };
    let Some(mass) = super::boat::held(world, e).map(|rb| rb.mass) else { return };
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let s = &mut *s;
    let Some(b) = s.buoyancy.get_mut(&e) else { return };
    let st = s.world.state(id);
    let q = store(rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]));
    let body = SubBody { v: st.v, w: st.w, rotation: [q.x, q.y, q.z, q.w], mass, angular_damping: b.damping.1 };
    if let Some((torque, dv)) = sub_drive::climb(&mut sub.climb, &mut b.scale, &fields, &body, d, FIXED_DT) {
        s.world.add_force_torque(id, [0.0; 3], torque, FORCE);
        s.world.add_force_torque(id, dv, [0.0; 3], VELOCITY_CHANGE);
    }
    if let Some((force, torque)) = sub_drive::thrust(&fields, &body, d) {
        s.world.add_force_torque(id, force, [0.0; 3], FORCE);
        s.world.add_force_torque(id, [0.0; 3], torque, FORCE);
    }
    let was = std::mem::replace(&mut sub.rudder_angle, 0.0);
    sub.rudder_angle = sub_drive::physical_rudder(was, fields.max_rudder_angle, d.rudder, moving_or_on, FIXED_DT);
    if sub.rudder_angle != was {
        turn_rudder(world, e, id, prefab, sub.rudder_angle);
    }
}

/// `rudderDetailedColliderTransform.localRotation`: Unity's next transform sync re-places the shape and re-derives the tensor
/// about the explicit centre of mass.
/// TODO(exact): the query world's rudder keeps the prefab's pose.
fn turn_rudder(world: &mut World, e: Entity, id: u32, prefab: u32, yaw: f32) {
    use crate::truth::field_poses::FieldShape;
    use rsf_physics::library::{PartShape, Trs};
    let shape = world.resource::<Prefabs>().field_poses.get(prefab, "rudderDetailedColliderTransform").map(|p| p.shape.clone());
    let Some(FieldShape::Box { center, size }) = shape else { return };
    let com = super::boat::held(world, e).and_then(|rb| rb.com);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let moved = {
        let parts = super::kinds::own_colliders(s.cells.library(), prefab);
        let is = |p: PartShape| matches!(p, PartShape::Box { center: c, size: z } if c == center && z == size);
        parts.iter().position(|pp| is(pp.part.shape)).map(|i| {
            let root = Trs { position: Vec3::ZERO, rotation: rsf_physics::Quat::IDENTITY, scale: Vec3::ONE };
            let mut chain = vec![root];
            chain.extend(parts[i].part.chain.iter().copied());
            if let Some(own) = chain.last_mut() {
                own.rotation = rsf_unity::unity::euler(v3(0.0, yaw, 0.0));
            }
            (i, rsf_physx::dropped::unity_shape_pose(parts[i].part.shape, &chain, &[root]))
        })
    };
    let Some((index, pose)) = moved else { return };
    if let Ok(index) = u32::try_from(index) {
        s.world.move_shape(id, index, pose, com);
    }
}
