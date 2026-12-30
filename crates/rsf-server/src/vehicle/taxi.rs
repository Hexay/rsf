//! `VehicleModuleTaxi`: the driver's button that puts the passengers out.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_physics::{Vec3, v3};

use super::{base_vehicle, dismount, dismount_pos, hurt_tick, mount, mount_anchor};
use crate::entity::rpc_server::RpcError;
use crate::math::unity::transform::{local, world_position, world_rotation};
use crate::rpc_surface::dispatch;
use crate::truth::field_poses::FieldShape;

/// `maxKickVelocity`, never overridden by the one prefab.
const MAX_KICK_VELOCITY: f32 = 4.0;

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let decl = dispatch::decl_for(world, target, msg.name_id).filter(|d| d.key == "VehicleModuleTaxi.RPC_KickPassengers");
    let Some(decl) = decl else { return Ok(false) };
    if dispatch::conditions(world, player, target, decl, msg)? {
        kick_passengers_rpc(world, player, target);
    }
    Ok(true)
}

/// port: VehicleModuleTaxi.RPC_KickPassengers
#[crate::probe::hit]
fn kick_passengers_rpc(world: &mut World, player: Entity, module: Entity) {
    if can_kick_passengers(world, player, module) {
        kick_passengers(world, module);
    }
}

/// port: VehicleModuleTaxi.CanKickPassengers
#[crate::probe::hit]
fn can_kick_passengers(world: &World, player: Entity, module: Entity) -> bool {
    let Some(car) = base_vehicle::module_vehicle(world, module) else { return false };
    if hurt_tick::speed(world, car) > MAX_KICK_VELOCITY || !base_vehicle::player_is_mounted(world, car, player) {
        return false;
    }
    let Some(button) = kick_button_pos(world, module) else { return false };
    // Gotcha: a rider's own frame keeps the rotation from before the mount; vanilla's transform has the seat's.
    let Some(seat) = world.get::<super::Mounted>(player).map(|m| m.seat) else { return false };
    let lhs = button - mount_anchor::anchor_position(world, seat);
    let forward = mount::anchor_rotation(world, seat).rotate(v3(0.0, 0.0, 1.0));
    lhs.x * forward.x + lhs.y * forward.y + lhs.z * forward.z < 0.0 && lhs.x * lhs.x + lhs.y * lhs.y + lhs.z * lhs.z < 4.0
}

/// port: VehicleModuleTaxi.get_KickButtonPos
#[crate::probe::hit]
fn kick_button_pos(world: &World, module: Entity) -> Option<Vec3> {
    let id = world.get::<crate::entity::Networkable>(module)?.prefab_id;
    let button = world.resource::<crate::truth::Prefabs>().field_poses.get(id, "kickButtonCollider")?;
    let FieldShape::Sphere { center, .. } = button.shape else { return None };
    let mut chain = super::ballista::pose::entity_chain(world, module).to_vec();
    chain.push(local(button.position, button.rotation));
    Some(world_position(&chain) + world_rotation(&chain).rotate(center))
}

/// port: VehicleModuleTaxi.KickPassengers
#[crate::probe::hit]
fn kick_passengers(world: &mut World, module: Entity) {
    if !base_vehicle::is_on_a_vehicle(world, module) {
        return;
    }
    for (_, seat) in super::conditionals::camper::mountables(world, module) {
        if let Some(rider) = mount::mounted_on(world, seat)
            && dismount_pos::has_valid_dismount_position(world, seat)
        {
            dismount::attempt_dismount(world, rider, seat, None);
        }
    }
}
