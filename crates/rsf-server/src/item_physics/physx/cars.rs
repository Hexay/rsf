//! Modular cars as PhysX bodies driving a PxVehicleNoDrive: the actor from `Car::body` (shapes, mass frame, raw
//! body frames: docs/physics/PHYSICS.md § Semantics), the vehicle update before each scene step, poses back into the
//! car's Transform and `Car::body`. CarPhysics' side: vehicle/car_px.rs; research/vehicles/wheelcollider.md.
//! TODO(exact): constraint steps ≤ 512 ulp (wheelcollider.md § Open); statics use the dropped-item layer row.

use bevy_ecs::prelude::*;
use rsf_physics::rigid::closest::Pose;
use rsf_physics::rigid::shared::Shared;
use rsf_physx::vehicle::{Vehicle, WheelOut};

use super::car_shapes::{ShapeChange, WheelRig, actor_shapes, shape_change, solid,vehicle_wheels, wheel_rigs};
use super::{Scene, actor_pose, car_door, car_trace};
use crate::entity::{Networkable, Transform};
use crate::vehicle::conditionals::ride_bodies::RideFrame;
use crate::vehicle::engine::Engine;

/// One simulated car.
pub struct CarPx {
    pub e: Entity,
    pub uid: u64,
    pub id: u32,
    pub veh: Vehicle,
    pub rigs: Vec<WheelRig>,
    /// The last vehicle update's wheel results (`GetGroundHit`).
    pub hits: Vec<WheelOut>,
    /// Per wheel motorTorque, brakeTorque, steerAngle (degrees), as CarPhysics left them.
    pub controls: Vec<(f32, f32, f32)>,
    pub enabled: Vec<bool>,
    /// Each WheelCollider's `sprungMass`.
    pub sprung: Vec<f32>,
    /// `Car::body.shapes` the actor was built from: a change rebuilds it.
    shapes: Shared<Vec<u32>>,
    /// The pose last written back: a Transform moved elsewhere teleports the actor.
    pub(crate) pose: (rsf_physics::Vec3, rsf_physics::Vec3),
    /// Where it joined: a replay's static-car baseline (`vehicle::car_px::reference`).
    pub start: (rsf_physics::Vec3, rsf_physics::Vec3),
    /// PxRigidDynamicLockFlags as last set (a bike's sleep constraint, `vehicle::bike_px`).
    pub lock: u8,
    /// `rigidBody.isKinematic` (a car lift holds it).
    pub kinematic: bool,
    /// Its constraints' ids as last given (`wheel_ids`).
    pub(super) ids: Vec<u32>,
    /// A ram's, or a motorbike's sidecar; the last of `rigs`, `hits`, `controls`, `enabled` and `sprung` are its wheels'.
    pub door: Option<car_door::Door>,
    /// Per wheel, a helicopter's touchdown effect.
    pub touches: Vec<super::heli_wheel_effects::WheelTouch>,
}

impl CarPx {
    /// How many wheels its own Rigidbody carries.
    pub(super) fn root_wheels(&self) -> usize {
        self.rigs.len() - self.door.as_ref().map_or(0, |d| d.veh.wheels())
    }

    /// eFORCE, as `PxRigidBodyExt::addForceAtPos` splits it.
    pub fn add_force(&self, px: &mut rsf_physx::World, force: [f32; 3], torque: [f32; 3]) {
        if car_trace::on() {
            car_trace::force(self.uid, px, self.id, &force, &torque);
        }
        px.add_force_torque(self.id, force, torque, 0);
    }

    /// Gotcha: its joint and vehicle first (`Vehicle::set_constraint_ids`).
    pub(super) fn leave(self, px: &mut rsf_physx::World) {
        if let Some(d) = self.door {
            d.leave(px);
        }
        drop(self.veh);
        px.remove_dynamic(self.id);
    }
}

