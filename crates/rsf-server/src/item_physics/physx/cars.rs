//! Modular cars as PhysX bodies driving a PxVehicleNoDrive: the actor from `Car::body` (shapes, mass frame, raw
//! body frames: docs/physics/PHYSICS.md § Semantics), the vehicle update before each scene step, poses back into the
//! car's Transform and `Car::body`. CarPhysics' side: vehicle/car_px.rs; research/vehicles/wheelcollider.md.
//! TODO(exact): constraint steps ≤ 512 ulp (wheelcollider.md § Open); statics use the dropped-item layer row.

use bevy_ecs::prelude::*;
use rsf_physics::rigid::closest::Pose;
use rsf_physx::vehicle::{Vehicle, WheelOut};

use super::Scene;
use super::car_shapes::{WheelRig, actor_shapes, vehicle_wheels, wheel_rigs};
use crate::entity::bounds::StoredRotation;
use crate::entity::{Networkable, Transform};
use crate::vehicle::engine::Engine;

/// One simulated car.
pub struct CarPx {
    pub e: Entity,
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
    shapes: Vec<Vec<u32>>,
    /// The pose last written back: a Transform moved elsewhere teleports the actor.
    pose: (rsf_physics::Vec3, rsf_physics::Vec3),
    /// Where it joined: a replay's static-car baseline (`vehicle::car_px::reference`).
    pub start: (rsf_physics::Vec3, rsf_physics::Vec3),
}

fn is_car(world: &World, e: Entity) -> bool {
    world.get::<Engine>(e).is_some_and(|en| en.0.kind == rsf_vehicle::Kind::ModularCar && en.0.car.live_body && !en.0.car.body.shapes.is_empty())
        && world.get::<crate::weapons::world_object::Parented>(e).is_none()
}

/// Cars the scene should hold.
pub fn wanted(world: &mut World) -> Vec<Entity> {
    let mut q = world.query_filtered::<Entity, With<Engine>>();
    let all: Vec<Entity> = q.iter(world).collect();
    all.into_iter().filter(|&e| is_car(world, e)).collect()
}

fn pose7(p: Pose) -> [f32; 7] {
    [p.p.x, p.p.y, p.p.z, p.q.x, p.q.y, p.q.z, p.q.w]
}

fn qp7(p: Pose) -> [f32; 7] {
    [p.q.x, p.q.y, p.q.z, p.q.w, p.p.x, p.p.y, p.p.z]
}

/// Cars gone or rebuilt leave the scene; wanted ones not in it join (velocities kept across a rebuild).
pub fn sync(world: &mut World) {
    let want = wanted(world);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let mut kept_vel = Vec::new();
    let mut cars = std::mem::take(&mut s.cars);
    cars.retain(|c| {
        let keep = want.contains(&c.e);
        if !keep {
            s.world.remove_dynamic(c.id);
        }
        keep
    });
    s.cars = cars;
    for e in want {
        let shapes = world.get::<Engine>(e).map(|en| en.0.car.body.shapes.clone()).unwrap_or_default();
        let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
        if let Some(i) = s.cars.iter().position(|c| c.e == e) {
            if s.cars[i].shapes == shapes {
                continue;
            }
            let old = s.cars.remove(i);
            let st = s.world.state(old.id);
            s.world.remove_dynamic(old.id);
            kept_vel.push((e, st.v, st.w, st.sleeping == 1));
        }
        let kept = kept_vel.iter().find(|k| k.0 == e);
        let vel = kept.map_or(([0.0; 3], [0.0; 3]), |k| (k.1, k.2));
        let asleep = kept.map_or_else(|| saved_asleep(world, e), |k| k.3);
        if let Err(why) = add(world, e, vel, asleep) {
            tracing::debug!("physx car: {why}");
        }
    }
}

/// A live snapshot's car vanilla had at rest: `Reserved7` is ModularCar.DetermineIfStationary (the body's pose
/// unchanged over the last step), the save's only trace of `IsSleeping`; a booted save's bodies start awake.
fn saved_asleep(world: &World, e: Entity) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) && crate::base::flags::has(world, e, crate::base::flags::RESERVED7)
}

