//! `RidableHorse.AttemptMount`: who may get on a horse, and on which seat.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::{base_vehicle, mount, mount_anchor};
use crate::base::flags::{self, RESERVED12};
use crate::emit::live::getters::horse_is_for_sale;
use crate::entity::Networkable;
use crate::entity::player_flags::is_restrained;
use crate::entity::rpc_server::RpcError;
use crate::math::unity::transform;
use crate::physics::Physics;
use crate::physics::game_port::{TriggerInteraction, overlap_capsule};
use crate::truth::field_poses::FieldShape;

/// `CanPlayerSeeSaddlePoint`'s mask.
const SADDLE_VIEW: i32 = 2_162_688;
/// `IsHorseClipping`'s mask.
const CLIPPING: i32 = 1_235_583_233;

/// port: RidableHorse.AttemptMount
#[crate::probe::hit]
pub(super) fn attempt_mount(world: &mut World, player: Entity, horse: Entity, do_mount_checks: bool) -> Result<(), RpcError> {
    if horse_is_for_sale(world, horse)
        || !base_vehicle::owner::mount_eligable(world, horse, player)
        || flags::has(world, horse, RESERVED12)
        || crate::entity::state_port::weight(world, player) >= 10.0
        || !can_player_see_saddle_point(world, player, horse)
        || is_horse_clipping(world, horse)
    {
        tracing::debug!(target: "rsf_server::validate", "RidableHorse.AttemptMount refused");
        return Ok(());
    }
    let restrained = is_restrained(world, player);
    match super::engine::horse::saddle(world, horse, restrained).flatten() {
        Some(seat) => mount::attempt_mount_with(world, player, seat, do_mount_checks),
        None => Ok(()),
    }
}

/// port: RidableHorse.CanPlayerSeeSaddlePoint
#[crate::probe::hit]
fn can_player_see_saddle_point(world: &World, player: Entity, horse: Entity) -> bool {
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let anchor = mount_anchor::anchor_position(world, horse);
    let blocked = |up: f32| {
        let end = v3(anchor.x, anchor.y + up, anchor.z);
        crate::physics::game_overloads_port::check_capsule_realm(world, eyes, end, 0.25, SADDLE_VIEW)
    };
    !blocked(0.0) && !blocked(0.5)
}

/// port: RidableHorse.IsHorseClipping — any collider but the horse's own in 90 % of
/// `clippingMountCheckCollider` (fieldposes.json; without it nothing clips).
#[crate::probe::hit]
fn is_horse_clipping(world: &World, horse: Entity) -> bool {
    let (Some(net), Some(phys)) = (world.get::<Networkable>(horse), world.get_resource::<Physics>()) else { return false };
    let Some((a, b, radius)) = clipping_capsule(world, horse, net.prefab_id) else { return false };
    let mut hits = Vec::new();
    overlap_capsule(world, a, b, radius, &mut hits, CLIPPING, TriggerInteraction::Ignore);
    hits.into_iter().any(|h| phys.world.describe(h).is_none_or(|(_, owner)| owner != net.id.0))
}

fn clipping_capsule(world: &World, horse: Entity, prefab: u32) -> Option<(Vec3, Vec3, f32)> {
    let pose = world.resource::<crate::truth::Prefabs>().field_poses.get(prefab, "clippingMountCheckCollider")?;
    let FieldShape::Capsule { center, radius, height, direction } = pose.shape else { return None };
    let (pos, rot) = crate::entity::bounds::world_frame(world, horse);
    let chain = [transform::local(pos, rot), transform::local(pose.position, pose.rotation)];
    let axis = match direction {
        0 => v3(1.0, 0.0, 0.0),
        1 => v3(0.0, 1.0, 0.0),
        _ => v3(0.0, 0.0, 1.0),
    };
    let middle = transform::transform_point(&chain, center);
    let along = transform::transform_direction(&chain, axis);
    let radius = radius * 0.9;
    let half = 0.5 * height * 0.9 - radius;
    Some((middle + along * half, middle - along * half, radius))
}
