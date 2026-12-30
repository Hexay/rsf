//! `BaseVehicleModule.RPC_Use`: a car's rider slides an armoured window or flips the central locking switch.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::conditionals::data::ModuleData;
use super::modular_car::{lift_hold, lock};
use crate::base::flags;
use crate::entity::rpc_server::RpcError;
use crate::rpc_surface::dispatch;

const KEY: &str = "BaseVehicleModule.RPC_Use";

/// `false` when `msg` is another call.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = dispatch::decl_for(world, target, msg.name_id).filter(|d| d.key == KEY) else { return Ok(false) };
    if dispatch::conditions(world, player, target, decl, msg)? {
        rpc_use(world, player, target, &msg.args).map_err(|_| RpcError::InHandler("RPC_Use"))?;
    }
    Ok(true)
}

/// port: BaseVehicleModule.CanBeUsedNowBy — the vehicle it may be used on.
#[crate::probe::hit]
fn can_be_used_now_by(world: &mut World, module: Entity, player: Entity) -> Option<Entity> {
    let car = super::base_vehicle::module_vehicle(world, module)?;
    let refused = lift_hold::is_editable_now(world, car)
        || crate::combat::health_port::is_dead(world, car)
        || !super::base_vehicle::player_is_mounted(world, car, player)
        || !lock::player_can_use(world, car, player, false);
    (!refused).then_some(car)
}

/// port: BaseVehicleModule.RPC_Use — arg: the name of the collider looked at. A slider and a button can both match.
/// TODO(exact): VehicleModuleSlidingComponent.ServerUpdateTick, which moves the window's collider (`Slider::parts`);
/// shots meet it where the prefab has it.
#[crate::probe::hit]
fn rpc_use(world: &mut World, player: Entity, module: Entity, args: &[u8]) -> Result<(), rsf_net::NetError> {
    let Some(car) = can_be_used_now_by(world, module, player) else {
        tracing::debug!(target: "rsf_server::validate", "RPC_Use: CanBeUsedNowBy");
        return Ok(());
    };
    let looked_at = NetReader::new(args).string()?;
    let same = |name: &str| name.to_lowercase() == looked_at.to_lowercase();
    let def = crate::entity::spawn::template_id(world, module).and_then(|id| world.get_resource::<ModuleData>()?.modules.get(&id));
    let slider = def.and_then(|d| d.sliders.iter().find(|s| same(&s.collider))).map(|s| s.flag);
    let central_locking = def.is_some_and(|d| d.switches.iter().any(|s| same(s)));
    if let Some(flag) = slider {
        let open = flags::has(world, module, flag);
        flags::set(world, module, flag, !open);
    }
    if central_locking && super::prefab(world, car).is_some_and(|i| i.is("ModularCar")) {
        lock::toggle_central_locking(world, car);
    }
    Ok(())
}
