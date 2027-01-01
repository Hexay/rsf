//! The mine shafts' `Lift` (`cave_lift`): sent up by its button, down again `resetDelay` after it arrived. Its
//! animator is `DoorState::busy_until` over the measured clips (`truth::lift_clips`), which also move the bucket's
//! bone: its colliders ([`Bucket`]), the cabin's trigger child and whoever rides it.
//! TODO(exact): the bone between two recorded frames is linear.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, Trs};
use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::unity::transform::{Local, world_position, world_rotation};

use super::door_model::DoorState;
use super::flags::{self, BUSY, OPEN};
use super::gesture_door::DoorTimer;
use crate::deployable::Handler;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::invoke::Invoke;
use crate::entity::rpc_server::RpcError;
use crate::entity::{Networkable, invoke_lockstep, network, player_eyes};
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::truth::lift_clips::{Clip, LiftFields};
use crate::vehicle::mlrs::colliders::{Turn, place_turned};

/// `PlayerIsAtCabin`'s reach, squared.
const AT_CABIN: f32 = 9.0;

pub fn handler(key: &str) -> Option<Handler> {
    (key == "Lift.RPC_UseLift").then_some(rpc_use_lift)
}

fn fields(world: &World, e: Entity) -> Option<std::sync::Arc<LiftFields>> {
    ctx::prefab(world, e)?.fields.base.lift.clone()
}

/// port: Lift.RPC_UseLift
#[crate::probe::hit]
fn rpc_use_lift(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if super::door::can_interact(world, rpc.player, false) && player_is_at_cabin(world, rpc.target, rpc.player) {
        move_up(world, rpc.target);
    }
    Ok(())
}

/// port: Lift.PlayerIsAtCabin
/// port: Lift.ResolveCabinTrigger — `Collider.bounds` of the trigger child's box.
#[crate::probe::hit]
fn player_is_at_cabin(world: &mut World, lift: Entity, player: Entity) -> bool {
    let Some(f) = fields(world, lift) else { return false };
    let child = crate::children::parented_children(world, lift).into_iter().find(|&c| ctx::prefab(world, c).is_some_and(|p| p.id == f.trigger));
    let Some((pos, rot)) = child.and_then(|c| crate::children::parenting::world_pose(world, c)) else { return false };
    let at = [Local { position: pos, rotation: rot, scale: Vec3::ONE }, Local { position: f.cabin.0, rotation: Quat::IDENTITY, scale: Vec3::ONE }];
    let (centre, turn) = (world_position(&at), world_rotation(&at));
    let half = f.cabin.1 * 0.5;
    let axes = [v3(half.x, 0.0, 0.0), v3(0.0, half.y, 0.0), v3(0.0, 0.0, half.z)].map(|a| turn.rotate(a));
    let extent = |g: fn(&Vec3) -> f32| axes.iter().map(|a| g(a).abs()).sum::<f32>();
    let d = player_eyes::eyes_position(world, player) - centre;
    let out = |d: f32, e: f32| (d.abs() - e).max(0.0);
    let (x, y, z) = (out(d.x, extent(|a| a.x)), out(d.y, extent(|a| a.y)), out(d.z, extent(|a| a.z)));
    x * x + y * y + z * z <= AT_CABIN
}

/// port: Lift.MoveUp
#[crate::probe::hit]
fn move_up(world: &mut World, e: Entity) {
    set_open(world, e, true);
}

/// port: Lift.MoveDown
#[crate::probe::hit]
pub fn move_down(world: &mut World, e: Entity) {
    set_open(world, e, false);
}

fn set_open(world: &mut World, e: Entity, open: bool) {
    let Some(f) = fields(world, e) else { return };
    if flags::has(world, e, OPEN) == open || flags::has(world, e, BUSY) {
        return;
    }
    flags::set_local(world, e, OPEN, open);
    let until = world.resource::<SimTime>().seconds() + f.clip(open).length;
    world.entity_mut(e).insert(DoorState { busy_until: Some(until), anim_open: open, ..DoorState::idle() });
    flags::set(world, e, BUSY, true);
    network::send_network_update_immediate(world, e);
}

