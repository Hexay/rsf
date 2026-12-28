//! Switch-like IO entities and their configuration RPCs: branches, timers, counters, buttons,
//! seismic sensors, conveyors, smart switches, sound lights.

use bevy_ecs::prelude::*;

use super::{can_build, set_switch};
use crate::base::flags::{ON, RESERVED3};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;


/// port: SmartSwitch.ToggleSwitch → SetSwitch
#[crate::probe::hit]
pub fn smart_toggle(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_build(world, rpc.player) {
        let on = !ctx::has(world, rpc.target, ON);
        set_switch(world, rpc.target, on);
    }
    Ok(())
}

/// port: ElectricalBranch.RPC_SetBranchOffPower → SetBranchOffPower — `branchAmount` (clamped
/// 1..1e7) only feeds the circuit; the update is queued.
#[crate::probe::hit]
pub fn set_branch_off_power(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_build(world, rpc.player) {
        return Ok(());
    }
    let power = rpc.read().i32().or_kick(rpc)?.clamp(1, 10_000_000);
    match crate::io::node_id(world, rpc.target) {
        Some(id) => crate::io::with_io(world, |io| rsf_io::dividers::branch_set_branch_off_power(io, id, power)),
        None => ctx::update(world, rpc.target),
    }
    Ok(())
}

/// port: CustomTimerSwitch.SERVER_SetTime — `CanPlayerAdmin`: can build and the timer is off.
#[crate::probe::hit]
pub fn set_timer_time(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_build(world, rpc.player) || ctx::has(world, rpc.target, ON) {
        return Ok(());
    }
    let f = rpc.read().f32().or_kick(rpc)?;
    if f.is_finite() {
        if let Some(id) = crate::io::node_id(world, rpc.target) {
            crate::io::with_io(world, |io| {
                if let rsf_io::kind::Kind::Timer(t) = &mut io.m(id).kind {
                    t.timer_length = f;
                }
            });
        }
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: TimerSwitch.SVSwitch → SwitchPressed — starts only when powered.
#[crate::probe::hit]
pub fn timer_sv_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::switches::timer_switch_pressed(io, id));
    }
    Ok(())
}

/// port: PowerCounter.SERVER_SetTarget — `SendIONetworkUpdate` is a full update here, merged
/// with the queued one.
#[crate::probe::hit]
pub fn counter_set_target(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Ok(n) = rpc.read().i32()
        && crate::plugins::interact_hooks::with_value(world, rsf_plugins::Hook::OnCounterTargetChange, rpc.target, rpc.player, n, 0)
    {
        return Ok(());
    }
    if !can_build(world, rpc.player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let target = r.i32().or_kick(rpc)?.clamp(1, 999);
    let reset = r.i32().or_kick(rpc)?.clamp(0, 999);
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::logic::counter_set_target(io, id, target, reset));
    }
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: PowerCounter.ToggleDisplayMode — `Reserved3` (show passthrough), locally, then a queued
/// update.
#[crate::probe::hit]
pub fn counter_toggle_display(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Ok(on) = rpc.read().bool()
        && crate::plugins::interact_hooks::with_value(world, rsf_plugins::Hook::OnCounterModeToggle, rpc.target, rpc.player, i32::from(on), 0)
    {
        return Ok(());
    }
    if !can_build(world, rpc.player) {
        return Ok(());
    }
    let on = rpc.read().bool().or_kick(rpc)?;
    ctx::set_local(world, rpc.target, RESERVED3, on);
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::base::mark_dirty(io, id));
    }
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: PressButton.RPC_Press → Press (`rsf_io::monument::press_press`; every button has a node).
#[crate::probe::hit]
pub fn rpc_press(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnButtonPress, e, rpc.player) {
        return Ok(());
    }
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| rsf_io::monument::press_press(io, id));
    }
    Ok(())
}

/// port: SeismicSensor.RPC_SetRange → SetRange (clamped 1..30)
#[crate::probe::hit]
pub fn set_range(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_build(world, rpc.player) {
        return Ok(());
    }
    let range = rpc.read().i32().or_kick(rpc)?;
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::device::sensors::set_range(io, id, range));
    }
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: HBHFSensor.SetConfig → SetRange — the flags are set before the range is read, so a short
/// message keeps them.
#[crate::probe::hit]
pub fn hbhf_set_config(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_build(world, rpc.player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let (authed, others) = (r.bool().or_kick(rpc)?, r.bool().or_kick(rpc)?);
    let Some(id) = crate::io::node_id(world, rpc.target) else { return Ok(()) };
    crate::io::with_io(world, |io| rsf_io::detector::set_filters(io, id, authed, others));
    let range = r.i32().or_kick(rpc)?;
    crate::io::with_io(world, |io| rsf_io::detector::set_range(io, id, range));
    Ok(())
}

/// port: IndustrialConveyor.SvSwitch → SetSwitch — as the electric switch's, also clearing
/// `Reserved9`/`Reserved10`.
#[crate::probe::hit]
pub fn conveyor_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = !ctx::has(world, rpc.target, ON);
    set_switch(world, rpc.target, on);
    Ok(())
}

/// port: AppIOEntity.PairWithApp — no Companion server (no public IP / server id): the pairing
/// data is null, so `HandleCompanionPairingResult(3)` on the player.
#[crate::probe::hit]
pub fn pair_with_app(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let args = Args::new().i32(3);
    ctx::rpc_player(world, rpc.player, rpc.player, "HandleCompanionPairingResult", args);
    Ok(())
}

/// `AudioVisualisationEntity` colour, sensitivity, speed, gradient (initially 0, Medium,
/// Medium, 0).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvSettings(pub [i32; 4]);

impl Default for AvSettings {
    fn default() -> Self {
        Self([0, 1, 1, 0])
    }
}

/// port: AudioVisualisationEntity.ServerUpdateSettings — a queued update when anything changed.
#[crate::probe::hit]
pub fn av_update_settings(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let mut v = [0; 4];
    for x in &mut v {
        *x = r.i32().or_kick(rpc)?;
    }
    let old = world.get::<AvSettings>(rpc.target).copied().unwrap_or_default();
    if old.0 != v {
        world.entity_mut(rpc.target).insert(AvSettings(v));
        ctx::update(world, rpc.target);
    }
    Ok(())
}
