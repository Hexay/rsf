//! The diver propulsion vehicle's mount refusal (`DiverPropulsionVehicle.AttemptMount`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::layers::mask::SOLID;
use rsf_physics::vanilla::{Bounds, Obb};

use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::entity::rpc::client_rpc;
use crate::item_physics::live_water;
use crate::net::Outbox;
use crate::physics::Physics;
use crate::physics::game_port::{TriggerInteraction, overlap_obb};
use crate::truth::field_poses::FieldShape;
use crate::truth::{Prefabs, StringPool};

/// port: DiverPropulsionVehicle.AttemptMount's checks before the base's — too shallow
/// (`WaterIsDeepEnough`) or something in the rider's box: the player is told, `true`.
#[crate::probe::hit]
pub fn refuses_mount(world: &mut World, player: Entity, dpv: Entity) -> bool {
    // Gotcha: a BaseMountable, not a BaseVehicle (truth typeChain), so `vehicle_of` misses it.
    let Some(min) = super::prefab(world, dpv).and_then(|p| p.fields.vehicle.as_ref()?.dpv).map(|f| f.min_water_depth) else { return false };
    let info = live_water::water_info(world, crate::entity::bounds::world_frame(world, dpv).0, true, true);
    let depth = if info.is_valid { info.overall_depth } else { 0.0 };
    let refusal = if depth < min {
        "CL_TooShallowToMount"
    } else if is_blocked(world, player, dpv) {
        "CL_MountingBlocked"
    } else {
        return false;
    };
    let name = world.resource::<StringPool>().get(refusal);
    let conn = world.get::<Player>(player).and_then(|p| p.owner);
    let id = world.get::<Networkable>(dpv).map(|n| n.id);
    if let (Some(conn), Some(id)) = (conn, id) {
        client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, Vec::new());
    }
    tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: {refusal}, water {depth} m deep");
    true
}

/// Any collider but the scooter's and the player's own in `characterBoxCollider`.
fn is_blocked(world: &World, player: Entity, dpv: Entity) -> bool {
    let Some(prefab) = super::prefab(world, dpv) else { return false };
    let Some(pose) = world.resource::<Prefabs>().field_poses.get(prefab.id, "characterWorldCollider") else { return false };
    let FieldShape::Box { center, size } = pose.shape else { return false };
    let (at, facing) = crate::entity::bounds::world_frame(world, dpv);
    let rotation = facing.mul_native(pose.rotation);
    let position = at + facing.rotate(pose.position) + rotation.rotate(center);
    let obb = Obb::new(position, Vec3::ONE, rotation, Bounds { center: Vec3::ZERO, extents: size * 0.5 });
    let mut hits = Vec::new();
    overlap_obb(world, obb, &mut hits, SOLID, TriggerInteraction::UseGlobal);
    let Some(phys) = world.get_resource::<Physics>() else { return false };
    hits.into_iter().any(|c| {
        let owner = phys.world.describe(c).and_then(|(_, owner)| crate::building::vis::entity_of(world, owner));
        owner.is_none_or(|e| e != dpv && e != player)
    })
}
