//! `FishingBobber`: its flight from the rod to the water.
//! TODO(exact): its Rigidbody and `Buoyancy.Cycle` after the flight (vanilla bobs: an `EntityPosition` each 0.1 s tick);
//! ours rests at the target. `item_physics::physx::buoyancy_cycle` has the cycle, for boats only (`boat::held`).
//! TODO(exact): `BuoyancyPoint.Start`'s `Random.Range(0, 20)` at the bobber's first frame.
//! TODO: `ServerMovementUpdate` (the fight).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::{UP, fishing_mut};
use crate::deployable::ctx::now;
use crate::entity::bounds::rotation_of;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::kill::BOBBER_TIME_OUT;
use crate::entity::invoke_lockstep::{cancel, invoke, invoke_repeating, rearm};
use crate::item_physics::{net_position, pose_write};
use crate::math::unity::{add_v, lerp_v, look_rotation, scale_v};
use crate::truth::Prefabs;

const PREFAB: &str = "assets/prefabs/tools/fishing rod/bobber/bobber.entity.prefab";
const FLIGHT: f32 = 0.8;
const MAX_DURATION: f32 = 150.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Cast {
    from: Vec3,
    to: Vec3,
    /// `initialCastTime`
    at: f32,
}

/// `CreateEntity`, `transform.forward`, `Spawn` and `InitialiseBobber`.
pub fn spawn(world: &mut World, _player: Entity, from: Vec3, forward: Vec3, to: Vec3) -> Option<Entity> {
    let Some(prefab) = world.resource::<Prefabs>().id_of(PREFAB) else {
        tracing::error!("fishing: no prefab {PREFAB}");
        return None;
    };
    let at = crate::math::Vec3::new(from.x, from.y, from.z);
    let e = crate::entity::spawn::create_entity_rotated(world, prefab, at, look_rotation(forward, UP))?;
    net_position::start_synced(world, e);
    initialise(world, e, from, to);
    Some(e)
}

/// port: FishingBobber.InitialiseBobber — TODO: `initialDirection`, which only the fight reads.
#[crate::probe::hit]
fn initialise(world: &mut World, e: Entity, from: Vec3, to: Vec3) {
    let at = now(world);
    fishing_mut(world).casts.insert(e, Cast { from, to, at });
    invoke_repeating(world, e, Invoke::ProcessInitialCast, 0.0, 0.0);
    invoke(world, e, Invoke::Kill(BOBBER_TIME_OUT), MAX_DURATION);
}

/// port: FishingBobber.ProcessInitialCast
#[crate::probe::hit]
pub fn process_initial_cast(world: &mut World, e: Entity) {
    let Some(c) = fishing_mut(world).casts.get(&e).copied() else { return };
    let since = now(world) - c.at;
    if since > FLIGHT {
        place(world, e, c.to);
        cancel(world, e, Invoke::ProcessInitialCast);
        fishing_mut(world).casts.remove(&e);
        return;
    }
    rearm(world, e, Invoke::ProcessInitialCast, 0.0);
    let t = since / FLIGHT;
    let top = add_v(lerp_v(c.from, c.to, 0.5), scale_v(UP, 1.5));
    place(world, e, lerp_v(lerp_v(c.from, top, t), lerp_v(top, c.to, t), t));
}

fn place(world: &mut World, e: Entity, p: Vec3) {
    let q = rotation_of(world, e);
    pose_write::write(world, e, p, q);
}

pub fn kill(world: &mut World, e: Entity) {
    fishing_mut(world).casts.remove(&e);
    crate::entity::kill::kill(world, e);
}
