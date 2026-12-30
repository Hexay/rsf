//! Each car's suspension raycasts and PxVehicleUpdates, before the scene simulates (research/vehicles/wheelcollider.md).

use bevy_ecs::prelude::*;
use rsf_physx::vehicle::{Vehicle, WheelOut, WheelRay};
use rsf_unity::unity::wheel::steer_radians;

use super::{Scene, car_trace};

/// A suspension ray's terrain hit as vanilla's static pruner reaches it: the height field rounds the hit by the ray's
/// length, which the colliders tested before it shorten. The scene's own pruner tests them in another order.
fn terrain_hit(physics: &rsf_physics::PhysicsWorld, r: &WheelRay) -> Option<([f32; 3], [f32; 3])> {
    if r.on_terrain == 0 {
        return None;
    }
    let v = |a: [f32; 3]| rsf_physics::v3(a[0], a[1], a[2]);
    let filter = rsf_physics::QueryFilter::mask(r.layer_mask.cast_signed());
    let h = physics.raycast_terrain_in_order(v(r.start), v(r.dir), r.length, &filter)?;
    Some(([h.point.x, h.point.y, h.point.z], [h.normal.x, h.normal.y, h.normal.z]))
}

/// One Rigidbody's wheels: `uid` names it in the trace, `body` is its actor.
struct Step<'a> {
    uid: u64,
    body: u32,
    dt: f32,
    physics: Option<&'a rsf_physics::PhysicsWorld>,
}

impl Step<'_> {
    fn run(&self, px: &mut rsf_physx::World, veh: &mut Vehicle, controls: &[(f32, f32, f32)]) -> Vec<WheelOut> {
        let rad: Vec<(f32, f32, f32)> = controls.iter().map(|&(m, b, st)| (m, b, steer_radians(st))).collect();
        veh.controls(&rad);
        if car_trace::on() {
            car_trace::before(self.uid, px, self.body);
        }
        let rays = px.vehicle_raycast(veh);
        let ground: Vec<_> = rays.iter().map(|r| self.physics.and_then(|p| terrain_hit(p, r))).collect();
        let (vel, out) = px.vehicle_update(veh, self.dt, [0.0, -9.81, 0.0], Some(&ground));
        if car_trace::on() {
            car_trace::after(self.uid, veh, &vel, &out);
        }
        out
    }
}

/// The trace name of a ram's door, as the tap's.
const DOOR_UID: u64 = 1_000_000_000_000;

pub fn vehicle_updates(world: &mut World, dt: f32) {
    let physics = world.get_resource::<crate::physics::Physics>().map(|p| p.world.clone());
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, cars, wheel_ids, .. } = &mut *s;
    for c in cars.iter_mut() {
        if let Some(ids) = wheel_ids.root(c.e).filter(|&ids| ids != c.ids) {
            c.veh.set_constraint_ids(ids);
            c.ids = ids.to_vec();
        }
        if let Some(d) = c.door.as_mut() {
            d.take_ids(wheel_ids.children(c.e).first().map(Vec::as_slice), wheel_ids.joints(c.e).first().copied());
        }
        // a kinematic body's vehicle runs too, and its motor torque keeps the body awake
        if !c.enabled.iter().any(|&on| on) {
            c.hits.iter_mut().for_each(|h| h.in_air = 1);
            continue;
        }
        let root = c.root_wheels();
        let step = Step { uid: c.uid, body: c.id, dt, physics: physics.as_deref() };
        let mut hits = step.run(px, &mut c.veh, &c.controls[..root]);
        if let Some(d) = c.door.as_mut() {
            hits.extend(Step { uid: DOOR_UID + c.uid, body: d.id, ..step }.run(px, &mut d.veh, &c.controls[root..]));
        }
        c.hits = hits;
    }
}
