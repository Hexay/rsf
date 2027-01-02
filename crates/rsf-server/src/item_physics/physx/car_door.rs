//! A battering ram's door in the scene: a second Rigidbody with the ram's last two wheels, hinged to the ram
//! (`BatteringRam.doorRigidBody`, `doorJoint`; the joint's words: rsf-physx hinge.rs). A motorbike's sidecar
//! (`Bike.sidecarRigidBody`, one wheel) is held the same way; read "door" as either.
//! TODO(exact): contacts of the sidecar's own body don't reach `Bike.OnCollision`.

use bevy_ecs::prelude::*;
use rsf_physics::library::Trs;
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::closest::Pose;
use rsf_physx::joints::Joint;
use rsf_physx::vehicle::Vehicle;
use rsf_unity::unity::transform::{Local, inverse_transform_point, local_for_world, world_position, world_rotation};

use super::Scene;
use super::car_shapes::{WheelRig, actor_shapes, vehicle_wheels};
use super::cars::{pose7, px_body, with_car};
use crate::vehicle::conditionals::child_hinges::ChildHinge;

pub struct Door {
    pub id: u32,
    pub veh: Vehicle,
    pub joint: Joint,
    /// Its GameObject's local poses below the ram, the last one the physics'.
    pub levels: Vec<Local>,
    pub(super) kinematic: bool,
    pub(super) hinge: rsf_physx::hinge::Hinge,
    /// The joint's breakForce and breakTorque, which a ram sets alike.
    pub(super) break_force: f32,
    /// `BatteringRam.lastDoorMovingTime`'s zero (`ram_hinge`).
    pub(super) moving_at: f32,
    /// Whether a step has moved it since it joined.
    pub moved: bool,
    /// Whether its vehicle has CarPhysics' substeps.
    pub(super) configured: bool,
    ids: (Vec<u32>, Option<u32>),
}

impl Door {
    pub(super) fn leave(self, px: &mut rsf_physx::World) {
        drop(self.joint);
        drop(self.veh);
        px.remove_dynamic(self.id);
    }

    /// `ConfigureVehicleSubsteps(1000, 1, 1)` on one of its wheels, which CarPhysics calls when it switches one back on.
    pub(super) fn configure_substeps(&mut self) {
        self.veh.set_substeps(1000.0, 1, 1);
        self.configured = true;
    }

    /// `doorJoint.breakForce` and `breakTorque`
    pub(super) fn set_break(&mut self, force: f32) {
        self.break_force = force;
        self.joint.set_break(force, force);
    }

    pub(super) fn forget_wheel_ids(&mut self) {
        self.ids.0.clear();
    }

    /// Its wheels' and its joint's constraint ids (`wheel_ids`).
    pub(super) fn take_ids(&mut self, wheels: Option<&[u32]>, joint: Option<u32>) {
        if let Some(w) = wheels.filter(|w| !w.is_empty() && *w != self.ids.0) {
            self.veh.set_constraint_ids(w);
            self.ids.0 = w.to_vec();
        }
        if let Some(j) = joint.filter(|_| joint != self.ids.1) {
            self.joint.set_constraint_id(j);
            self.ids.1 = joint;
        }
    }
}

fn local(t: &Trs) -> Local {
    Local { position: t.position, rotation: t.rotation, scale: t.scale }
}

/// `GroundVehicle.secondaryRigidbody`: a motorbike's sidecar's, no other prefab names one.
pub fn sidecar(world: &World, e: Entity) -> Option<super::push::Pushed> {
    let bike = crate::deployable::ctx::is(world, e, "Bike");
    let s = world.get_non_send::<Scene>()?;
    let id = s.cars.iter().find(|c| c.e == e && bike)?.door.as_ref()?.id;
    Some(super::push::Pushed { id, mass: s.world.mass_frame(id).mass })
}

