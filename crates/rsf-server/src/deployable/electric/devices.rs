//! RPCs of rsf-io's `device` classes: the fuel generator's engine switch, reactive target
//! reset/lower, the SAM site's defender mode.

use bevy_ecs::prelude::*;

use super::can_build;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::io::{node_id, with_io};

/// port: FuelGenerator.RPC_EngineSwitch (guard `IsVisible(3)`)
#[crate::probe::hit]
pub fn engine_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    crate::io::device::engine_switch(world, rpc.target, on);
    Ok(())
}

/// port: ReactiveTarget.RPC_Reset
#[crate::probe::hit]
pub fn reactive_reset(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(id) = node_id(world, rpc.target) {
        with_io(world, |io| rsf_io::device::reactive::reset_target(io, id));
    }
    Ok(())
}

/// port: ReactiveTarget.RPC_Lower
#[crate::probe::hit]
pub fn reactive_lower(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(id) = node_id(world, rpc.target) {
        with_io(world, |io| rsf_io::device::reactive::lower_target(io, id));
    }
    Ok(())
}

/// port: SamSite.ToggleDefenderMode — `CanBuild`; the mode bit sets both Reserved10 (manual)
/// and Reserved9 (target mode).
#[crate::probe::hit]
pub fn sam_toggle_defender_mode(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_build(world, rpc.player) {
        return Ok(());
    }
    let on = rpc.read().bool().or_kick(rpc)?;
    if on == ctx::has(world, rpc.target, rsf_io::device::sam::TARGET_MODE) {
        return Ok(());
    }
    let Some(id) = node_id(world, rpc.target) else { return Ok(()) };
    with_io(world, |io| {
        io.flags_scope(id, Some(rsf_io::graph::Send::Update), |io| {
            io.m(id).set(rsf_io::device::sam::MANUALLY_SET_MODE, on);
            io.m(id).set(rsf_io::device::sam::TARGET_MODE, on);
        })
    });
    Ok(())
}
