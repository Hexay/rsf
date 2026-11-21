//! DeployableBoomBox (input 0 powers it, input 1 toggles play; draws `PowerUsageWhilePlaying`
//! only while On) and Telephone (passes power on only while a call rings or runs). Playing and
//! calls are the host's.

use crate::base;
use crate::device::Device;
use crate::graph::{Io, ON, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// Host request: the `DeductCondition` clock of a box [`box_toggle_play`] started.
pub const BOX_PLAY: &str = "DeployableBoomBox.ServerTogglePlay/true";
/// Host request: the `DeductCondition` clock of a box [`box_toggle_play`] stopped.
pub const BOX_STOP: &str = "DeployableBoomBox.ServerTogglePlay/false";

/// port: IOEntity.IsConnectedToAnySlot (ConsiderConnectedTo: false in the base)
fn is_connected_to_any_slot(io: &mut Io, id: u64, entity: u64, slot: i32, depth: i32) -> bool {
    if depth <= 0 || slot < 0 || slot as usize >= io.n(id).inputs.len() {
        return false;
    }
    let Some(up) = io.connected(id, slot as usize, true) else { return false };
    up == entity || crate::conn::is_connected_to(io, up, entity, None, depth - 1, false)
}

/// port: DeployableBoomBox.UpdateHasPower
pub fn box_update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "DeployableBoomBox.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 0 {
            base::update_has_power(io, id, amount, slot);
            if !io.n(id).has(RESERVED8) && io.n(id).has(ON) {
                box_toggle_play(io, id, false);
            }
        } else if io.n(id).has(RESERVED8) && !is_connected_to_any_slot(io, id, id, slot, io.conv.backtracking) {
            box_toggle_play(io, id, amount > 0);
        }
    })
}

/// port: BoomBox.ServerTogglePlay(bool) on a DeployableBoomBox — `On` and the outputs; the
/// `DeductCondition` clock is the host's (`BOX_PLAY` / `BOX_STOP`).
pub fn box_toggle_play(io: &mut Io, id: u64, play: bool) {
    if io.n(id).has(ON) == play {
        return;
    }
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, play));
    base::mark_dirty_force_update_outputs(io, id);
    io.host_invokes.push((id, if play { BOX_PLAY } else { BOX_STOP }));
}

/// port: DeployableBoomBox.DesiredPower
pub fn box_desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "DeployableBoomBox.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| match io.n(id).kind {
        Kind::Device(Device::BoomBox { power_usage }) if io.n(id).has(ON) && input == 0 => power_usage,
        _ => 0,
    })
}

/// port: DeployableBoomBox.GetPassthroughAmount
pub fn box_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "DeployableBoomBox.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if io.n(id).has(ON) { base::get_passthrough_amount(io, id, slot) } else { 0 }
    })
}

/// port: DeployableBoomBox.CalculateCurrentEnergy — input 1 leaves it as it is.
pub fn box_calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    traced(io, "DeployableBoomBox.CalculateCurrentEnergy", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot != 0 { io.n(id).current_energy } else { base::calculate_current_energy(io, id, amount, slot) }
    })
}

/// port: Telephone.GetPassthroughAmount — the base's while Ringing or InProcess.
pub fn phone_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "Telephone.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if matches!(io.n(id).kind, Kind::Device(Device::Telephone { in_call: true })) { base::get_passthrough_amount(io, id, slot) } else { 0 }
    })
}

/// The host's call state (`Controller.serverState` Ringing or InProcess) into the node, as
/// GetPassthroughAmount reads it live; no update (`SetPhoneStateWithPlayer` marks nothing).
pub fn set_in_call(io: &mut Io, id: u64, on: bool) {
    // read first: a mutable borrow touches the node (Nodes::take_touched), and the host polls per frame
    if !matches!(io.n(id).kind, Kind::Device(Device::Telephone { in_call }) if in_call != on) {
        return;
    }
    if let Kind::Device(Device::Telephone { in_call }) = &mut io.m(id).kind {
        *in_call = on;
    }
}

/// `PhoneController.SetPhoneState`'s `telephone.MarkDirtyForceUpdateOutputs()`: the new state,
/// then the update on every set (an unchanged state too).
pub fn phone_state_set(io: &mut Io, id: u64, on: bool) {
    if matches!(io.n(id).kind, Kind::Device(Device::Telephone { .. })) {
        set_in_call(io, id, on);
        base::mark_dirty_force_update_outputs(io, id);
    }
}