/// Whether wheel `rig` hangs below the hinged body.
pub(super) fn carries(hinge: &ChildHinge, rig: &WheelRig) -> bool {
    let levels: Vec<Local> = hinge.levels.iter().map(local).collect();
    rig.levels.starts_with(&levels)
}

/// The rigs of a child Rigidbody's wheels, their levels below that body.
fn below(rigs: &[WheelRig], depth: usize) -> Vec<WheelRig> {
    rigs.iter().map(|r| WheelRig { levels: r.levels[depth.min(r.levels.len())..].to_vec(), ..r.clone() }).collect()
}

/// The child's Rigidbody. A ram's door is kinematic from the prefab, its first mass round runs when the ram's first
/// VehicleFixedUpdate makes it dynamic (tap CarShapesTap, a spawned ram); a sidecar has its mass frame as dumped.
fn body(world: &World, ram: Entity, hinge: &ChildHinge, chain: &[Local]) -> Result<Body, String> {
    let trs: Vec<Trs> = chain.iter().map(|l| Trs { position: l.position, rotation: l.rotation, scale: l.scale }).collect();
    let mut body = Body { kinematic: hinge.kinematic, ..Body::default() };
    body.set_global_pose(Pose { q: world_rotation(chain), p: world_position(chain) });
    body.unity_set_mass(hinge.frame.mass)?;
    crate::vehicle::car_body_live::append_colliders(world, &mut body, &trs, ram, Some(&hinge.path))?;
    if hinge.kinematic {
        body.unity_set_kinematic(false)?;
    } else {
        body.set_cmass_local_pose(Pose { q: hinge.frame.inertia_rotation, p: hinge.frame.centre_of_mass });
        body.set_mass_space_inertia_tensor(hinge.frame.inertia);
    }
    Ok(body)
}

/// The door (`collisionDetectionMode` Discrete) of `ram`, whose actor is `ram_id`; `rigs`: its wheels', levels from the ram's root.
/// TODO(exact): a door that joins open (a replay's start, a rebuilt ram) starts at the prefab's closed pose and falls again.
pub(super) fn add(world: &mut World, ram: Entity, ram_id: u32, hinge: &ChildHinge, rigs: &[WheelRig], asleep: bool) -> Result<(Door, Vec<f32>), String> {
    let ram_chain = crate::vehicle::ballista::pose::entity_chain(world, ram);
    let levels: Vec<Local> = hinge.levels.iter().map(local).collect();
    let chain: Vec<Local> = ram_chain.iter().chain(&levels).copied().collect();
    let body = body(world, ram, hinge, &chain)?;
    let shapes = actor_shapes(world, ram, &body);
    // collisionDetectionMode, which vehiclebodies.json lacks: the ram's door Discrete, the sidecar ContinuousDynamic
    let bike = world.get::<crate::vehicle::Vehicle>(ram).is_some_and(|v| matches!(v.kind, crate::vehicle::Kind::Bike { .. }));
    let mode = if bike { 2 } else { 0 };
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return Err("no scene".into()) };
    let rigs = below(rigs, levels.len());
    let mask = s.collides[usize::from(rigs.first().ok_or("a door without wheels")?.layer) & 31];
    let wheels = vehicle_wheels(&chain, &rigs, body.cmass.p, body.physx_mass(), mask).ok_or("door sprung masses")?;
    let px_body = rsf_physx::Body { body_flags: super::rb_flags::ccd_flags(mode), ..px_body(&body, Some(&hinge.frame)) };
    let id = super::cars::add_body(&mut s.world, &body, &shapes.shapes(), &px_body)?;
    if bike {
        s.world.set_reports(id);
    }
    if asleep {
        s.world.sleep(id);
    }
    let Some(mut veh) = s.world.vehicle(id, &wheels, 0, 0) else {
        s.world.remove_dynamic(id);
        return Err("door vehicle setup failed".into());
    };
    // Unity's default: CarPhysics' constructor configures `wheelData[0]`'s vehicle only, the ram's or the bike's
    veh.set_substeps(5.0, 5, 1);
    let Some(joint) = hinge.joint.join(&mut s.world, id, ram_id, hinge.joint.frames(&chain, &ram_chain)) else {
        drop(veh);
        s.world.remove_dynamic(id);
        return Err("door joint setup failed".into());
    };
    let sprung = wheels.iter().map(|w| w.sprung_mass).collect();
    let (hinge, break_force) = (hinge.joint, hinge.joint.break_force);
    let door = Door { id, veh, joint, levels, kinematic: false, hinge, break_force, moving_at: 0.0, moved: false, configured: false, ids: Default::default() };
    Ok((door, sprung))
}

