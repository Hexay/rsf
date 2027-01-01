//! The diver propulsion vehicle's `ServerInit` invokes, what its rider's buttons show others, and its mount refusal
//! (`DiverPropulsionVehicle.AttemptMount`). A BaseMountable: it has the engine model, no `Vehicle`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::layers::mask::SOLID;
use rsf_physics::vanilla::{Bounds, Obb};

use crate::entity::Networkable;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, rpc_to_group};
use crate::item_physics::live_water;
use crate::net::Outbox;
use crate::physics::Physics;
use crate::physics::game_port::{TriggerInteraction, overlap_obb};
use crate::truth::field_poses::FieldShape;
use crate::truth::{Prefabs, StringPool};

pub const UPDATE: &str = "DiverPropulsionVehicle.SendClientUpdate";

/// port: DiverPropulsionVehicle.ServerInit — its two invokes; a loaded scooter's are `determinism::start_list`'s rows.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    invoke_randomized(world, e, UPDATE, 0.0, 0.15, 0.02);
    let first = crate::rand::unpinned_range(world, "DiverPropulsionVehicle.ServerInit", 30.0, 60.0);
    invoke_randomized(world, e, super::decay::DPV, first, 60.0, 6.0);
}

/// port: DiverPropulsionVehicle.SendClientUpdate
#[crate::probe::hit]
pub fn send_client_update(world: &mut World, e: Entity) {
    if !super::mountable_port::is_mounted(world, e) {
        return;
    }
    let [steer, throttle, up_down, _] = super::engine::sub_inputs(world, e).unwrap_or_default();
    let arg = pack_vector3_to_int([steer, up_down, throttle], -1.0, 1.0);
    let name = world.resource::<StringPool>().get("CL_UpdateCosmetics");
    rpc_to_group(world, e, name, arg.to_le_bytes().to_vec());
}

/// port: Compression.PackVector3ToInt(Vector3,float,float) — 10 bits per axis, x high.
#[crate::probe::hit]
fn pack_vector3_to_int(vector: [f32; 3], min_value: f32, max_value: f32) -> i32 {
    let bits = |v: f32| crate::math::cast::f64_i32(f64::from(crate::math::mathf::inverse_lerp(min_value, max_value, v)) * 1023.0);
    let [x, y, z] = vector.map(bits);
    (x << 20) | (y << 10) | z
}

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
