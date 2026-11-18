//! StorageMonitor (on a container's slot): any add / remove / stack change of the parent's
//! inventory (the host's) turns it On for 0.5 s while powered; On passes 1 out of slot 0, the
//! rest out of slot 1. `BroadcastValueChange` is companion-app only.

use crate::base::{self, mark_dirty};
use crate::graph::{Io, ON, RESERVED8, Send};
use crate::trace::{int, traced};

/// `StorageMonitor.ResetSwitch`, an invoke.
pub const RESET_SWITCH: &str = "StorageMonitor.ResetSwitch";

/// port: StorageMonitor.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "StorageMonitor.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let on = io.n(id).has(ON);
        match slot {
            0 if on => base::get_current_energy(io, id).min(1),
            1 if on => base::get_current_energy(io, id) - 1,
            1 => base::get_current_energy(io, id),
            _ => 0,
        }
    })
}

/// port: StorageMonitor.OnContainerChanged
pub fn on_container_changed(io: &mut Io, id: u64) {
    traced(io, "StorageMonitor.OnContainerChanged", Some(id), Vec::new, |io| {
        if !io.n(id).has(RESERVED8) {
            return;
        }
        io.invoke_in(id, RESET_SWITCH, 0.5);
        if !io.n(id).has(ON) {
            io.m(id).set(ON, true);
            io.send(id, Send::Flags);
            mark_dirty(io, id);
        }
    })
}

/// port: StorageMonitor.ResetSwitch
pub fn reset_switch(io: &mut Io, id: u64) {
    traced(io, "StorageMonitor.ResetSwitch", Some(id), Vec::new, |io| {
        io.m(id).set(ON, false);
        io.send(id, Send::Flags);
        mark_dirty(io, id);
    })
}
