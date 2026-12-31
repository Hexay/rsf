//! An underwater scooter's `VehicleFixedUpdate` on its PhysX body (`rsf_vehicle::dpv_drive`), before the step's Buoyancy.
//! TODO(exact): `characterWorldCollider`, the rider's box while mounted (`Busy`), is no shape of the body.

use bevy_ecs::prelude::*;
use rsf_unity::unity::transform::store;
use rsf_vehicle::dpv_drive::{DpvDrive, DpvFields, DpvWater, drive};
use rsf_vehicle::sub::Sub;
use rsf_vehicle::sub_drive::SubBody;

use super::{Scene, buoyancy_defs, push};
use crate::entity::Networkable;
use crate::item_physics::{FIXED_DT, live_water};
use crate::truth::Prefabs;
use crate::world::ocean_waves::Waves;

/// `PxForceMode`
const FORCE: u32 = 0;
const VELOCITY_CHANGE: u32 = 2;

fn fields(world: &World, e: Entity) -> Option<DpvFields> {
    world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?.fields.vehicle.as_ref()?.dpv
}

/// port: DiverPropulsionVehicle.UpdateWaterInfo— then `linearDamping`: `normalDrag` (ServerInit's) mounted, else `highDrag`.
#[crate::probe::hit]
pub fn water_and_drag(world: &mut World, e: Entity, mounted: bool) -> Option<DpvWater> {
    let id = push::body(world, e)?.id;
    let min = fields(world, e)?.min_water_depth;
    let normal = super::boat::held(world, e)?.drag;
    let at = super::boat_forces::frame(world, id)?.p;
    let info = live_water::water_info_for(world, at, true, true, Waves::FixedStep);
    let (level, depth) = if info.is_valid { (info.surface_level, info.overall_depth) } else { (at.y - 1.0, 0.0) };
    let mut s = world.get_non_send_mut::<Scene>()?;
    let angular = s.buoyancy.get(&e)?.damping.1;
    buoyancy_defs::set_damping(&mut s, e, id, if mounted { normal } else { normal * 2.5 }, angular);
    Some(DpvWater { over: level - at.y, deep_enough: depth >= min })
}

/// The step's forces on scooter `e`; none for one PhysX doesn't hold.
pub fn fixed_update(world: &mut World, e: Entity, sub: &mut Sub, d: &DpvDrive) {
    let (Some(held), Some(fields)) = (push::body(world, e), fields(world, e)) else { return };
    push::wake(world, e, &held);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let s = &mut *s;
    let Some(b) = s.buoyancy.get_mut(&e) else { return };
    let st = s.world.state(held.id);
    let q = store(rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]));
    let body = SubBody { v: st.v, w: st.w, rotation: [q.x, q.y, q.z, q.w], mass: held.mass, angular_damping: b.damping.1 };
    let f = drive(sub, &mut b.scale, &fields, &body, b.damping.0, d, FIXED_DT);
    s.world.add_force_torque(held.id, f.force, f.torque, FORCE);
    s.world.add_force_torque(held.id, f.dv, [0.0; 3], VELOCITY_CHANGE);
}