fn is_car(world: &World, e: Entity) -> bool {
    use rsf_vehicle::Kind;
    let kind_ok = |k: Kind| matches!(k, Kind::ModularCar | Kind::Crane | Kind::Ram | Kind::Heli | Kind::Snowmobile | Kind::Horse) || k.is_siege() || (k == Kind::Bike && crate::vehicle::bike_px::tune(world, e).is_some());
    world.get::<Engine>(e).is_some_and(|en| kind_ok(en.0.kind) && en.0.car.live_body && !en.0.car.body.shapes.is_empty())
        && world.get::<crate::weapons::world_object::Parented>(e).is_none()
}

/// Cars the scene should hold.
pub fn wanted(world: &mut World) -> Vec<Entity> {
    let all: Vec<Entity> = crate::entity::net_cached::with_query::<Entity, With<Engine>, _>(world, |q, w| q.iter(w).collect());
    all.into_iter().filter(|&e| is_car(world, e)).collect()
}

pub(super) fn pose7(p: Pose) -> [f32; 7] {
    [p.p.x, p.p.y, p.p.z, p.q.x, p.q.y, p.q.z, p.q.w]
}

fn qp7(p: Pose) -> [f32; 7] {
    [p.q.x, p.q.y, p.q.z, p.q.w, p.p.x, p.p.y, p.p.z]
}

/// `ShapeChange::MassRound` of `e`: its mass frame is re-derived, then the wheels' centres, force points and sprung masses
/// at the car's pose now (wheelcollider.md § Sprung masses).
/// TODO(exact): two such changes in one step are one round here.
fn mass_round(world: &mut World, e: Entity) {
    let Some(body) = world.get::<Engine>(e).map(|en| en.0.car.body.clone()) else { return };
    store_mass(world, e, &body, true);
}

/// `body`'s mass frame into `e`'s actor and, after an UpdateMassDistribution (`wheels`), ResetSprungMasses.
pub fn store_mass(world: &mut World, e: Entity, body: &rsf_physics::rigid::body::Body, wheels: bool) {
    let chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let i = body.inv_inertia;
    with_car(world, e, |px, c| {
        if !wheels {
            return px.set_inverse_mass(c.id, body.inv_mass, [i.x, i.y, i.z]);
        }
        px.store_mass_frame(c.id, body.inv_mass, [i.x, i.y, i.z], qp7(body.cmass));
        // the wheels' query filters stay, so no mask
        let root = c.root_wheels();
        let Some(wheels) = vehicle_wheels(&chain, &c.rigs[..root], body.cmass.p, body.physx_mass(), 0) else { return };
        c.veh.reset_sprung_masses(&wheels);
        c.sprung.splice(..root, wheels.iter().map(|w| w.sprung_mass));
        if car_trace::on() {
            car_trace::setup(c.uid, &wheels);
        }
    });
}

/// Cars gone or rebuilt leave the scene; wanted ones not in it join (velocities kept across a rebuild).
pub fn sync(world: &mut World) {
    let want = wanted(world);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let (mut kept_vel, mut wheels_kept) = (Vec::new(), Vec::new());
    let (cars, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut s.cars).into_iter().partition(|c| want.contains(&c.e));
    s.cars = cars;
    for c in gone {
        s.forget_tows(c.e);
        c.leave(&mut s.world);
    }
    for e in want {
        if world.get::<Engine>(e).is_some_and(|en| holds(world, e, &en.0.car.body.shapes)) {
            continue;
        }
        let shapes =world.get::<Engine>(e).map(|en| en.0.car.body.shapes.clone()).unwrap_or_default();
        let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
        if let Some(i) = s.cars.iter().position(|c| c.e == e) {
            match shape_change(&s.cars[i].shapes, &shapes) {
                ShapeChange::None => continue,
                ShapeChange::MassRound => {
                    s.cars[i].shapes = shapes;
                    mass_round(world, e);
                    continue;
                }
                ShapeChange::Rebuild => {}
            }
            let mut old = s.cars.remove(i);
            let st = s.world.state(old.id);
            let configured = old.door.as_ref().is_some_and(|d| d.configured);
            let settling = old.kinematic.then(|| s.world.kinematic_settling(old.id));
            wheels_kept.push((std::mem::take(&mut old.enabled), std::mem::take(&mut old.controls), settling, configured));
            s.forget_tows(e);
            old.leave(&mut s.world);
            kept_vel.push((e, st.v, st.w, st.sleeping == 1));
        }
        let kept = kept_vel.iter().find(|k| k.0 == e);
        let vel = kept.map_or(([0.0; 3], [0.0; 3]), |k| (k.1, k.2));
        let asleep = kept.map_or_else(|| actor_pose::saved_asleep(world, e), |k| k.3);
        if let Err(why) = add(world, e, vel, asleep) {
            tracing::debug!("physx car: {why}");
        }
        crate::vehicle::ram_door::joined(world, e);
        if let Some((enabled, controls, settling, configured)) = wheels_kept.pop() {
            with_car(world, e, |px, c| {
                c.keep_enabled(enabled);
                c.controls = controls;
                if let Some(d) = c.door.as_mut().filter(|_| configured) {
                    d.configure_substeps();
                }
                if let Some(settling) = settling {
                    c.keep_kinematic(px, settling);
                }
            });
        }
    }
}

