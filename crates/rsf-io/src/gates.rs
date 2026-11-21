//! Logic gates: ANDSwitch, ORSwitch, XORSwitch, ElectricalCombiner, ElectricalBlocker.

use crate::base::{self, mark_dirty};
use crate::conn::is_connected_to;
use crate::graph::{Io, ON, RESERVED1, RESERVED2, RESERVED3, RESERVED4, RESERVED7, RESERVED8, Send};
use crate::kind::{Kind, Pair};
use crate::trace::{flag, int, traced};

fn class(io: &Io, id: u64) -> &'static str {
    match io.n(id).kind {
        Kind::And(_) => "ANDSwitch",
        Kind::Or(_) => "ORSwitch",
        Kind::Xor(_) => "XORSwitch",
        Kind::Combiner(_) => "ElectricalCombiner",
        Kind::Blocker(_) | Kind::Rand(_) => "ElectricalBlocker",
        _ => "IOEntity",
    }
}

/// `Class.method` for the trace; empty (no allocation) when nothing records.
fn name(io: &Io, id: u64, method: &str) -> String {
    if !io.recording() { String::new() } else { format!("{}.{method}", class(io, id)) }
}

/// The two-input gates' amounts.
fn pair(io: &Io, id: u64) -> (i32, i32) {
    match &io.n(id).kind {
        Kind::And(p) | Kind::Or(p) | Kind::Blocker(p) => (p.input1_amount, p.input2_amount),
        Kind::Xor(x) => (x.input1_amount, x.input2_amount),
        Kind::Combiner(c) => (c[0], c[1]),
        Kind::Rand(r) => (r.input1_amount, r.input2_amount),
        _ => (0, 0),
    }
}

fn pair_mut(io: &mut Io, id: u64) -> Option<&mut Pair> {
    match &mut io.m(id).kind {
        Kind::And(p) | Kind::Or(p) | Kind::Blocker(p) => Some(p),
        _ => None,
    }
}

fn set_flags(io: &mut Io, id: u64, mode: Option<Send>, a: i32, b: i32, sum: i32, both: bool) {
    io.flags_scope(id, mode, |io| {
        let n = io.m(id);
        n.set(RESERVED1, a > 0);
        n.set(RESERVED2, b > 0);
        n.set(RESERVED3, sum > 0);
        n.set(RESERVED4, both);
        n.set(ON, sum > 0);
    })
}

/// port: ANDSwitch.UpdateHasPower
/// port: ORSwitch.UpdateHasPower
/// port: XORSwitch.UpdateHasPower
/// port: ElectricalCombiner.UpdateHasPower (input 1 or 2)
/// port: ElectricalBlocker.UpdateHasPower (input 2)
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    let f = name(io, id, "UpdateHasPower");
    traced(io, &f, Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        let (a, b) = pair(io, id);
        let p = if matches!(io.n(id).kind, Kind::Blocker(_) | Kind::Rand(_)) { b > 0 } else { a > 0 || b > 0 };
        io.m(id).set(RESERVED8, p);
    })
}

/// port: ORSwitch.IOStateChanged
/// port: XORSwitch.IOStateChanged
/// port: ElectricalBlocker.IOStateChanged (base only)
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    let f = name(io, id, "IOStateChanged");
    traced(io, &f, Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| base::io_state_changed(io, id, amount, slot))
}

/// port: ANDSwitch.WantsPower
/// port: ORSwitch.WantsPower
/// port: XORSwitch.WantsPower
/// port: ElectricalBlocker.WantsPower
pub fn wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    let f = name(io, id, "WantsPower");
    traced(io, &f, Some(id), || vec![("inputIndex", int(input))], |io| {
        let (a, b) = pair(io, id);
        let larger = |i: i32| if a == b { i == 0 } else { i == if a <= b { 1 } else { 0 } };
        match io.n(id).kind {
            Kind::And(_) => a != 0 && b != 0 && larger(input),
            Kind::Or(_) => base::is_flickering(io, id) || ((a != 0 || b != 0) && larger(input)),
            Kind::Xor(_) => (a > 0) != (b > 0),
            _ => {
                if input != 0 || !base::is_flickering(io, id) {
                    !io.n(id).is_on()
                } else {
                    true
                }
            }
        }
    })
}

/// port: ANDSwitch.GetPassthroughAmount
/// port: ORSwitch.GetPassthroughAmount
/// port: XORSwitch.GetPassthroughAmount
/// port: ElectricalCombiner.GetPassthroughAmount
/// port: ElectricalBlocker.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    let f = name(io, id, "GetPassthroughAmount");
    traced(io, &f, Some(id), || vec![("outputSlot", int(slot))], |io| {
        let (a, b) = pair(io, id);
        match &io.n(id).kind {
            Kind::And(_) => {
                if a <= 0 || b <= 0 {
                    0
                } else {
                    a.max(b)
                }
            }
            Kind::Or(_) => a.max(b).max(0),
            Kind::Xor(x) => {
                let n = io.n(id);
                if (n.has(RESERVED1) && !x.input1_set) || (n.has(RESERVED2) && !x.input2_set) || (a > 0 && b > 0) {
                    0
                } else {
                    a.max(b).max(0)
                }
            }
            Kind::Combiner(c) => c[0] + c[1] + c[2],
            _ => {
                let on = io.n(id).is_on();
                base::get_passthrough_amount(io, id, slot) * if on { 0 } else { 1 }
            }
        }
    })
}

