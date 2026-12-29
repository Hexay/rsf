//! `SleepingBagCamper`: a camper module's beds, each tied to one of the module's seats.
//! TODO: `GetRespawnState` (a taken seat) and `PostPlayerSpawn` (the respawned player is seated).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SleepingBagCamper};

use super::bag::Bags;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::rpc_server::RpcError;

const CLASS: &str = "SleepingBagCamper";

/// `AssociatedSeat`: `VehicleModuleCamper.ModuleAdded` gives the module's n-th bed its n-th mount point's seat.
/// TODO(exact): found anew each time, so a lost bed would shift the later ones; vanilla keeps the first pairing.
pub fn associated_seat(world: &World, bag: Entity) -> Option<Entity> {
    let module = crate::children::parent_of(world, bag).filter(|&m| ctx::is(world, m, "VehicleModuleCamper"))?;
    let beds = world.get_resource::<Bags>()?.all.iter().copied();
    let own = beds.filter(|&b| ctx::is(world, b, CLASS) && crate::children::parent_of(world, b) == Some(module));
    let id = ctx::net_id(world, bag);
    let index = i32::try_from(own.filter(|&b| ctx::net_id(world, b) < id).count()).ok()?;
    crate::vehicle::conditionals::camper::mountables(world, module).into_iter().find(|&(i, _)| i == index).map(|(_, seat)| seat)
}

/// port: SleepingBagCamper.CanAccessBed — after `CanInteract`: on a camper module the player is on, or any on a dead
/// car. `true` for the other bags.
#[crate::probe::hit]
pub fn can_access_bed(world: &World, bag: Entity, player: Entity) -> bool {
    use crate::vehicle::{base_vehicle::module_vehicle, camper_loot};
    if !ctx::is(world, bag, CLASS) {
        return true;
    }
    let Some(module) = crate::children::parent_of(world, bag).filter(|&m| camper_loot::is_camper(world, m)) else {
        return false;
    };
    module_vehicle(world, module).is_some_and(|car| crate::combat::state::is_dead(world, car))
        || camper_loot::is_on_this_module(world, module, player)
}

/// port: SleepingBagCamper.ServerInit
#[crate::probe::hit]
fn camper_server_init(world: &mut World, bag: Entity) {
    super::flags::set(world, bag, super::flags::RESERVED3, true);
}

pub fn server_init(world: &mut World, bag: Entity) {
    if ctx::is(world, bag, CLASS) {
        camper_server_init(world, bag);
    }
}

/// port: SleepingBagCamper.ServerClearBed
#[crate::probe::hit]
pub fn server_clear_bed(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let seat = associated_seat(world, rpc.target);
    if seat.and_then(|s| crate::vehicle::mount::mounted_on(world, s)) == Some(rpc.player) {
        super::bag_rpc::assign_to_user(world, rpc.target, 0, true);
    }
    Ok(())
}

/// port: SleepingBagCamper.Save — the seat, never on disk.
#[crate::probe::hit]
fn camper_save(world: &World, bag: Entity, for_disk: bool, msg: &mut ProtoEntity) {
    if for_disk {
        msg.sleeping_bag_camper = None;
        return;
    }
    let seat_id = NetworkableId(associated_seat(world, bag).map_or(0, |s| ctx::net_id(world, s)));
    msg.sleeping_bag_camper = Some(Box::new(SleepingBagCamper { seat_id }));
}

pub fn save(world: &World, bag: Entity, for_disk: bool, msg: &mut ProtoEntity) {
    if ctx::is(world, bag, CLASS) {
        camper_save(world, bag, for_disk, msg);
    }
}
