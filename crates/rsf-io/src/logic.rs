//! Stateful logic: ElectricalDFlipFlop (memory cell), PowerCounter, RANDSwitch (an
//! ElectricalBlocker whose block is a coin flip).

use crate::base::{self, mark_dirty, mark_dirty_force_update_outputs};
use crate::graph::{Io, ON, RESERVED3, RESERVED7, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};
use crate::virt;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlipFlop {
    pub set_amount: i32,
    pub reset_amount: i32,
    pub toggle_amount: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Counter {
    pub counter_number: i32,
    pub target_counter_number: i32,
    pub reset_target_number: i32,
}

impl Default for Counter {
    fn default() -> Self {
        Self { counter_number: 0, target_counter_number: 10, reset_target_number: 0 }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RandSwitch {
    pub input1_amount: i32,
    pub input2_amount: i32,
    pub rand: bool,
}

fn args(amount: i32, slot: i32) -> impl FnOnce() -> Vec<(&'static str, serde_json::Value)> {
    move || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))]
}

fn ff(io: &mut Io, id: u64) -> &mut FlipFlop {
    match &mut io.m(id).kind {
        Kind::FlipFlop(f) => f,
        k => panic!("{id} is not an ElectricalDFlipFlop: {k:?}"),
    }
}

fn ctr(io: &mut Io, id: u64) -> &mut Counter {
    match &mut io.m(id).kind {
        Kind::Counter(c) => c,
        k => panic!("{id} is not a PowerCounter: {k:?}"),
    }
}

fn rs(io: &mut Io, id: u64) -> &mut RandSwitch {
    match &mut io.m(id).kind {
        Kind::Rand(r) => r,
        k => panic!("{id} is not a RANDSwitch: {k:?}"),
    }
}

/// port: IOEntity.OutputsConnectedTo — `ConsiderConnectedTo` is false outside liquids.
pub fn outputs_connected_to(io: &Io, id: u64, target: u64, depth: i32, slot: i32) -> bool {
    crate::trace::mark("IOEntity.OutputsConnectedTo");
    if depth <= 0 {
        return false;
    }
    let (from, to) = if slot >= 0 { (slot as usize, slot as usize + 1) } else { (0, io.n(id).outputs.len()) };
    (from..to.min(io.n(id).outputs.len())).any(|i| match io.connected(id, i, false) {
        Some(e) => e == target || outputs_connected_to(io, e, target, depth - 1, -1),
        None => false,
    })
}

/// port: ElectricalDFlipFlop.UpdateHasPower (ElectricalDFlipFlop, PowerCounter: input 0 only)
pub fn update_has_power_slot0(io: &mut Io, id: u64, amount: i32, slot: i32) {
    let f = if matches!(io.n(id).kind, Kind::Counter(_)) { "PowerCounter.UpdateHasPower" } else { "ElectricalDFlipFlop.UpdateHasPower" };
    traced(io, f, Some(id), args(amount, slot), |io| {
        if slot == 0 {
            base::update_has_power(io, id, amount, slot);
        }
    })
}

/// port: ElectricalDFlipFlop.GetDesiredState
pub fn desired_state(io: &mut Io, id: u64) -> bool {
    traced(io, "ElectricalDFlipFlop.GetDesiredState", Some(id), Vec::new, |io| {
        let f = ff(io, id).clone();
        let on = io.n(id).is_on();
        match (f.set_amount > 0, f.reset_amount > 0) {
            (true, _) => true,
            (false, true) => false,
            (false, false) if f.toggle_amount > 0 => !on,
            (false, false) => on,
        }
    })
}

/// port: ElectricalDFlipFlop.UpdateState
pub fn ff_update_state(io: &mut Io, id: u64) {
    traced(io, "ElectricalDFlipFlop.UpdateState", Some(id), Vec::new, |io| {
        if !io.n(id).has(RESERVED8) {
            return;
        }
        let was = io.n(id).is_on();
        let want = desired_state(io, id);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, want));
        if was != io.n(id).is_on() {
            mark_dirty_force_update_outputs(io, id);
        }
    })
}

