//! Non-car vehicles' Rigidbodies as dynamic PhysX actors (physx mode): a prefab with a vehiclebodies.json record
//! (vehicle/conditionals/ride_bodies.rs) is its entity_actors compound with vanilla's post-ServerInit mass frame,
//! joining asleep when a live save had it at rest; poses written back each step. research/vehicles/vehicle-bodies.md.
//! Rides with WheelColliders are `cars`' (minicopter, scrap heli: vehicle/heli_px.rs, horse: vehicle/horse_px.rs, their
//! forces too).
//! TODO(exact): `Reserved7` still comes from the sleep model.

use bevy_ecs::prelude::*;
use rsf_physx::Body;

use super::actor_pose::{self, Pose};
use super::Scene;
use crate::entity::Networkable;
use crate::vehicle::conditionals::ride_bodies::RideFrame;

pub struct RidePx {
    pub e: Entity,
    pub id: u32,
    /// The pose last written back: a Transform moved elsewhere teleports the actor.
    pose: Pose,
}

fn frame(world: &World, e: Entity) -> Option<RideFrame> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let ride = world.get_resource::<crate::vehicle::conditionals::data::ModuleData>()?.rides.get(&prefab)?;
    (!ride.has_wheels()).then_some(ride.frame)
}

/// `Rigidbody.mass`
pub(super) fn mass(world: &World, e: Entity) -> Option<f32> {
    Some(frame(world, e)?.mass)
}

/// `Rigidbody.linearDamping`
pub(super) fn drag(world: &World, e: Entity) -> Option<f32> {
    Some(frame(world, e)?.drag)
}

/// Whether `e` is a simulated ride (its colliders are its actor's, not entity_actors'); one whose actor failed stays
/// kinematic.
pub fn is_ride(world: &World, e: Entity) -> bool {
    // off by default: contact outcomes diverge, so the replay-pinned kinematic actor scores better (research/car-sim-handover.md)
    world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.physx_rides)
        && crate::deployable::ctx::is(world, e, "PlayerHelicopter")
        && frame(world, e).is_some()
        && world.get::<crate::weapons::world_object::Parented>(e).is_none()
        && !world.get_non_send::<Scene>().is_some_and(|s| s.rides_failed.contains(&e))
}

/// Rides the scene should hold.
pub fn wanted(world: &mut World) -> Vec<Entity> {
    let mut q = world.query_filtered::<Entity, With<Networkable>>();
    let all: Vec<Entity> = q.iter(world).collect();
    all.into_iter().filter(|&e| is_ride(world, e)).collect()
}

pub(super) fn body(f: &RideFrame) -> Body {
    let (c, r) = (f.centre_of_mass, f.inertia_rotation);
    Body {
        mass: f.mass,
        inertia: [f.inertia.x, f.inertia.y, f.inertia.z],
        com_pose: [c.x, c.y, c.z, r.x, r.y, r.z, r.w],
        linear_damping: f.drag,
        angular_damping: f.angular_drag,
        sleep_threshold: f.sleep_threshold,
        stabilization_threshold: 0.01,
        max_angular_velocity: f.max_angular_velocity,
        max_depenetration_velocity: 10.0,
        pos_iters: f.pos_iters,
        vel_iters: f.vel_iters,
        body_flags: 0,
        lin_vel: [0.0; 3],
        ang_vel: [0.0; 3],
        wake_counter: 0.4,
        compute_mass: 0,
        frozen: 0,
    }
}

/// Rides gone leave the scene; wanted ones not in it join.
pub fn sync(world: &mut World) {
    let want = wanted(world);
    let new: Vec<Entity> = {
        let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
        let Scene { world: px, rides, .. } = &mut *s;
        rides.retain(|r| {
            let keep = want.contains(&r.e);
            if !keep {
                px.remove_dynamic(r.id);
            }
            keep
        });
        want.into_iter().filter(|e| !rides.iter().any(|r| r.e == *e)).collect()
    };
    for e in new {
        join(world, e);
    }
}

pub(super) fn join(world: &mut World, e: Entity) {
    if let Err(why) = add(world, e) {
        let (uid, prefab) = world.get::<Networkable>(e).map_or((0, 0), |n| (n.id.0, n.prefab_id));
        tracing::warn!("physx ride uid {uid} prefab {prefab}: {why}; kept kinematic");
        if let Some(mut s) = world.get_non_send_mut::<Scene>() {
            s.rides_failed.insert(e);
        }
    }
}

fn add(world: &mut World, e: Entity) -> Result<(), String> {
    let f = frame(world, e).ok_or("no frame")?;
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id).ok_or("no networkable")?;
    let pose = actor_pose::transform_pose(world, e).ok_or("no transform")?;
    let q = crate::entity::bounds::rotation_of(world, e);
    let scale = crate::entity::bounds::scale_of(world, e);
    let asleep = actor_pose::saved_asleep(world, e);
    let what = super::cells::Parts::of(world, e, prefab);
    let body = Body { body_flags: super::rb_flags::authored_ccd(world, prefab, ""), ..body(&f) };
    {
        let mut s = world.get_non_send_mut::<Scene>().ok_or("no scene")?;
        let Scene { world: px, cells, rides, .. } = &mut *s;
        // every collider: the body rests on Vehicle World parts dropped items never touch
        let parts = cells.compound(&what,(pose.0, q, scale), u32::MAX).ok_or("no kept part")?;
        let at = [pose.0.x, pose.0.y, pose.0.z, q.x, q.y, q.z, q.w];
        let id = px.add_dynamic(at, &rsf_physx::dropped::body_shapes(&parts), &body).map_err(|why| why.to_string())?;
        px.set_reports(id);
        if asleep {
            px.sleep(id);
        }
        rides.push(RidePx { e, id, pose });
    }
    let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    tracing::info!("physx-ride-add uid {uid} prefab {prefab} asleep {asleep}");
    actor_pose::ensure_position_tick(world, e, prefab);
    Ok(())
}

/// A Transform assigned since the last write-back teleports its actor (`actor_pose::moved`).
pub fn follow_transforms(world: &mut World) {
    let actors: Vec<_> = world.get_non_send::<Scene>().map(|s| s.rides.iter().map(|r| (r.e, r.pose)).collect()).unwrap_or_default();
    let moved = actor_pose::moved(world, &actors);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, rides, .. } = &mut *s;
    for (r, m) in rides.iter_mut().zip(moved) {
        if let Some((pose, at)) = m {
            px.set_body_pose(r.id, at, true);
            r.pose = pose;
        }
    }
}

/// Awake rides' poses into their Transforms.
pub fn write_back(world: &mut World) {
    let states: Vec<(usize, Entity, rsf_physx::State)> =
        world.get_non_send::<Scene>().map(|s| s.rides.iter().enumerate().map(|(i, r)| (i, r.e, s.world.state(r.id))).collect()).unwrap_or_default();
    for (i, e, st) in states {
        if st.sleeping == 1 {
            continue;
        }
        let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
        let p = rsf_physics::v3(st.p[0], st.p[1], st.p[2]);
        if let Some(pose) = actor_pose::write(world, e, p, q)
            && let Some(mut s) = world.get_non_send_mut::<Scene>()
        {
            s.rides[i].pose = pose;
        }
    }
}

/// The wanted rides' positions, for the cells around them.
pub fn positions(world: &mut World) -> Vec<rsf_physics::Vec3> {
    wanted(world).into_iter().filter_map(|e| actor_pose::transform_pose(world, e).map(|p| p.0)).collect()
}