/// port: ANDSwitch.UpdateFromInput
pub fn and_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ANDSwitch.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("slot", int(slot))], |io| {
        store(io, id, slot, amount);
        let (a, b) = pair(io, id);
        let sum = if a > 0 && b > 0 { a + b } else { 0 };
        set_flags(io, id, Some(Send::Flags), a, b, sum, a > 0 && b > 0);
        base::update_from_input(io, id, amount, slot);
    })
}

/// port: ORSwitch.UpdateFromInput — a loop back into its own input counts as 0.
pub fn or_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ORSwitch.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("slot", int(slot))], |io| {
        let depth = io.conv.backtracking;
        let amount = if is_connected_to(io, id, id, Some(slot), depth, false) { 0 } else { amount };
        store(io, id, slot, amount);
        let (a, b) = pair(io, id);
        set_flags(io, id, Some(Send::Flags), a, b, a + b, a > 0 || b > 0);
        base::update_from_input(io, id, amount, slot);
    })
}

fn store(io: &mut Io, id: u64, slot: i32, amount: i32) {
    if let Some(p) = pair_mut(io, id) {
        match slot {
            0 => p.input1_amount = amount,
            1 => p.input2_amount = amount,
            _ => {}
        }
    }
}

/// port: XORSwitch.get_actionUpdateFlagsDelayed — the cached delegate: its invoke key.
pub const UPDATE_FLAGS_DELAYED: &str = "UpdateFlags_Delayed";

/// port: XORSwitch.UpdateFromInput — the first input of a fresh gate defers its flags 0.1 s.
pub fn xor_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "XORSwitch.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("slot", int(slot))], |io| io.flags_scope(id, Some(Send::Update), |io| {
        let depth = io.conv.backtracking;
        let looped = amount > 0 && is_connected_to(io, id, id, Some(slot), depth, false);
        let amount = if looped { 0 } else { amount };
        io.m(id).set(RESERVED7, looped);
        let first = match &mut io.m(id).kind {
            Kind::Xor(x) => {
                match slot {
                    0 => (x.input1_set, x.input1_amount) = (true, amount),
                    1 => (x.input2_set, x.input2_amount) = (true, amount),
                    _ => {}
                }
                std::mem::replace(&mut x.first_run, false)
            }
            _ => false,
        };
        if first {
            if !io.is_invoking(id, UPDATE_FLAGS_DELAYED) {
                io.invoke_in(id, UPDATE_FLAGS_DELAYED, 0.1);
            }
        } else {
            xor_update_flags(io, id, false);
        }
        base::update_from_input(io, id, amount, slot);
    }))
}

/// port: XORSwitch.UpdateFlags (and UpdateFlags_Delayed with `network`)
pub fn xor_update_flags(io: &mut Io, id: u64, network: bool) {
    traced(io, "XORSwitch.UpdateFlags", Some(id), || vec![("networkUpdate", flag(network))], |io| {
        let (a, b) = pair(io, id);
        let num = if a <= 0 || b <= 0 { a.max(b) } else { 0 };
        set_flags(io, id, network.then_some(Send::Flags), a, b, num, a > 0 || b > 0);
    })
}

/// port: ElectricalCombiner.UpdateFromInput — passes the sum on as its own input amount.
pub fn combiner_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ElectricalCombiner.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("slot", int(slot))], |io| io.flags_scope(id, Some(Send::Flags), |io| {
        let depth = io.conv.backtracking * 2;
        let looped = amount > 0 && is_connected_to(io, id, id, Some(slot), depth, true);
        let amount = if looped { 0 } else { amount };
        io.m(id).set(RESERVED7, looped);
        let c = match &mut io.m(id).kind {
            Kind::Combiner(c) => {
                if (0..3).contains(&slot) {
                    c[slot as usize] = amount;
                }
                *c
            }
            _ => [0; 3],
        };
        let sum = c[0] + c[1] + c[2];
        set_flags(io, id, None, c[0], c[1], sum, c[0] > 0 || c[1] > 0 || c[2] > 0);
        base::update_from_input(io, id, sum, slot);
    }))
}

/// port: ElectricalBlocker.UpdateFromInput — input 1 blocks, input 0 is power.
pub fn blocker_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    if matches!(io.n(id).kind, Kind::Rand(_)) {
        return crate::logic::rand_blocker_update_from_input(io, id, amount, slot);
    }
    traced(io, "ElectricalBlocker.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| match slot {
        1 => {
            store(io, id, 0, amount);
            blocker_update_blocked(io, id);
        }
        0 => {
            store(io, id, 1, amount);
            base::update_from_input(io, id, amount, slot);
        }
        _ => {}
    })
}

/// port: ElectricalBlocker.UpdateBlocked
pub fn blocker_update_blocked(io: &mut Io, id: u64) {
    traced(io, "ElectricalBlocker.UpdateBlocked", Some(id), Vec::new, |io| {
        let was = io.n(id).is_on();
        let a = pair(io, id).0;
        io.m(id).set(ON, a > 0);
        if was != io.n(id).is_on() {
            mark_dirty(io, id);
        }
    })
}
