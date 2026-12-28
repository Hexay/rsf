//! A delivery drone's Rigidbody as a PhysX body: `deployable::market::drone_step` flies it, its touches are
//! `Drone.OnCollisionEnter`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physx::reports::{Actor, Report};
use rsf_unity::arr::{arr, magnitude, vec3};

use super::parachute::{Actor3, joined, root_rigidbody};
use super::{PhysxBody, Scene};
use crate::deployable::market::drone::DeliveryFlight;
use crate::deployable::market::drone_motors::DroneBody;
use crate::deployable::market::drone_step;
use crate::weapons::data::RigidbodyDef;

const ACCELERATION: u32 = 3;

/// `e`'s Rigidbody if it is a delivery drone PhysX holds (`kinds::kind`).
pub(super) fn rigidbody(world: &World, e: Entity) -> Option<RigidbodyDef> {
    world.get::<DeliveryFlight>(e)?;
    root_rigidbody(world, e)
}

impl DroneBody for Actor3<'_> {
    fn linear_velocity(&self) -> Vec3 {
        vec3(self.px.state(self.id).v)
    }

    fn angular_velocity(&self) -> Vec3 {
        vec3(self.px.state(self.id).w)
    }

    fn accelerate(&mut self, f: Vec3) {
        self.px.add_force_torque(self.id, arr(f), [0.0; 3], ACCELERATION);
    }

    fn spin(&mut self, t: Vec3) {
        self.px.add_force_torque(self.id, [0.0; 3], arr(t), ACCELERATION);
    }
}

/// The motors' pushes, held until the scene is free.
struct Pushes {
    linear: Vec3,
    angular: Vec3,
    force: Option<Vec3>,
    torque: Option<Vec3>,
}

impl DroneBody for Pushes {
    fn linear_velocity(&self) -> Vec3 {
        self.linear
    }

    fn angular_velocity(&self) -> Vec3 {
        self.angular
    }

    fn accelerate(&mut self, f: Vec3) {
        self.force = Some(f);
    }

    fn spin(&mut self, t: Vec3) {
        self.torque = Some(t);
    }
}

/// The drone's FixedUpdate on its actor, which joins the scene here.
pub fn fixed_update(world: &mut World, e: Entity) {
    let Some(id) = joined(world, e) else { return };
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let actor = Actor3 { px: &mut s.world, id };
    let mut p = Pushes { linear: DroneBody::linear_velocity(&actor), angular: DroneBody::angular_velocity(&actor), force: None, torque: None };
    drone_step::fixed_update(world, e, &mut p);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let mut actor = Actor3 { px: &mut s.world, id };
    if let Some(f) = p.force {
        actor.accelerate(f);
    }
    if let Some(t) = p.torque {
        actor.spin(t);
    }
}

/// Each touch a drone's body began, in PhysX's order.
/// TODO(exact): `OnCollisionStay` keeps the motors off while it lasts; the reports hold only new touches.
pub(super) fn on_reports(world: &mut World, reports: &[Report]) {
    if reports.is_empty() {
        return;
    }
    let mut q = world.query_filtered::<(Entity, &PhysxBody), With<DeliveryFlight>>();
    let ids: Vec<(u32, Entity)> = q.iter(world).filter_map(|(e, b)| if let PhysxBody::Live { id, .. } = *b { Some((id, e)) } else { None }).collect();
    for r in reports {
        for actor in [r.a.0, r.b.0] {
            let Actor::Dynamic(id) = actor else { continue };
            if let Some(d) = ids.iter().find(|d| d.0 == id) {
                drone_step::on_collision_enter(world, d.1, magnitude(r.relative_velocity));
            }
        }
    }
}