/// A lift's animator this frame; false for a door's.
/// port: Lift.OnAnimatorDisabled
#[crate::probe::hit]
pub fn animate(world: &mut World, e: Entity, done: bool) -> bool {
    if fields(world, e).is_none() {
        return false;
    }
    if done {
        world.entity_mut(e).remove::<DoorState>();
        flags::set(world, e, BUSY, false);
        rest(world, e);
    }
    crate::children::parenting::refresh_bone_poses(world, e);
    place_bucket(world, e);
    true
}

/// `Lift.OnAnimatorDisabled`: up, it goes down again after a while.
fn rest(world: &mut World, e: Entity) {
    if let Some(f) = fields(world, e).filter(|_| flags::has(world, e, OPEN)) {
        invoke_lockstep::invoke(world, e, Invoke::Door(DoorTimer::LiftDown), f.reset_delay);
    }
}

/// `AnimatedBuildingBlock.PostServerLoad` of a lift saved up there (`Busy` is already off: `persist::reload`).
pub fn server_init(world: &mut World, e: Entity) {
    rest(world, e);
    place_bucket(world, e);
}

/// The bucket's bone among its colliders' chains, and where the animator has it; at rest the bake's pose holds.
#[derive(Clone, Copy, PartialEq)]
pub struct Bucket {
    level: usize,
    bone: Trs,
    pose: Option<(Vec3, Quat)>,
}

impl Bucket {
    /// `part` where the bucket is; `None` for one of the shaft's.
    pub fn posed(&self, part: &Part) -> Option<Part> {
        if part.chain.get(self.level) != Some(&self.bone) {
            return None;
        }
        let Some((position, rotation)) = self.pose else { return Some(part.clone()) };
        let bone = Trs { position, rotation, scale: self.bone.scale };
        let chain = std::iter::once(bone).chain(part.chain[self.level + 1..].iter().copied()).collect();
        Some(Part { chain, ..part.clone() })
    }
}

fn bucket_in(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Bucket> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    // Gotcha: every entity's colliders come by here, a replay's before the prefabs are loaded.
    let bone = world.get_resource::<crate::truth::Prefabs>()?.get(id)?.fields.base.lift.as_ref()?.bone;
    let part = lib.bones(id)?.parts.iter().find(|p| p.1 == bone)?.0;
    let chain = &lib.prefab(id)?.get(usize::try_from(part).ok()?)?.chain;
    let moved = flags::has(world, e, OPEN) || flags::has(world, e, BUSY);
    Some(Bucket { level: chain.len().checked_sub(1)?, bone: *chain.last()?, pose: moved.then(|| bone_pose(world, e, bone)).flatten() })
}

pub fn bucket(world: &World, e: Entity) -> Option<Bucket> {
    bucket_in(world, e, &world.get_resource::<Physics>()?.library)
}

/// The prefab's parts with the bucket's where it is; `None` for anything but a lift.
pub fn parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<Part>> {
    let bucket = bucket_in(world, e, lib)?;
    let all = lib.prefab(world.get::<Networkable>(e)?.prefab_id)?;
    Some(all.iter().map(|p| bucket.posed(p).unwrap_or_else(|| p.clone())).collect())
}

fn place_bucket(world: &World, e: Entity) {
    if let Some(b) = bucket(world, e) {
        place_turned(world, e, Turn::Lift(b));
    }
}

/// `bone`'s pose under the lift now; `None` for another bone or entity.
pub fn bone_pose(world: &World, e: Entity, bone: u32) -> Option<(Vec3, Quat)> {
    let f = fields(world, e).filter(|f| f.bone == bone)?;
    let open = flags::has(world, e, OPEN);
    let clip: &Clip = f.clip(open);
    let left = world.get::<DoorState>(e).and_then(|s| s.busy_until).map_or(0.0, |until| until - world.resource::<SimTime>().seconds());
    Some(clip.at(1.0 - left / clip.length))
}