/// port: ElectricalDFlipFlop.DetectShortCircuit — two outputs loop back to the cell.
fn detect_short_circuit(io: &mut Io, id: u64) -> bool {
    crate::trace::mark("ElectricalDFlipFlop.DetectShortCircuit");
    let depth = io.conv.backtracking;
    (0..io.n(id).outputs.len()).filter(|&i| outputs_connected_to(io, id, id, depth, i as i32)).take(2).count() >= 2
}

/// port: ElectricalDFlipFlop.UpdateFromInput — set/reset/toggle on inputs 1–3; two outputs
/// looping back to it short the cell (Reserved7, inputs read as 0).
pub fn ff_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ElectricalDFlipFlop.UpdateFromInput", Some(id), args(amount, slot), |io| {
        let short = detect_short_circuit(io, id);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED7, short));
        let amount = if short && amount > 0 { 0 } else { amount };
        let changed = match slot {
            1 => std::mem::replace(&mut ff(io, id).set_amount, amount) != amount,
            2 => std::mem::replace(&mut ff(io, id).reset_amount, amount) != amount,
            3 => std::mem::replace(&mut ff(io, id).toggle_amount, amount) != amount,
            0 => {
                base::update_from_input(io, id, amount, slot);
                ff_update_state(io, id);
                false
            }
            _ => false,
        };
        if changed {
            ff_update_state(io, id);
        }
    })
}

/// port: ElectricalDFlipFlop.AllowDrainFrom
fn ff_allow_drain_from(io: &mut Io, id: u64, slot: i32) -> bool {
    crate::trace::mark("ElectricalDFlipFlop.AllowDrainFrom");
    if slot == -1 || base::is_flickering(io, id) {
        return true;
    }
    if io.n(id).is_on() { slot == 0 } else { slot == 1 }
}

/// port: ElectricalDFlipFlop.GetPassthroughAmount
pub fn ff_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "ElectricalDFlipFlop.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let r = io.n(id).current_energy.max(0);
        if slot == -1 || ff_allow_drain_from(io, id, slot) { r } else { 0 }
    })
}

/// port: ElectricalDFlipFlop.UpdateOutputs — output 0 while on, 1 while off (ensureOutputsUpdated
/// stays set, as vanilla leaves it).
pub fn ff_update_outputs(io: &mut Io, id: u64) {
    traced(io, "ElectricalDFlipFlop.UpdateOutputs", Some(id), Vec::new, |io| {
        if !base::should_update_outputs(io, id) || !io.n(id).ensure_outputs_updated {
            return;
        }
        let amount = ff_get_passthrough_amount(io, id, -1);
        for (i, live) in [(0usize, true), (1, false)] {
            let Some(e) = io.connected(id, i, false) else { continue };
            let on = io.n(id).is_on();
            let to = io.n(id).outputs[i].connected_to_slot;
            virt::update_from_input(io, e, if on == live { amount } else { 0 }, to);
        }
    })
}

/// port: PowerCounter.UpdateFromInput — inputs 1/2/3 count up, down, reset (counter display only).
pub fn counter_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "PowerCounter.UpdateFromInput", Some(id), args(amount, slot), |io| {
        if !io.n(id).has(RESERVED3) && amount > 0 && slot != 0 {
            let c = ctr(io, id);
            let old = c.counter_number;
            match slot {
                1 => c.counter_number += 1,
                2 => c.counter_number = (c.counter_number - 1).max(0),
                3 => c.counter_number = c.reset_target_number,
                _ => {}
            }
            c.counter_number = c.counter_number.clamp(0, 999);
            if old != c.counter_number {
                mark_dirty(io, id);
                io.send(id, Send::Update);
            }
        }
        if slot == 0 {
            base::update_from_input(io, id, amount, slot);
        }
    })
}