/// Whether `e`'s actor was made with `shapes`.
pub fn holds(world: &World, e: Entity, shapes: &[Vec<u32>]) -> bool {
    world.get_non_send::<Scene>().is_some_and(|s| s.cars.iter().any(|c| c.e == e && c.shapes.as_slice() == shapes))
}

/// `e`'s colliders `moved` (index in `Car::body.shapes`, pose as Unity hands it over) to their new local poses, no mass
/// rerun (an explicit tensor).
pub fn move_shapes(world: &mut World, e: Entity, moved: &[(usize, Pose)]) {
    let Some(shapes) = world.get::<Engine>(e).map(|en| en.0.car.body.shapes.clone()) else { return };
    move_shapes_of(world, e, shapes, moved);
}

/// As `move_shapes`, inside the vehicle's own step: the body's `shapes` are the running model's, not the stored one's.
pub fn move_shapes_of(world: &mut World, e: Entity, shapes: Shared<Vec<u32>>, moved: &[(usize, Pose)]) {
    with_car(world, e, |px, c| {
        for &(i, pose) in moved {
            // the actor holds the solid shapes only (`car_shapes::solid`)
            if !solid(&shapes[i]) {
                continue;
            }
            let at = shapes[..i].iter().filter(|w| solid(w)).count() as u32;
            px.set_shape_pose(c.id, at, pose7(pose));
        }
        c.shapes = shapes;
    });
}

/// `body` as a PhysX body; `frame`: its Rigidbody as vehiclebodies.json read it. TODO(exact): cars' are the constants here.
pub(super) fn px_body(body: &rsf_physics::rigid::body::Body, frame: Option<&RideFrame>) -> rsf_physx::Body {
    let inertia = body.inertia();
    let mut out = rsf_physx::Body {
        mass: body.physx_mass(),
        inertia: [inertia.x, inertia.y, inertia.z],
        com_pose: pose7(body.cmass),
        linear_damping: 0.25,
        angular_damping: 1.5,
        // physics.sleepthreshold (no script sets it)
        sleep_threshold: 0.01,
        stabilization_threshold: 0.01,
        pos_iters: 3,
        vel_iters: 1,
        body_flags: 0,
        wake_counter: 0.4,
        ..rsf_physx::Body::kinematic()
    };
    if let Some(f) = frame {
        (out.linear_damping, out.angular_damping, out.sleep_threshold) = (f.drag, f.angular_drag, f.sleep_threshold);
        (out.max_angular_velocity, out.pos_iters, out.vel_iters) = (f.max_angular_velocity, f.pos_iters, f.vel_iters);
    }
    out
}

