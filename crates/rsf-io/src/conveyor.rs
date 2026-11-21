//! IndustrialConveyor's IO side: Power In (input 1) sets Reserved8 and its energy, Turn On (2) and
//! Turn Off (3) switch it; while On, `ScheduleMove` repeats (the host queues `RunConveyor`).
//! Outputs: Passthrough (1), Filter Fail (2, Reserved10), Filter Pass (3, Reserved9). Item
//! transfers, filters and buffers are the host's; `refresh` is `refreshInputOutputs`.

use crate::graph::{BUSY, Io, ON, RESERVED8, RESERVED9, Send};
use crate::kind::Kind;
use crate::trace::{flag, int, traced};

/// Invoke (vanilla's bare method name, as recorded) and host request: `IndustrialEntity.Queue.Add(this)`.
pub const SCHEDULE_MOVE: &str = "ScheduleMove";
pub const UNBUSY: &str = "Unbusy";
/// Host request after SetSwitch(true): `activeBuffers.Clear()`.
pub const SWITCHED_ON: &str = "IndustrialConveyor.SetSwitch(on)";
/// Host request after SetSwitch(false): also `lastFilterState = null`.
pub const SWITCHED_OFF: &str = "IndustrialConveyor.SetSwitch(off)";
/// `IndustrialConveyor.FilterFailFlag` (Reserved10).
pub const FILTER_FAIL: i32 = 0x40000;
/// `IndustrialConveyor.FilterPassFlag`.
pub const FILTER_PASS: i32 = RESERVED9;
/// `ConVar.Server.conveyorMoveFrequency`.
pub const FREQUENCY: f32 = 5.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Conveyor {
    pub was_on_when_power_lost: bool,
    pub refresh: bool,
}

fn state(io: &mut Io, id: u64) -> Option<&mut Conveyor> {
    match &mut io.m(id).kind {
        Kind::Conveyor(c) => Some(c),
        _ => None,
    }
}

/// port: IndustrialConveyor.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "IndustrialConveyor.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        crate::base::io_state_changed(io, id, amount, slot);
        if slot == 1 {
            let powered = amount >= io.n(id).consumption() && amount > 0;
            if io.n(id).has(RESERVED8) && io.n(id).is_on() && !powered
                && let Some(c) = state(io, id)
            {
                c.was_on_when_power_lost = true;
            }
            io.flags_scope(id, Some(Send::Update), |io| {
                let n = io.m(id);
                n.set(RESERVED8, powered);
                if !powered {
                    n.set(FILTER_PASS, false);
                    n.set(FILTER_FAIL, false);
                }
            });
            let n = io.m(id);
            n.current_energy = amount;
            n.ensure_outputs_updated = true;
            if amount <= 0 && io.n(id).is_on() {
                set_switch(io, id, false);
            }
            let was = state(io, id).is_some_and(|c| c.was_on_when_power_lost);
            if amount > 0 && was && !io.n(id).is_on() {
                set_switch(io, id, true);
                if let Some(c) = state(io, id) {
                    c.was_on_when_power_lost = false;
                }
            }
            crate::base::mark_dirty(io, id);
        }
        if slot == 2 && !io.n(id).is_on() && amount > 0 && io.n(id).has(RESERVED8) {
            set_switch(io, id, true);
        }
        if slot == 3 && io.n(id).is_on() && amount > 0 {
            set_switch(io, id, false);
        }
    })
}

/// port: IndustrialConveyor.SetSwitch — also the SvSwitch RPC's body (`!IsOn()`).
pub fn set_switch(io: &mut Io, id: u64, on: bool) {
    traced(io, "IndustrialConveyor.SetSwitch", Some(id), || vec![("wantsOn", flag(on))], |io| {
        if on == io.n(id).is_on() {
            return;
        }
        io.flags_scope(id, None, |io| {
            let n = io.m(id);
            n.set(ON, on);
            n.set(BUSY, true);
            n.set(FILTER_FAIL, false);
            n.set(FILTER_PASS, false);
        });
        io.host_invokes.push((id, if on { SWITCHED_ON } else { SWITCHED_OFF }));
        io.m(id).ensure_outputs_updated = true;
        io.invoke_in(id, UNBUSY, 0.5);
        io.send(id, Send::Immediate);
        crate::base::mark_dirty(io, id);
    })
}

/// port: IndustrialConveyor.Unbusy
pub fn unbusy(io: &mut Io, id: u64) {
    io.set_flag(id, BUSY, false);
}

/// port: IndustrialConveyor.OnFlagsChanged — On starts the repeating `ScheduleMove`, off stops it.
pub fn on_flags_changed(io: &mut Io, id: u64, old: i32) {
    let on = io.n(id).is_on();
    if (old & ON != 0) == on {
        return;
    }
    if on && FREQUENCY > 0.0 {
        io.invoke_randomized(id, SCHEDULE_MOVE, FREQUENCY, FREQUENCY, FREQUENCY * 0.5);
    } else {
        io.cancel_invoke(id, SCHEDULE_MOVE);
    }
}

/// port: IndustrialConveyor.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "IndustrialConveyor.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let energy = crate::virt::get_current_energy(io, id);
        let result = energy.min(1);
        match slot {
            2 if io.n(id).has(FILTER_FAIL) => result,
            3 if io.n(id).has(FILTER_PASS) => result,
            1 => energy,
            _ => 0,
        }
    })
}

/// port: IndustrialConveyor.RunConveyor's UpdateFilterPassthroughs — Reserved9 = `hasItems`,
/// Reserved10 = its negation, then outputs updated.
pub fn update_filter_passthroughs(io: &mut Io, id: u64, has_items: bool) {
    io.flags_scope(id, Some(Send::Update), |io| {
        let n = io.m(id);
        n.set(FILTER_PASS, has_items);
        n.set(FILTER_FAIL, !has_items);
    });
    io.m(id).ensure_outputs_updated = true;
    crate::base::mark_dirty(io, id);
}

/// Takes `refreshInputOutputs`.
pub fn take_refresh(io: &mut Io, id: u64) -> bool {
    state(io, id).is_some_and(|c| std::mem::take(&mut c.refresh))
}

/// port: IOEntity.NotifyIndustrialNetworkChanged() — `OnIndustrialNetworkChanged` (only the
/// conveyor's: `refresh`) on `id` and everything its industrial slots reach, both ways, depth 128.
pub fn notify_industrial_network_changed(io: &mut Io, id: u64) {
    on_network_changed(io, id);
    for input in [true, false] {
        let mut seen = Vec::new();
        walk(io, id, input, 128, &mut seen);
    }
}

fn walk(io: &mut Io, id: u64, input: bool, depth: i32, seen: &mut Vec<u64>) {
    if depth <= 0 || seen.contains(&id) {
        return;
    }
    if !seen.is_empty() {
        on_network_changed(io, id);
    }
    seen.push(id);
    let n = io.n(id).inputs.len().max(io.n(id).outputs.len());
    for k in 0..n {
        let slots = if input { &io.n(id).inputs } else { &io.n(id).outputs };
        if slots.get(k).is_some_and(|s| s.ty == crate::graph::IoType::Industrial)
            && let Some(far) = io.connected(id, k, input)
        {
            walk(io, far, input, depth - 1, seen);
        }
    }
}

fn on_network_changed(io: &mut Io, id: u64) {
    if let Some(c) = state(io, id) {
        c.refresh = true;
    }
}
