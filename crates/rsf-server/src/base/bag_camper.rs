//! `SleepingBagCamper`: a camper module's beds, each tied to one of the module's seats.
//! TODO: `CanAccessBed`, `GetRespawnState` (a taken seat) and `PostPlayerSpawn` (the respawned player is seated).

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
