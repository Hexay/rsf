//! Stand-ins for the wheeled vehicles ours doesn't simulate: horses, sidecar bikes, magnet cranes. Their sticky-tyre
//! constraints share solver blocks with the simulated cars', and a block short of a member is solved one by one, which
//! rounds differently. Each is a body without shapes at its entity's pose, carrying the entity's own wheels as a
//! PxVehicle, so PhysX itself decides whether the constraint has rows; its constraint ids are `wheel_ids`'. Only its
//! presence reaches the other lanes (rsf-physx given_ids.rs), and nothing of it is read back: the entity never moves by
//! it. The vehicle's one RigidSim id is its kinematic actor's (`entity_actors`); the stand-in's is a reserved one.
//! TODO(exact): simulate RidableHorse, Motorbike_Sidecar and MagnetCrane themselves. Until then one that is driven or
//! moves has no stand-in, as its real speed isn't known: its lane is missing from the block it would share.

use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use rsf_physx::given_ids::Row;
use rsf_physx::ids::UNFORCED_BASE;
use rsf_physx::vehicle::Vehicle;
use rsf_vehicle::Kind;

use super::car_shapes::{WheelRig, vehicle_wheels, wheel_rigs};
use super::{Scene, rides};
use crate::entity::Networkable;
use crate::vehicle::base_vehicle;
use crate::vehicle::conditionals::body_data::BodyShape;
use crate::vehicle::conditionals::data::ModuleData;
use crate::vehicle::engine::Engine;

/// CarPhysics.SLEEP_SPEED and SLEEP_DELAY.
const SLEEP_SPEED: f32 = 0.25;
const SLEEP_DELAY: f64 = 10.0;

/// Gotcha: the constraints before the body they hold (`leave`).
struct StandIn {
    veh: Vehicle,
    joints: Vec<Row>,
    body: u32,
    ids: Vec<u32>,
}

#[derive(Default)]
pub struct StandIns {
    of: EntityHashMap<StandIn>,
    /// Those whose CarPhysics doesn't run.
    rest: EntityHashMap<Rest>,
}

/// CarPhysics' `lastMovingTime`, and whether its last step put the body to sleep.
struct Rest {
    last_moving: f32,
    asleep: bool,
}

impl Rest {
    fn step(&mut self, now: f32, moving: bool, can_sleep: bool) -> bool {
        if moving {
            self.last_moving = now;
        }
        self.asleep = can_sleep && f64::from(now) > f64::from(self.last_moving) + SLEEP_DELAY;
        self.asleep
    }
}

impl StandIns {
    fn leave(&mut self, px: &mut rsf_physx::World, e: Entity) {
        if let Some(StandIn { veh, joints, body, .. }) = self.of.remove(&e) {
            drop((veh, joints));
            px.remove_dynamic(body);
        }
    }
}

/// CarPhysics.FixedUpdate's sleep branch: 10 s without a driver or a move, and the wheels go off.
pub(super) fn parked(world: &mut World, e: Entity) -> bool {
    let can_sleep = crate::vehicle::car_px::fields(world, e).is_some_and(|f| f.settings.can_sleep);
    let now = crate::determinism::start::time(world);
    let driven = base_vehicle::get_driver(world, e).is_some();
    let moving = driven || base_vehicle::local_velocity_server(world, e).length() > SLEEP_SPEED;
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return false };
    s.stand_ins.rest.entry(e).or_insert(Rest { last_moving: now, asleep: false }).step(now, moving, can_sleep && !driven)
}

/// Whether [`parked`] last put `e`'s body to sleep: `rigidBody.IsSleeping()` until its next CarPhysics step.
pub fn asleep(world: &World, e: Entity) -> bool {
    world.get_non_send::<Scene>().and_then(|s| s.stand_ins.rest.get(&e).map(|r| r.asleep)).unwrap_or(false)
}

/// (motor, brake) as the scripts leave them at rest: RidableHorse.ApplyHandBrake, else CarPhysics' parked branch.
fn torques(kind: Kind) -> (f32, f32) {
    match kind {
        Kind::Horse => (0.0, 10000.0),
        _ => (1e-5, 10000.0),
    }
}

pub(super) struct Wanted {
    pub(super) e: Entity,
    kind: Kind,
    ids: Vec<u32>,
    joints: Vec<u32>,
}

