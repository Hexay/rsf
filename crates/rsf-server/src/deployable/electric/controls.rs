//! Switch-like IO entities and their configuration RPCs: branches, timers, counters, buttons,
//! seismic sensors, conveyors, smart switches and alarms, sound lights.

use crate::base::flags::{RESERVED6, RESERVED9, RESERVED10};
use bevy_ecs::prelude::*;

use super::{Timer, can_build, set_switch, timer};
use crate::base::flags::{ON, RESERVED3};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;


/// port: SmartSwitch.ToggleSwitch → SetSwitch
#[crate::probe::hit]
pub fn smart_toggle(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_build(world, rpc.player) {
        let on = !ctx::has(world, rpc.target, ON);
        set_switch(world, rpc.target, on, &[]);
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

/// port: PressButton.RPC_Press → Press — `On` + `Reserved3` (emitting), an immediate update,
/// `UnpowerTime` after `pressPowerTime` and `Unpress` after `pressDuration`.
#[crate::probe::hit]
pub fn rpc_press(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnButtonPress, e, rpc.player) {
        return Ok(());
    }
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| rsf_io::monument::press_press(io, id));
        return Ok(());
    }
    if ctx::has(world, e, ON) {
        return Ok(());
    }
    ctx::set_local(world, e, ON, true);
    ctx::set_local(world, e, RESERVED3, true);
    ctx::invoke(world, e, timer(Timer::ButtonUnpowerTime), 0.5);
    ctx::update_now(world, e);
    let duration = press_duration(world, e);
    ctx::invoke(world, e, timer(Timer::ButtonUnpress), duration);
    Ok(())
}

/// `PressButton.pressDuration` of the prefab (entities.json).
fn press_duration(world: &World, e: Entity) -> f32 {
    let path = ctx::prefab(world, e).map_or("", |p| p.path.as_str()).to_ascii_lowercase();
    if path.ends_with("deployable/playerioents/button/button.prefab") {
        1.0
    } else if path.ends_with("pressbutton_invisible.prefab") {
        3.0
    } else {
        5.0
    }
}

/// port: PressButton.UnpowerTime
#[crate::probe::hit]
pub fn button_unpower_time(world: &mut World, e: Entity) {
    ctx::set(world, e, RESERVED3, false);
}

/// port: PressButton.Unpress
#[crate::probe::hit]
pub fn button_unpress(world: &mut World, e: Entity) {
    ctx::set(world, e, ON, false);
}

/// port: SeismicSensor.RPC_SetRange → SetRange (clamped 1..30)
#[crate::probe::hit]
pub fn set_range(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_build(world, rpc.player) {
        return Ok(());
    }
    let _range = rpc.read().i32().or_kick(rpc)?.clamp(1, 30);
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: IndustrialConveyor.SvSwitch → SetSwitch — as the electric switch's, also clearing
/// `Reserved9`/`Reserved10`.
#[crate::probe::hit]
pub fn conveyor_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = !ctx::has(world, rpc.target, ON);
    set_switch(world, rpc.target, on, &[RESERVED9, RESERVED10]);
    Ok(())
}

/// port: IndustrialConveyor.Server_RequestUpToDateFilters — while on, `Client_ReceiveBufferInfo`
/// with the filter list (none set: an empty `ItemFilterList`, no bytes).
#[crate::probe::hit]
pub fn conveyor_filters(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if ctx::has(world, rpc.target, ON) {
        ctx::rpc_player(world, rpc.target, rpc.player, "Client_ReceiveBufferInfo", Args::new());
    }
    Ok(())
}

/// `SmartAlarm._notificationTitle` / `_notificationBody`.
#[derive(Component, Debug, Clone)]
pub struct AlarmText(String, String);

impl Default for AlarmText {
    fn default() -> Self {
        Self("Alarm".into(), "Your base is under attack!".into())
    }
}

/// `CanInteract` and, under a cupboard, `CanAdministrate` (approximated by `CanBuild`).
fn may_configure_alarm(world: &World, player: Entity) -> bool {
    crate::base::door::can_interact(world, player, false) && can_build(world, player)
}

/// port: SmartAlarm.StartSetupNotification — `SetupNotification(title, body)` to the asker.
#[crate::probe::hit]
pub fn alarm_start_setup(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !may_configure_alarm(world, rpc.player) {
        return Ok(());
    }
    let AlarmText(title, body) = world.get::<AlarmText>(rpc.target).cloned().unwrap_or_default();
    let args = Args::new().string(&title).string(&body);
    ctx::rpc_player(world, rpc.target, rpc.player, "SetupNotification", args);
    Ok(())
}

/// port: SmartAlarm.SetNotificationTextImpl — non-blank title (≤128) and body (≤512) replace
/// the old ones; `Reserved6` with a queued update.
#[crate::probe::hit]
pub fn alarm_set_text(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !may_configure_alarm(world, rpc.player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let title = r.game_string(128).or_kick(rpc)?;
    let body = r.game_string(512).or_kick(rpc)?;
    let mut text = world.get::<AlarmText>(rpc.target).cloned().unwrap_or_default();
    if !title.trim().is_empty() {
        text.0 = title;
    }
    if !body.trim().is_empty() {
        text.1 = body;
    }
    world.entity_mut(rpc.target).insert(text);
    ctx::set(world, rpc.target, RESERVED6, true);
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
pub struct AvSettings([i32; 4]);

/// port: AudioVisualisationEntity.ServerUpdateSettings — a queued update when anything changed.
#[crate::probe::hit]
pub fn av_update_settings(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let mut v = [0; 4];
    for x in &mut v {
        *x = r.i32().or_kick(rpc)?;
    }
    let old = world.get::<AvSettings>(rpc.target).copied().unwrap_or(AvSettings([0, 1, 1, 0]));
    if old.0 != v {
        world.entity_mut(rpc.target).insert(AvSettings(v));
        ctx::update(world, rpc.target);
    }
    Ok(())
}