/// `body`'s actor, on its raw frames.
pub(super) fn add_body(px: &mut rsf_physx::World, body: &rsf_physics::rigid::body::Body, shapes: &[rsf_physx::Shape], px_body: &rsf_physx::Body) -> Result<u32, String> {
    let id = px.add_dynamic(pose7(body.global_pose()), shapes, px_body)?;
    px.set_body2world(id, qp7(body.body2world), Some(qp7(body.cmass)));
    px.set_inverse_mass(id, body.inv_mass, [body.inv_inertia.x, body.inv_inertia.y, body.inv_inertia.z]);
    Ok(id)
}

pub(super) fn add(world: &mut World, e: Entity, (v, w): ([f32; 3], [f32; 3]), asleep: bool) -> Result<(), String> {
    let body = world.get::<Engine>(e).ok_or("no engine")?.0.car.body.clone();
    let info = crate::vehicle::car_px::fields(world, e).ok_or("no car fields")?;
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id).ok_or("no networkable")?;
    let d = world.get_resource::<crate::vehicle::conditionals::data::ModuleData>().ok_or("no module data")?;
    let ride = d.rides.get(&prefab).map(|r| (r.prefab.clone(), r.frame));
    let hinged = info.ram.is_some() || info.bike.as_ref().is_some_and(|b| b.has_sidecar);
    let hinge = d.rides.get(&prefab).filter(|_| hinged).and_then(|r| r.hinges.first().cloned());
    let bp = d.bodies.get(&prefab).cloned().or_else(|| ride.as_ref().map(|r| r.0.clone())).ok_or("no carbodies entry")?;
    let names: Vec<&str> = info.wheels.iter().map(|(_, n)| n.as_str()).collect();
    let rigs = wheel_rigs(&bp, &names).ok_or("wheel colliders missing")?;
    let root = hinge.as_ref().and_then(|h| rigs.iter().position(|r| car_door::carries(h, r))).unwrap_or(rigs.len());
    let ccd = super::rb_flags::authored_ccd(world, prefab, "");
    let heli = crate::vehicle::heli_px::has_wheels(world, e);
    let horse = world.get::<Engine>(e).is_some_and(|en| en.0.kind == rsf_vehicle::Kind::Horse);
    let car_shapes = actor_shapes(world, e, &body);
    let shapes = car_shapes.shapes();
    let chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return Err("no scene".into()) };
    let mask = s.collides[usize::from(rigs[0].layer) & 31];
    let wheels = vehicle_wheels(&chain, &rigs[..root], body.cmass.p, body.physx_mass(), mask).ok_or("sprung masses")?;
    let px_body = rsf_physx::Body { lin_vel: v, ang_vel: w, body_flags: ccd, ..px_body(&body, ride.as_ref().map(|r| &r.1)) };
    let id = add_body(&mut s.world, &body, &shapes, &px_body)?;
    if asleep {
        s.world.sleep(id);
    }
    let n = rigs.len();
    let mut sprung: Vec<f32> = wheels.iter().map(|w| w.sprung_mass).collect();
    let Some(mut veh) = s.world.vehicle(id, &wheels, 0, 0) else {
        s.world.remove_dynamic(id);
        return Err("vehicle setup failed".into());
    };
    if heli || horse {
        crate::vehicle::heli_px::authored_tyres(&mut veh, &rigs);
    }
    s.world.set_reports(id);
    let door = match hinge.map(|h| car_door::add(world, e, id, &h, &rigs[root..], asleep)) {
        Some(Err(why)) => {
            drop(veh);
            if let Some(mut s) = world.get_non_send_mut::<Scene>() {
                s.world.remove_dynamic(id);
            }
            return Err(why);
        }
        Some(Ok((door, own))) => {
            sprung.extend(own);
            Some(door)
        }
        None => None,
    };
    let pose: (rsf_physics::Vec3, rsf_physics::Vec3) = world.get::<Transform>(e).map(|t| (t.position.into(), t.rotation.into())).unwrap_or_default();
    let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    tracing::info!("physx-car-add uid {uid} body-vs-transform {:.4} m asleep {asleep}", (body.global_pose().p - pose.0).length());
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return Err("no scene".into()) };
    if car_trace::on() {
        car_trace::setup(uid, &wheels);
        car_trace::shapes(uid, &body);
    }
    s.cars.push(CarPx { e, uid, id,veh, rigs, hits: vec![WheelOut { in_air: 1, ..Default::default() }; n], controls: vec![(0.0, 0.0, 0.0); n], enabled: vec![true; n], sprung, shapes: body.shapes, pose, start: pose, lock: 0, kinematic: false, ids: Vec::new(), door, touches: Vec::new() });
    if crate::vehicle::modular_car::lift_hold::is_kinematic(world, e) {
        super::car_hold::set_kinematic(world, e, true);
    }
    actor_pose::ensure_position_tick(world, e, prefab);
    Ok(())
}