pub(super) fn wanted(world: &mut World) -> Vec<Wanted> {
    let Some(s) = world.get_non_send::<Scene>() else { return Vec::new() };
    let holders: Vec<Wanted> = s
        .wheel_ids
        .holders()
        .into_iter()
        .filter(|&e| !s.cars.iter().any(|c| c.e == e))
        .filter_map(|e| {
            let kind = world.get::<Engine>(e)?.0.kind;
            let ids = s.wheel_ids.root(e)?.to_vec();
            matches!(kind, Kind::Horse | Kind::Crane | Kind::Bike).then(|| Wanted { e, kind, ids, joints: s.wheel_ids.joints(e).to_vec() })
        })
        .collect();
    let resting = |w: &Wanted, world: &mut World| {
        base_vehicle::local_velocity_server(world, w.e) == rsf_physics::Vec3::ZERO && base_vehicle::get_driver(world, w.e).is_none()
    };
    holders.into_iter().filter(|w| resting(w, world)).collect()
}

/// Before the scene steps: each stand-in at rest at its entity's pose, its wheels updated.
pub fn update(world: &mut World, dt: f32) {
    let want = wanted(world);
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        let Scene { world: px, stand_ins, wheel_ids, .. } = &mut *s;
        let stale: Vec<Entity> = stand_ins.of.iter().filter(|(e, i)| !want.iter().any(|w| w.e == **e && w.ids == i.ids)).map(|(e, _)| *e).collect();
        stale.into_iter().for_each(|e| stand_ins.leave(px, e));
        stand_ins.rest.retain(|e, _| wheel_ids.holds(*e));
    }
    for w in want {
        if world.get_non_send::<Scene>().is_some_and(|s| !s.stand_ins.of.contains_key(&w.e)) && add(world, &w).is_none() {
            continue;
        }
        let Some(at) = super::actor_pose::pose_of(world, w.e) else { continue };
        let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
        let Scene { world: px, stand_ins, cells, .. } = &mut *s;
        let Some(i) = stand_ins.of.get_mut(&w.e) else { continue };
        px.set_body_pose(i.body, at, true);
        px.set_velocity(i.body, [0.0; 3], [0.0; 3]);
        if let Some(own) = cells.kinematic_of(w.e) {
            px.vehicle_pass(i.body, own);
        }
        let (motor, brake) = torques(w.kind);
        i.veh.controls(&vec![(motor, brake, 0.0); i.veh.wheels()]);
        px.vehicle_step(&mut i.veh, dt, [0.0, -9.81, 0.0], None);
    }
}

pub(super) fn add(world: &mut World, w: &Wanted) -> Option<()> {
    let prefab = world.get::<Networkable>(w.e)?.prefab_id;
    let ride = world.get_resource::<ModuleData>()?.rides.get(&prefab)?;
    let on_root = |p: &str| !ride.child_bodies.iter().any(|b| p.starts_with(&format!("{b}/")));
    let names: Vec<&str> = ride
        .prefab
        .colliders
        .iter()
        .filter(|c| c.shape == BodyShape::Wheel && on_root(&c.path))
        .filter_map(|c| c.path.rsplit('/').next())
        .collect();
    let rigs: Vec<WheelRig> = wheel_rigs(&ride.prefab, &names)?;
    let (frame, body) = (ride.frame, rides::body(&ride.frame));
    let chain = crate::vehicle::ballista::pose::entity_chain(world, w.e);
    let at = super::actor_pose::pose_of(world, w.e)?;
    let mut s = world.get_non_send_mut::<Scene>()?;
    let Scene { world: px, stand_ins, collides, .. } = &mut *s;
    let mask = collides[usize::from(rigs.first()?.layer) & 31];
    let wheels = vehicle_wheels(&chain, &rigs, frame.centre_of_mass, frame.mass, mask)?;
    px.reserve_rigid_id();
    let id = px.add_dynamic(at, &[], &body);
    px.rigid_base(UNFORCED_BASE);
    let id = id.ok()?;
    let Some(mut veh) = px.vehicle(id, &wheels, 0, 0) else {
        px.remove_dynamic(id);
        return None;
    };
    veh.set_constraint_ids(&w.ids);
    // a crane's joint holds a body at rest, outside the solver (wheelcollider.md § Constraint ids)
    let joints = if w.kind == Kind::Bike { w.joints.iter().filter_map(|&j| px.row(id, j)).collect() } else { Vec::new() };
    stand_ins.of.insert(w.e, StandIn { veh, joints, body: id, ids: w.ids.clone() });
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parked_bike_sleeps_past_ten_seconds() {
        let mut r = Rest { last_moving: 0.0625, asleep: false };
        assert!(!r.step(10.0625, false, true));
        assert!(r.step(10.125, false, true) && r.asleep);
        assert!(!r.step(10.1875, true, false) && !r.asleep, "a driver wakes it");
        assert!(!r.step(20.1875, false, true));
    }
}
