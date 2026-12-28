//! An open `Parachute`'s Rigidbody as a PhysX body: `vehicle::parachute_flight` flies it, its touches are
//! `Parachute.OnCollision`.
//! TODO(exact): the Animator's clips on "Shared" and "Server" move the six canopy boxes (centre of mass, inertia,
//! contacts); here they stay at the prefab's pose (the clips: `rsf-assets-scan --animators`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, quat, v3};
use rsf_physx::reports::{Actor, Report};
use rsf_unity::arr::{arr, vec3};
use rsf_unity::unity::euler_angles;

use super::{PhysxBody, Scene, bodies, cells};
use crate::entity::Networkable;
use crate::entity::bounds::StoredRotation;
use crate::truth::Prefabs;
use crate::vehicle::parachute::{self, Collision};
use crate::vehicle::parachute_flight::{FlightBody, Inputs, Tuning, vehicle_fixed_update};
use crate::weapons::data::RigidbodyDef;

/// `e`'s Rigidbody if it is a parachute PhysX holds (`kinds::kind`).
pub(super) fn rigidbody(world: &World, e: Entity) -> Option<RigidbodyDef> {
    world.get::<parachute::Parachute>(e)?;
    root_rigidbody(world, e)
}

/// The prefab's Rigidbody of an entity with a PhysX body.
pub(super) fn root_rigidbody(world: &World, e: Entity) -> Option<RigidbodyDef> {
    world.get::<PhysxBody>(e)?;
    let rb = world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?.components.root_body()?;
    Some(RigidbodyDef { mass: rb.mass?, drag: rb.drag?, angular_drag: rb.angular_drag?, collision: rb.collision_mode()?, constraints: rb.constraints? })
}

/// Whether PhysX flies the parachute: a replay's pinned poses don't move it.
pub fn holds(world: &World, e: Entity) -> bool {
    rigidbody(world, e).is_some()
}

/// `rigidBody.linearVelocity = v` as its rider gets on, in or before the scene.
pub fn launch(world: &mut World, e: Entity, v: Vec3) {
    if let Some(&PhysxBody::Live { id, .. }) = world.get::<PhysxBody>(e) {
        if let Some(mut s) = world.get_non_send_mut::<Scene>() {
            Actor3 { px: &mut s.world, id }.set_linear_velocity(v);
        }
        return;
    }
    world.entity_mut(e).insert(PhysxBody::Pending { v: arr(v), w: [0.0; 3], asleep: false });
}

/// `rigidBody.linearVelocity`
pub fn linear_velocity(world: &World, e: Entity) -> Option<Vec3> {
    match *world.get::<PhysxBody>(e)? {
        PhysxBody::Live { id, .. } => Some(vec3(world.get_non_send::<Scene>()?.world.state(id).v)),
        PhysxBody::Pending { v, .. } => Some(vec3(v)),
        PhysxBody::Left => None,
    }
}

/// `e`'s actor, which joins the scene here: a Unity Rigidbody exists as its scripts run.
pub(super) fn joined(world: &mut World, e: Entity) -> Option<u32> {
    if !super::ensure_scene(world) {
        return None;
    }
    if world.get::<PhysxBody>(e).is_none() {
        launch(world, e, Vec3::ZERO);
    }
    if let Some(w) = bodies::waiting(world).into_iter().find(|w| w.0 == e) {
        cells::load_around_points(world, [(w.4[0], w.4[2])]);
        bodies::join(world, w);
    }
    match *world.get::<PhysxBody>(e)? {
        PhysxBody::Live { id, .. } => Some(id),
        _ => None,
    }
}

/// The parachute's FixedUpdate on its actor.
pub fn fixed_update(world: &mut World, e: Entity, k: &Tuning, i: Inputs) {
    let Some(id) = joined(world, e) else { return };
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    vehicle_fixed_update(&mut Actor3 { px: &mut s.world, id }, k, &i);
}

/// The step's rotation as `e`'s Transform holds it: a canopy box moved later rounds the actor's pose, not the Transform.
pub(super) fn after_step(world: &mut World, e: Entity, q: Quat) {
    if world.get::<parachute::Parachute>(e).is_some() || world.get::<crate::deployable::market::drone_state::DeliveryFlight>(e).is_some() {
        // not `StoredRotation::new`: `transform_q` is normalized already, and a second time moves bits
        world.entity_mut(e).insert(StoredRotation { q, euler: euler_angles(q).into() });
    }
}

/// Body `id` of a PhysX scene as the flight's Rigidbody.
pub struct Actor3<'a> {
    pub px: &'a mut rsf_physx::World,
    pub id: u32,
}

impl FlightBody for Actor3<'_> {
    fn rotation(&self) -> Quat {
        let q = self.px.state(self.id).q;
        quat(q[0], q[1], q[2], q[3])
    }

    fn set_rotation(&mut self, q: Quat) {
        let p = self.px.state(self.id).p;
        self.px.set_body_pose(self.id, [p[0], p[1], p[2], q.x, q.y, q.z, q.w], true);
    }

    fn linear_velocity(&self) -> Vec3 {
        vec3(self.px.state(self.id).v)
    }

    fn set_linear_velocity(&mut self, v: Vec3) {
        let w = self.px.state(self.id).w;
        self.px.set_velocity(self.id, arr(v), w);
    }

    fn set_mass(&mut self, mass: f32) {
        self.px.unity_set_mass(self.id, mass);
    }

    fn set_damping(&mut self, linear: f32, angular: f32) {
        self.px.set_damping(self.id, linear, angular);
    }

    fn add_velocity_change(&mut self, v: Vec3) {
        self.px.add_velocity_change(self.id, arr(v));
    }

    fn add_torque_acceleration(&mut self, t: Vec3) {
        const ACCELERATION: u32 = 3;
        self.px.add_force_torque(self.id, [0.0; 3], arr(t), ACCELERATION);
    }
}

/// Each touch a parachute's body reports, in PhysX's order, with contact 0's point and normal and the pair's impulse.
pub(super) fn on_reports(world: &mut World, reports: &[Report]) {
    if reports.is_empty() {
        return;
    }
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let ids: Vec<(u32, Entity)> = q.iter(world).filter_map(|(e, b)| if let PhysxBody::Live { id, .. } = *b { Some((id, e)) } else { None }).collect();
    let of = |a: Actor| match a {
        Actor::Dynamic(id) => ids.iter().find(|x| x.0 == id).map(|x| x.1),
        _ => None,
    };
    for r in reports {
        for (own, other, sign) in [(r.a.0, r.b.0, 1.0), (r.b.0, r.a.0, -1.0)] {
            let Some(e) = of(own).filter(|&e| holds(world, e)) else { continue };
            let [x, y, z] = r.normal;
            let hit = Collision { impulse: Some(vec3(r.impulse)), point: Some(vec3(r.point)), normal: Some(v3(x * sign, y * sign, z * sign)) };
            parachute::on_collision(world, e, of(other), &hit);
        }
    }
}
