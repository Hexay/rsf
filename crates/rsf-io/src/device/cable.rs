//! CableTunnel (four straight-through lines), CommandBlock's power edge, ElectricFurnaceIO and
//! ModularCarGarage's On.

use crate::base;
use crate::device::Device;
use crate::graph::Io;
use crate::kind::Kind;
use crate::trace::{int, traced};

/// Host request: the furnace IO's parent oven `StartCooking`.
pub const OVEN_START: &str = "ElectricOven.StartCooking";
/// Host request: the furnace IO's parent oven `StopCooking`.
pub const OVEN_STOP: &str = "ElectricOven.StopCooking";
/// Host request: CommandBlock runs `currentCommand` (a rising edge while enabled).
pub const RUN_COMMAND: &str = "CommandBlock.RunCommand";

/// port: CableTunnel.IOStateChanged
pub fn tunnel_io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "CableTunnel.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if let Kind::Device(Device::CableTunnel(a)) = &mut io.m(id).kind
            && let Some(x) = a.get_mut(slot as usize)
        {
            let old = std::mem::replace(x, amount);
            if amount != old {
                io.m(id).ensure_outputs_updated = true;
            }
        }
        base::io_state_changed(io, id, amount, slot);
    })
}

/// port: CableTunnel.UpdateOutputs — each output carries its own input.
pub fn tunnel_update_outputs(io: &mut Io, id: u64) {
    traced(io, "CableTunnel.UpdateOutputs", Some(id), Vec::new, |io| {
        if !base::should_update_outputs(io, id) || !io.n(id).ensure_outputs_updated {
            return;
        }
        let Kind::Device(Device::CableTunnel(a)) = io.n(id).kind.clone() else { return };
        for (i, amount) in a.iter().enumerate().take(io.n(id).outputs.len()) {
            if let Some(e) = io.connected(id, i, false) {
                let to = io.n(id).outputs[i].connected_to_slot;
                crate::virt::update_from_input(io, e, *amount, to);
            }
        }
    })
}

/// port: CommandBlock.IOStateChanged — the command runs on a rising edge while
/// `commands_enabled` (the host's convar check).
pub fn command_io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "CommandBlock.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        if let Kind::Device(Device::CommandBlock { current_power }) = &mut io.m(id).kind {
            let rising = amount != 0 && *current_power <= 0;
            *current_power = amount;
            if rising {
                io.host_invokes.push((id, RUN_COMMAND));
            }
        }
    })
}

/// port: ElectricFurnaceIO.DesiredPower — the parent oven must be On.
pub fn furnace_desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "ElectricFurnaceIO.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| match io.n(id).kind {
        Kind::Device(Device::FurnaceIo { consumption, parent_on: Some(true) }) => consumption,
        _ => 0,
    })
}

/// port: ElectricFurnaceIO.UpdateHasPower — the parent oven starts or stops cooking.
pub fn furnace_update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ElectricFurnaceIO.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_has_power(io, id, amount, slot);
        if let Kind::Device(Device::FurnaceIo { parent_on: Some(_), .. }) = io.n(id).kind {
            io.host_invokes.push((id, if amount > 0 { OVEN_START } else { OVEN_STOP }));
        }
    })
}

/// port: ModularCarGarage.RefreshOnOffState (from ServerInit, here the node's Init)
pub fn garage_refresh_on_off_state(io: &mut Io, id: u64) {
    traced(io, "ModularCarGarage.RefreshOnOffState", Some(id), Vec::new, |io| {
        let needs = matches!(io.n(id).kind, Kind::Device(Device::CarGarage { needs_electricity: true }));
        let on = !needs || io.n(id).current_energy >= io.n(id).consumption();
        if on != io.n(id).has(crate::graph::ON) {
            io.set_flag(id, crate::graph::ON, on);
        }
    })
}

/// port: ModularCarGarage.IOStateChanged
pub fn garage_io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ModularCarGarage.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        garage_refresh_on_off_state(io, id);
    })
}

/// The parent oven's `IsOn` (None: no parent) into the node.
pub fn set_furnace_parent(io: &mut Io, id: u64, on: Option<bool>) {
    // read first: see media::set_in_call
    if !matches!(io.n(id).kind, Kind::Device(Device::FurnaceIo { parent_on, .. }) if parent_on != on) {
        return;
    }
    if let Kind::Device(Device::FurnaceIo { parent_on, .. }) = &mut io.m(id).kind {
        *parent_on = on;
    }
}
