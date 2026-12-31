//! `HotAirBalloon.UpdateIsGrounded` (3 ± 0.2 s): an overlap sphere at the balloon's
//! `groundSample` (truth components.json `BalloonNodes`), and `CheckGlobal` — broadcast globally
//! while on, `Reserved1`/`Reserved2`, or airborne. See docs/server/VEHICLES.md § Boats and balloons.

use bevy_ecs::prelude::*;

use crate::base::flags;
use crate::entity::invoke_handler::invoke_randomized;
use crate::physics::Physics;
use rsf_vehicle::Kind;

pub const UPDATE: &str = "HotAirBalloon.UpdateIsGrounded";
const RADIUS: f32 = 1.25;
const MASK: i32 = 1_218_511_105;

/// The balloon's `grounded` field (false until the first `UpdateIsGrounded`).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Grounded(pub bool);

fn is_balloon(world: &World, e: Entity) -> bool {
    world.get::<super::engine::Engine>(e).is_some_and(|en| en.0.kind == Kind::Balloon)
}

/// port: HotAirBalloon.ServerInit's `InvokeRandomized(UpdateIsGrounded, 0, 3, 0.2)` for a fresh
/// balloon (a loaded one's: lockstep's start table). A loaded balloon starts grounded in its cell
/// until its first test: a window's save is a live snapshot, and the colliders it rests on load
/// after it.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !is_balloon(world, e) {
        return;
    }
    if world.get::<crate::entity::saved::Restored>(e).is_some() {
        world.entity_mut(e).insert(Grounded(true));
    } else {
        world.entity_mut(e).insert(Grounded(false));
        invoke_randomized(world, e, UPDATE, 0.0, 3.0, 0.2);
    }
}

/// `groundSample.transform.position`.
fn ground_sample(world: &World, e: Entity) -> rsf_physics::Vec3 {
    let (root, q) = crate::entity::bounds::world_frame(world, e);
    let pose = super::prefab(world, e).and_then(|i| i.components.named_poses.iter().find(|(k, _)| k == "groundSample").and_then(|(_, v)| v.first().copied()));
    pose.map_or(root, |(p, _)| root + q.rotate(p))
}

/// port: HotAirBalloon.UpdateIsGrounded — `GamePhysics.OverlapSphere` (triggers ignored).
#[crate::probe::hit]
pub fn update_is_grounded(world: &mut World, e: Entity) {
    let at = ground_sample(world, e);
    let mut hits = Vec::new();
    world.resource::<Physics>().world.overlap_sphere(at, RADIUS, &rsf_physics::QueryFilter::mask(MASK), &mut hits);
    world.entity_mut(e).insert(Grounded(!hits.is_empty()));
    let f = flags::get(world, e);
    check_global(world, e, f);
}

/// port: HotAirBalloon.OnFlagsChanged's server `CheckGlobal(next)` (the kinematic switch is the
/// body's).
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, new: i32) {
    // from ServerInit on: a loading record's restored flags must not switch its group
    if is_balloon(world, e) && world.get::<Grounded>(e).is_some() {
        check_global(world, e, new);
    }
}

/// port: HotAirBalloon.Save
/// Only `velocity = myRigidbody.linearVelocity`: its PhysX body's, else that of a balloon its pinned track drives
/// (`vehicle::track`): the last step's velocity, zero at rest (a sleeping body's).
#[crate::probe::hit]
pub fn save_velocity(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    #[cfg(feature = "physx")]
    if is_balloon(world, e)
        && let Some((v, _)) = crate::item_physics::physx::push::motion(world, e)
    {
        let h = msg.hot_air_balloon.get_or_insert_with(Default::default);
        h.velocity = rsf_proto::generated::unityengine::Vector3 { x: v.x, y: v.y, z: v.z };
        return;
    }
    let (Some(t), Some(h)) = (world.get::<super::track::Track>(e), msg.hot_air_balloon.as_mut()) else { return };
    let mut v = t.velocity().unwrap_or_default();
    // PhysX sleep: ½|v|² (mass-normalised) < sleepThreshold (physics.sleepthreshold 0.01) zeroes a body's velocity
    if 0.5 * (v.x * v.x + v.y * v.y + v.z * v.z) < 0.01 {
        v = rsf_physics::Vec3::default();
    }
    h.velocity = rsf_proto::generated::unityengine::Vector3 { x: v.x, y: v.y, z: v.z };
}

/// port: HotAirBalloon.CheckGlobal
#[crate::probe::hit]
fn check_global(world: &mut World, e: Entity, f: i32) {
    // the fuel-off that ends `On`'s global broadcast is FixedUpdate's
    if crate::determinism::start::off_fixed_grid(world) {
        return;
    }
    let grounded = world.get::<Grounded>(e).is_some_and(|g| g.0);
    let wants = f & (flags::ON | flags::RESERVED1 | flags::RESERVED2) != 0 || !grounded;
    crate::entity::regroup::enable_global_broadcast(world, e, wants);
}