/// PowerCounter.SERVER_SetTarget's state change (the RPC is the host's): clamped, then MarkDirty.
pub fn counter_set_target(io: &mut Io, id: u64, target: i32, reset: i32) {
    let c = ctr(io, id);
    c.target_counter_number = target.clamp(1, 999);
    c.reset_target_number = reset.clamp(0, 999);
    mark_dirty(io, id);
}

/// port: PowerCounter.GetPassthroughAmount
pub fn counter_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "PowerCounter.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if io.n(id).has(RESERVED3) {
            return virt::get_current_energy(io, id);
        }
        let c = ctr(io, id).clone();
        if c.counter_number >= c.target_counter_number { base::get_passthrough_amount(io, id, slot) } else { 0 }
    })
}

/// port: PowerCounter.WantsPower
pub fn counter_wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    traced(io, "PowerCounter.WantsPower", Some(id), || vec![("inputIndex", int(input))], |io| {
        if input != 0 {
            return false;
        }
        let c = ctr(io, id).clone();
        io.n(id).has(RESERVED3) || c.counter_number >= c.target_counter_number
    })
}

/// port: RANDSwitch.RandomRoll
pub fn random_roll(io: &mut Io, id: u64) -> bool {
    traced(io, "RANDSwitch.RandomRoll", Some(id), Vec::new, |io| io.range_int("RANDSwitch.RandomRoll", 0, 2) == 1)
}

/// port: RANDSwitch.UpdateBlocked — On and Reserved8 follow the roll, then the blocker's
/// `UpdateHasPower` sets Reserved8 to input 0's power.
pub fn rand_update_blocked(io: &mut Io, id: u64) {
    traced(io, "RANDSwitch.UpdateBlocked", Some(id), Vec::new, |io| {
        let was = io.n(id).is_on();
        let r = rs(io, id).clone();
        io.m(id).set(ON, r.rand);
        io.m(id).set(RESERVED8, r.rand);
        virt::update_has_power(io, id, r.input1_amount + r.input2_amount, 1);
        if was != io.n(id).is_on() {
            mark_dirty(io, id);
        }
    })
}

/// port: RANDSwitch.UpdateFromInput — power on input 1 rolls, input 2 clears the roll; input 1
/// then also goes through ElectricalBlocker's (amount stored, blocked again).
pub fn rand_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "RANDSwitch.UpdateFromInput", Some(id), args(amount, slot), |io| {
        if slot == 1 && amount > 0 {
            rs(io, id).input1_amount = amount;
            let roll = random_roll(io, id);
            rs(io, id).rand = roll;
            rand_update_blocked(io, id);
        }
        if slot == 2 {
            if amount > 0 {
                rs(io, id).rand = false;
                rand_update_blocked(io, id);
            }
            return;
        }
        rand_blocker_update_from_input(io, id, amount, slot);
    })
}

/// port: ElectricalBlocker.UpdateFromInput (a RANDSwitch's: `UpdateBlocked` is RANDSwitch's)
pub fn rand_blocker_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ElectricalBlocker.UpdateFromInput", Some(id), args(amount, slot), |io| match slot {
        1 => {
            rs(io, id).input1_amount = amount;
            rand_update_blocked(io, id);
        }
        0 => {
            rs(io, id).input2_amount = amount;
            base::update_from_input(io, id, amount, slot);
        }
        _ => {}
    })
}

/// port: RANDSwitch.GetPassthroughAmount
pub fn rand_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "RANDSwitch.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let on = io.n(id).is_on();
        virt::get_current_energy(io, id) * i32::from(on)
    })
}

/// port: RANDSwitch.WantsPower
pub fn rand_wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    traced(io, "RANDSwitch.WantsPower", Some(id), || vec![("inputIndex", int(input))], |io| input == 0 && io.n(id).is_on())
}
