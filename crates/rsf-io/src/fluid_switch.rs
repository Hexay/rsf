//! FluidSwitch (ElectricSwitch): water in slot 0 passes while On; slot 1 toggles it, slot 2
//! powers its pump (Reserved6: no gravity limit). A gravity source; consumes nothing.

use crate::base::send_changed_to_root;
use crate::graph::{Io, RESERVED6, Send};
use crate::kind::Kind;
use crate::trace::{flag, int, traced};

/// `FluidSwitch.DelayedSendChanged`.
pub const DELAYED_SEND_CHANGED: &str = "DelayedSendChanged";

/// `pumpEnabled`, `lastToggleInput`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FluidSwitch {
    pub pump_enabled: bool,
    pub last_toggle_input: i32,
}

fn fs(io: &mut Io, id: u64) -> Option<&mut FluidSwitch> {
    match &mut io.m(id).kind {
        Kind::FluidSwitch(x) => Some(x),
        _ => None,
    }
}

/// port: FluidSwitch.IOStateChanged — replaces ElectricSwitch's.
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "FluidSwitch.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 1 && fs(io, id).is_some_and(|x| x.last_toggle_input != amount) {
            if let Some(x) = fs(io, id) {
                x.last_toggle_input = amount;
            }
            set_switch(io, id, amount > 0);
        }
        if slot != 2 {
            return;
        }
        let Some(x) = fs(io, id) else { return };
        let was = x.pump_enabled;
        x.pump_enabled = amount > 0;
        if was != x.pump_enabled {
            io.m(id).last_passthrough_energy = -1;
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED6, amount > 0));
            send_changed_to_root(io, id, true);
        }
    })
}

/// port: FluidSwitch.SetSwitch — ElectricSwitch's, then `DelayedSendChanged` in 2 × responsetime.
pub fn set_switch(io: &mut Io, id: u64, on: bool) {
    traced(io, "FluidSwitch.SetSwitch", Some(id), || vec![("wantsOn", flag(on))], |io| {
        crate::switches::switch_set_switch(io, id, on);
        let t = io.conv.responsetime * 2.0;
        io.invoke_in(id, DELAYED_SEND_CHANGED, t);
    })
}

/// port: FluidSwitch.DelayedSendChanged
pub fn delayed_send_changed(io: &mut Io, id: u64) {
    traced(io, "FluidSwitch.DelayedSendChanged", Some(id), Vec::new, |io| send_changed_to_root(io, id, true))
}

/// port: FluidSwitch.GetPassthroughAmount — output 0 only.
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "FluidSwitch.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if slot == 0 && io.n(id).is_on() { crate::virt::get_current_energy(io, id) } else { 0 }
    })
}
