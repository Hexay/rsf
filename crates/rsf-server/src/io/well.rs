//! The engine side of rsf-io's `well`: the pump RPC and the well's part of the entity message.

use bevy_ecs::prelude::*;
use rsf_io::graph::{Io, RESERVED4};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, WaterWell as ProtoWell};

use crate::deployable::ctx::{self, Rpc};
use crate::entity::player_flags;
use crate::entity::rpc_server::RpcError;
use crate::metabolism::Metabolism;

/// port: WaterWell.RPC_Pump — the flag goes up before the calories go down.
#[crate::probe::hit]
pub fn rpc_pump(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (player, e) = (rpc.player, rpc.target);
    let Some((id, cost)) = super::node_id(world, e)
        .and_then(|id| Some((id, rsf_io::well::well(&world.resource::<super::IoState>().io, id)?.calories_per_pump)))
    else {
        return Ok(());
    };
    if crate::combat::state::is_dead(world, player)
        || player_flags::is_sleeping(world, player)
        || world.get::<Metabolism>(player).is_none_or(|m| m.calories.value < cost)
        || ctx::has(world, e, RESERVED4)
    {
        return Ok(());
    }
    super::with_io(world, |io| rsf_io::well::start_pump(io, id));
    if let Some(mut m) = world.get_mut::<Metabolism>(player) {
        m.calories.value -= cost;
    }
    crate::metabolism::send::send_changes(world, player);
    super::with_io(world, |io| rsf_io::well::build_pressure(io, id));
    Ok(())
}

/// port: WaterWell.Save
#[crate::probe::hit]
pub fn save(io: &Io, id: u64, msg: &mut ProtoEntity) {
    if let Some(w) = rsf_io::well::well(io, id) {
        msg.waterwell = Some(Box::new(ProtoWell { pressure: w.current_pressure, water_level: rsf_io::well::get_water_amount(io, id) }));
    }
}

/// port: WaterWell.Load
#[crate::probe::hit]
pub fn load(saved: &ProtoEntity, x: &mut rsf_io::liquid::Liquid) {
    if let (Some(w), Some(s)) = (x.well.as_mut(), saved.waterwell.as_deref()) {
        w.current_pressure = s.pressure;
    }
}
