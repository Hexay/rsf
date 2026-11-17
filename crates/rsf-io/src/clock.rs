//! DigitalClock: On follows power; a matching alarm on the TOD minute (the host's: alarms, RPCs,
//! save) rings for 5 s, and only while ringing does it pass power on.

use crate::base::{self, mark_dirty};
use crate::graph::{Io, ON, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// `DigitalClock.StopRinging`; the host sends `RPC_StopRinging`.
pub const STOP_RINGING: &str = "DigitalClock.StopRinging";

fn ringing(io: &mut Io, id: u64) -> Option<&mut bool> {
    match &mut io.m(id).kind {
        Kind::Clock { is_ringing } => Some(is_ringing),
        _ => None,
    }
}

/// port: DigitalClock.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "DigitalClock.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if ringing(io, id).is_some_and(|r| *r) { base::get_passthrough_amount(io, id, slot) } else { 0 }
    })
}

/// port: DigitalClock.UpdateHasPower
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "DigitalClock.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_has_power(io, id, amount, slot);
        if amount == 0 {
            reset_io_state(io, id);
        }
        let on = io.n(id).has(RESERVED8);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, on));
    })
}

/// port: DigitalClock.ResetIOState
pub fn reset_io_state(io: &mut Io, id: u64) {
    traced(io, "DigitalClock.ResetIOState", Some(id), Vec::new, |io| {
        if let Some(r) = ringing(io, id) {
            *r = false;
        }
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, false));
    })
}

/// port: DigitalClock.Ring — the host sends `RPC_StartRinging`.
pub fn ring(io: &mut Io, id: u64) {
    traced(io, "DigitalClock.Ring", Some(id), Vec::new, |io| {
        if let Some(r) = ringing(io, id) {
            *r = true;
        }
        io.invoke_in(id, STOP_RINGING, 5.0);
        mark_dirty(io, id);
    })
}

/// port: DigitalClock.StopRinging — the RPC is the host's (a host invoke after this).
pub fn stop_ringing(io: &mut Io, id: u64) {
    traced(io, "DigitalClock.StopRinging", Some(id), Vec::new, |io| {
        if let Some(r) = ringing(io, id) {
            *r = false;
        }
        io.host_invokes.push((id, STOP_RINGING));
        mark_dirty(io, id);
    })
}