/// The door's local pose from its actor's, after the ram's own Transform was written.
pub(super) fn write_back(world: &mut World, ram: Entity) {
    let chain = crate::vehicle::ballista::pose::entity_chain(world, ram);
    with_car(world, ram, |px, c| {
        let Some(d) = c.door.as_mut() else { return };
        let st = px.state(d.id);
        if d.kinematic || st.sleeping == 1 {
            return;
        }
        let full: Vec<Local> = chain.iter().chain(&d.levels).copied().collect();
        let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
        let position = inverse_transform_point(&full[..full.len() - 1], rsf_physics::v3(st.p[0], st.p[1], st.p[2]));
        let Some(at) = d.levels.last_mut() else { return };
        (at.position, at.rotation) = (position, local_for_world(&full, q));
        d.moved = true;
        let at = *at;
        let (first, depth) = (c.rigs.len() - d.veh.wheels(), d.levels.len());
        for r in &mut c.rigs[first..] {
            r.levels[depth - 1] = at;
        }
    });
}

/// The ram's Transform was assigned: its child follows.
pub(super) fn follow_transform(world: &mut World, ram: Entity) {
    let chain = crate::vehicle::ballista::pose::entity_chain(world, ram);
    with_car(world, ram, |px, c| {
        let Some(d) = c.door.as_ref() else { return };
        let full: Vec<Local> = chain.into_iter().chain(d.levels.iter().copied()).collect();
        px.set_body_pose(d.id, pose7(Pose { q: world_rotation(&full), p: world_position(&full) }), !d.kinematic);
    });
}

/// port: BatteringRam.VehicleFixedUpdate's `doorRigidBody` block, Bike's `sidecarRigidBody` one: kinematic and asleep as
/// the vehicle.
#[crate::probe::hit]
pub fn follow_state(world: &mut World, ram: Entity) {
    with_car(world, ram, |px, c| {
        let Some(d) = c.door.as_mut() else { return };
        if d.kinematic != c.kinematic {
            d.kinematic = c.kinematic;
            px.set_kinematic(d.id, c.kinematic);
        }
        let asleep = px.state(c.id).sleeping == 1;
        if asleep != (px.state(d.id).sleeping == 1) {
            if asleep {
                px.sleep(d.id);
            } else {
                px.wake(d.id);
            }
        }
    });
}

/// The hinged Transform's `localEulerAngles` (x: `DoorAngle`, z: `SidecarAngle`); None until a step has moved it.
pub fn angles(world: &World, vehicle: Entity) -> Option<rsf_physics::Vec3> {
    let s = world.get_non_send::<Scene>()?;
    let d = s.cars.iter().find(|c| c.e == vehicle)?.door.as_ref().filter(|d| d.moved)?;
    Some(rsf_unity::unity::euler_angles(d.levels.last()?.rotation))
}

/// The hinged Transform's chain below the vehicle's root.
pub fn levels(world: &World, vehicle: Entity) -> Option<Vec<Local>> {
    let s = world.get_non_send::<Scene>()?;
    Some(s.cars.iter().find(|c| c.e == vehicle)?.door.as_ref()?.levels.clone())
}