/// A Transform assigned since the last write-back teleports its actor (`actor_pose::moved`).
pub fn follow_transforms(world: &mut World) {
    let actors: Vec<_> = world.get_non_send::<Scene>().map(|s| s.cars.iter().map(|c| (c.e, c.pose)).collect()).unwrap_or_default();
    let moved = actor_pose::moved(world, &actors);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, cars, .. } = &mut *s;
    let mut doors = Vec::new();
    for (c, m) in cars.iter_mut().zip(moved) {
        if let Some((pose, at)) = m {
            px.set_body_pose(c.id, at, true);
            c.pose = pose;
            doors.extend(c.door.is_some().then_some(c.e));
        }
    }
    doors.into_iter().for_each(|e| car_door::follow_transform(world, e));
}

/// Awake cars' poses into their Transforms and `Car::body`.
pub fn write_back(world: &mut World) {
    let states: Vec<(usize, Entity, rsf_physx::State, bool)> =
        world.get_non_send::<Scene>().map(|s| s.cars.iter().enumerate().map(|(i, c)| (i, c.e, s.world.state(c.id), c.kinematic)).collect()).unwrap_or_default();
    for (i, e, st, kinematic) in states {
        let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
        let p = rsf_physics::v3(st.p[0], st.p[1], st.p[2]);
        if let Some(mut en) = world.get_mut::<Engine>(e) {
            let b = &mut en.0.car.body;
            b.set_global_pose(Pose { q, p });
            b.lin_vel = rsf_physics::v3(st.v[0], st.v[1], st.v[2]);
            b.ang_vel = rsf_physics::v3(st.w[0], st.w[1], st.w[2]);
        }
        // a kinematic body follows its Transform, never the other way
        if kinematic || st.sleeping == 1 {
            continue;
        }
        if let Some(pose) = actor_pose::write(world, e, p, q)
            && let Some(mut s) = world.get_non_send_mut::<Scene>()
        {
            s.cars[i].pose = pose;
        }
        car_door::write_back(world, e);
    }
}

/// `f` on `e`'s actor and vehicle, if the scene holds it.
pub fn with_car<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut rsf_physx::World, &mut CarPx) -> R) -> Option<R> {
    let mut s = world.get_non_send_mut::<Scene>()?;
    let Scene { world: px, cars, .. } = &mut *s;
    let c = cars.iter_mut().find(|c| c.e == e)?;
    Some(f(px, c))
}

/// `e`'s actor state, if the scene holds it.
pub fn state(world: &World, e: Entity) -> Option<rsf_physx::State> {
    let s = world.get_non_send::<Scene>()?;
    s.cars.iter().find(|c| c.e == e).map(|c| s.world.state(c.id))
}

/// Where `e` joined the scene (position, euler rotation), if it holds it.
pub fn start(world: &World, e: Entity) -> Option<(rsf_physics::Vec3, [f32; 3])> {
    world.get_non_send::<Scene>()?.cars.iter().find(|c| c.e == e).map(|c| (c.start.0, [c.start.1.x, c.start.1.y, c.start.1.z]))
}

/// The wanted cars' positions, for the cells around them.
pub fn positions(world: &mut World) -> Vec<rsf_physics::Vec3> {
    wanted(world).into_iter().filter_map(|e| world.get::<Transform>(e).map(|t| t.position.into())).collect()
}
