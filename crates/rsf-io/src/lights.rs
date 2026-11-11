//! SimpleLight and its subclasses (PanelLight, OrientableLight): On follows HasPower.

use crate::base;
use crate::graph::{Io, ON, RESERVED8, Send};
use crate::trace::{int, traced};

/// port: SimpleLight.ResetIOState
pub fn reset_io_state(io: &mut Io, id: u64) {
    traced(io, "SimpleLight.ResetIOState", Some(id), Vec::new, |io| {
        base::reset_io_state(io, id);
        if io.n(id).has(ON) {
            io.m(id).set(ON, false);
            io.send(id, Send::Flags);
        }
    })
}

/// port: SimpleLight.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "SimpleLight.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        let powered = io.n(id).has(RESERVED8);
        if io.n(id).has(ON) != powered {
            io.m(id).set(ON, powered);
            io.send(id, Send::Flags);
        }
    })
}