fn add(world: &mut World, e: Entity, (v, w): ([f32; 3], [f32; 3]), asleep: bool) -> Result<(), String> {
    let body = world.get::<Engine>(e).ok_or("no engine")?.0.car.body.clone();
    let info = crate::vehicle::car_px::fields(world, e).ok_or("no car fields")?;
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id).ok_or("no networkable")?;
    let bp = world.get_resource::<crate::vehicle::conditionals::data::ModuleData>().and_then(|d| d.bodies.get(&prefab).cloned()).ok_or("no carbodies entry")?;
    let names: Vec<&str> = info.wheels.iter().map(|(_, n)| n.as_str()).collect();
    let rigs = wheel_rigs(&bp, &names).ok_or("wheel colliders missing")?;
    let (shapes, _verts) = actor_shapes(world, e, &body);
    let chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return Err("no scene".into()) };
    let mask = s.collides[usize::from(rigs[0].layer) & 31];
    let wheels = vehicle_wheels(&chain, &rigs, body.cmass.p, body.mass, mask).ok_or("sprung masses")?;
    // TODO(exact): PhysX keeps the inverse; 1/(1/x) can miss Unity's word
    let inertia = [body.inv_inertia.x, body.inv_inertia.y, body.inv_inertia.z].map(|x| if x == 0.0 { 0.0 } else { 1.0 / x });
    let px_body = rsf_physx::Body {
        mass: body.mass,
        inertia,
        com_pose: pose7(body.cmass),
        linear_damping: 0.25,
        angular_damping: 1.5,
        sleep_threshold: 0.005,
        stabilization_threshold: 0.01,
        pos_iters: 3,
        vel_iters: 1,
        body_flags: 0,
        lin_vel: v,
        ang_vel: w,
        wake_counter: 0.4,
        ..rsf_physx::Body::kinematic()
    };
    let id = s.world.add_dynamic(pose7(body.global_pose()), &shapes, &px_body)?;
    s.world.set_body2world(id, qp7(body.body2world), Some(qp7(body.cmass)));
    if asleep {
        s.world.sleep(id);
    }
    let n = wheels.len();
    let sprung = wheels.iter().map(|w| w.sprung_mass).collect();
    let Some(veh) = s.world.vehicle(id, &wheels, 0, 0) else {
        s.world.remove_dynamic(id);
        return Err("vehicle setup failed".into());
    };
    let pose: (rsf_physics::Vec3, rsf_physics::Vec3) = world.get::<Transform>(e).map(|t| (t.position.into(), t.rotation.into())).unwrap_or_default();
    let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    tracing::info!("physx-car-add uid {uid} body-vs-transform {:.4} m asleep {asleep}", (body.global_pose().p - pose.0).length());
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return Err("no scene".into()) };
    s.cars.push(CarPx { e, id, veh, rigs, hits: vec![WheelOut { in_air: 1, ..Default::default() }; n], controls: vec![(0.0, 0.0, 0.0); n], enabled: vec![true; n], sprung, shapes: body.shapes, pose, start: pose });
    // BaseEntity.NetworkPositionTick: a syncPosition body's repeating invoke
    if world.get::<crate::item_physics::net_position::PositionTick>(e).is_none() {
        let tick = world.resource::<crate::truth::Prefabs>().get(prefab).and_then(|i| i.position_tick);
        let (rate, fixed) = tick.unwrap_or((crate::item_physics::net_position::RATE, false));
        crate::item_physics::net_position::start_with(world, e, rate, fixed);
    }
    Ok(())
}

/// A Transform assigned since the last write-back teleports its actor (Unity's transform sync).
pub fn follow_transforms(world: &mut World) {
    let cars: Vec<Entity> = world.get_non_send::<Scene>().map(|s| s.cars.iter().map(|c| c.e).collect()).unwrap_or_default();
    let now: Vec<Option<((rsf_physics::Vec3, rsf_physics::Vec3), rsf_physics::Quat)>> = cars
        .iter()
        .map(|&e| world.get::<Transform>(e).map(|t| ((t.position.into(), t.rotation.into()), crate::entity::bounds::rotation_of(world, e))))
        .collect();
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, cars, .. } = &mut *s;
    for (c, now) in cars.iter_mut().zip(now) {
        let Some((pose, q)) = now else { continue };
        if pose != c.pose {
            px.set_body_pose(c.id, [pose.0.x, pose.0.y, pose.0.z, q.x, q.y, q.z, q.w], true);
            c.pose = pose;
        }
    }
}

/// Each car's suspension raycasts and PxVehicleUpdates (Unity's, before the scene simulates).
pub fn vehicle_updates(world: &mut World, dt: f32) {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, cars, .. } = &mut *s;
    for c in cars.iter_mut() {
        if !c.enabled.iter().any(|&on| on) {
            c.hits.iter_mut().for_each(|h| h.in_air = 1);
            continue;
        }
        let rad: Vec<(f32, f32, f32)> = c.controls.iter().map(|&(m, b, st)| (m, b, st.to_radians())).collect();
        c.veh.controls(&rad);
        let (_, out) = px.vehicle_step(&mut c.veh, dt, [0.0, -9.81, 0.0], None);
        c.hits = out;
    }
}

/// Awake cars' poses into their Transforms and `Car::body`.
pub fn write_back(world: &mut World) {
    let states: Vec<(usize, Entity, rsf_physx::State)> =
        world.get_non_send::<Scene>().map(|s| s.cars.iter().enumerate().map(|(i, c)| (i, c.e, s.world.state(c.id))).collect()).unwrap_or_default();
    for (i, e, st) in states {
        let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
        let p = rsf_physics::v3(st.p[0], st.p[1], st.p[2]);
        if let Some(mut en) = world.get_mut::<Engine>(e) {
            let b = &mut en.0.car.body;
            b.set_global_pose(Pose { q, p });
            b.lin_vel = rsf_physics::v3(st.v[0], st.v[1], st.v[2]);
            b.ang_vel = rsf_physics::v3(st.w[0], st.w[1], st.w[2]);
        }
        if st.sleeping == 1 {
            continue;
        }
        let stored = StoredRotation::new(q);
        let pos = crate::math::Vec3::new(p.x, p.y, p.z);
        let moved = world.get::<Transform>(e).is_some_and(|t| t.position != pos || t.rotation != stored.euler);
        if !moved {
            continue;
        }
        if let Some(mut tf) = world.get_mut::<Transform>(e) {
            tf.position = pos;
            tf.rotation = stored.euler;
        }
        world.entity_mut(e).insert(stored);
        if let Some(mut tick) = world.get_mut::<crate::item_physics::net_position::PositionTick>(e) {
            tick.changed = true;
        }
        if let Some(mut s) = world.get_non_send_mut::<Scene>() {
            s.cars[i].pose = (pos.into(), stored.euler.into());
        }
        crate::entity::colliders::move_colliders(world, e);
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
