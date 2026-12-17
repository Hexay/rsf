//! ElectricSwitch, TimerSwitch, ElectricGenerator.

use crate::base::{self, mark_dirty, mark_dirty_force_update_outputs};
use crate::graph::{BUSY, Io, ON, RESERVED8, Send};
use crate::kind::{Generator, Kind, Timer};
use crate::trace::{flag, int, traced};
use crate::virt;

/// port: ElectricSwitch.WantsPower
pub fn switch_wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    traced(io, "ElectricSwitch.WantsPower", Some(id), || vec![("inputIndex", int(input))], |io| input == 0 && io.n(id).is_on())
}

/// SmartSwitch's power overrides are ElectricSwitch's, traced under its own name.
fn name(io: &Io, id: u64, method: &str) -> String {
    match io.recording() {
        false => String::new(),
        true if io.n(id).ty == "SmartSwitch" => format!("SmartSwitch.{method}"),
        true => format!("ElectricSwitch.{method}"),
    }
}

/// port: ElectricSwitch.GetPassthroughAmount
/// port: SmartSwitch.GetPassthroughAmount
pub fn switch_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    let f = name(io, id, "GetPassthroughAmount");
    traced(io, &f, Some(id), || vec![("outputSlot", int(slot))], |io| {
        if !io.n(id).is_on() { 0 } else { virt::get_current_energy(io, id) }
    })
}

/// port: ElectricSwitch.CalculateCurrentEnergy — only input 0 is power.
/// port: SmartSwitch.CalculateCurrentEnergy
pub fn switch_calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    let f = name(io, id, "CalculateCurrentEnergy");
    traced(io, &f, Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot != 0 { io.n(id).current_energy } else { base::calculate_current_energy(io, id, amount, slot) }
    })
}

/// port: ElectricSwitch.UpdateHasPower — inputs 1/2 switch on/off.
/// port: SmartSwitch.UpdateHasPower
pub fn switch_update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    let f = name(io, id, "UpdateHasPower");
    traced(io, &f, Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 1 && amount > 0 {
            virt::set_switch(io, id, true);
        }
        if slot == 2 && amount > 0 {
            virt::set_switch(io, id, false);
        }
        if slot == 0 {
            base::update_has_power(io, id, amount, slot);
        }
    })
}

/// port: ElectricSwitch.SetSwitch — On + Busy, `UnBusy` in 0.5 s (immediate network update: host's).
pub fn switch_set_switch(io: &mut Io, id: u64, state: bool) {
    if io.n(id).ty == "SmartSwitch" {
        return smart_switch_set_switch(io, id, state);
    }
    traced(io, "ElectricSwitch.SetSwitch", Some(id), || vec![("state", flag(state))], |io| {
        if state == io.n(id).is_on() {
            return;
        }
        io.m(id).set(ON, state);
        io.m(id).set(BUSY, true);
        io.invoke_in(id, "UnBusy", 0.5);
        io.send(id, Send::Immediate);
        mark_dirty(io, id);
    })
}

/// SmartSwitch's busy-clear invoke (its own method, spelled `Unbusy`).
pub const SMART_UNBUSY: &str = "Unbusy";

/// port: SmartSwitch.SetSwitch — ElectricSwitch's, but `Unbusy` and then `BroadcastValueChange`
/// (the companion app's, a no-op without app listeners: not hosted).
pub fn smart_switch_set_switch(io: &mut Io, id: u64, wants_on: bool) {
    traced(io, "SmartSwitch.SetSwitch", Some(id), || vec![("wantsOn", flag(wants_on))], |io| {
        if wants_on == io.n(id).is_on() {
            return;
        }
        io.m(id).set(ON, wants_on);
        io.m(id).set(BUSY, true);
        io.invoke_in(id, SMART_UNBUSY, 0.5);
        io.send(id, Send::Immediate);
        mark_dirty(io, id);
    })
}

/// port: ElectricSwitch.UnBusy
/// port: SmartSwitch.Unbusy — the same Busy clear with a network update.
pub fn switch_unbusy(io: &mut Io, id: u64) {
    io.set_flag(id, BUSY, false);
}

fn timer(io: &Io, id: u64) -> &Timer {
    match &io.n(id).kind {
        Kind::Timer(t) => t,
        _ => panic!("io node {id} is not a timer"),
    }
}

fn timer_mut(io: &mut Io, id: u64) -> &mut Timer {
    match &mut io.m(id).kind {
        Kind::Timer(t) => t,
        _ => panic!("io node {id} is not a timer"),
    }
}

/// port: TimerSwitch.WantsPassthroughPower
pub fn timer_wants_passthrough_power(io: &mut Io, id: u64) -> bool {
    traced(io, "TimerSwitch.WantsPassthroughPower", Some(id), Vec::new, |io| io.n(id).has(RESERVED8) && io.n(id).is_on())
}

/// port: TimerSwitch.GetPassthroughAmount
pub fn timer_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "TimerSwitch.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if !io.n(id).has(RESERVED8) || !io.n(id).is_on() { 0 } else { base::get_passthrough_amount(io, id, slot) }
    })
}

/// port: TimerSwitch.WantsPower
pub fn timer_wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    traced(io, "TimerSwitch.WantsPower", Some(id), || vec![("inputIndex", int(input))], |_| input == 0)
}

/// port: TimerSwitch.UpdateHasPower
pub fn timer_update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "TimerSwitch.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 0 {
            base::update_has_power(io, id, amount, slot);
        }
    })
}

/// port: TimerSwitch.UpdateFromInput — input 0 power (losing it ends a running timer), input 1 trigger.
pub fn timer_update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "TimerSwitch.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| match slot {
        0 => {
            base::update_from_input(io, id, amount, slot);
            let running = io.is_invoking(id, "AdvanceTime");
            if io.n(id).has(RESERVED8) {
                if timer(io, id).time_passed != 0.0 && !running {
                    io.m(id).set(ON, false);
                    timer_switch_pressed(io, id);
                }
            } else if running {
                timer_end(io, id);
                io.m(id).set(ON, false);
                io.send(id, Send::Flags);
            }
        }
        1 if timer(io, id).input1_amount != amount as f32 => {
            if amount > 0 {
                timer_switch_pressed(io, id);
            }
            timer_mut(io, id).input1_amount = amount as f32;
        }
        _ => {}
    })
}

/// port: TimerSwitch.SwitchPressed
pub fn timer_switch_pressed(io: &mut Io, id: u64) {
    traced(io, "TimerSwitch.SwitchPressed", Some(id), Vec::new, |io| {
        if !io.n(id).is_on() && io.n(id).has(RESERVED8) {
            timer_start(io, id);
            io.m(id).set(ON, true);
            mark_dirty(io, id);
        }
    })
}

/// port: TimerSwitch.AdvanceTime (every 0.1 s while running)
pub fn timer_advance(io: &mut Io, id: u64) {
    traced(io, "TimerSwitch.AdvanceTime", Some(id), Vec::new, |io| {
        let now = io.clock.realtime;
        let t = timer_mut(io, id);
        if t.time_passed < 0.0 {
            t.time_passed = 0.0;
        }
        t.time_passed = now - t.server_start_time;
        if t.time_passed >= t.timer_length {
            timer_end(io, id);
        }
    })
}

/// port: TimerSwitch.StartTimer
pub fn timer_start(io: &mut Io, id: u64) {
    traced(io, "TimerSwitch.StartTimer", Some(id), Vec::new, |io| {
        let now = io.clock.realtime;
        let t = timer_mut(io, id);
        t.server_start_time = now;
        t.time_passed = 0.0;
        io.invoke_repeating(id, "AdvanceTime", 0.0, 0.1);
    })
}

/// port: TimerSwitch.EndTimer
pub fn timer_end(io: &mut Io, id: u64) {
    traced(io, "TimerSwitch.EndTimer", Some(id), Vec::new, |io| {
        let t = timer_mut(io, id);
        t.server_start_time = 0.0;
        t.time_passed = 0.0;
        io.cancel_invoke(id, "AdvanceTime");
        io.m(id).set(ON, false);
        mark_dirty(io, id);
    })
}

/// port: ElectricSwitch.ResetIOState
pub fn switch_reset_io_state(io: &mut Io, id: u64) {
    traced(io, "ElectricSwitch.ResetIOState", Some(id), Vec::new, |io| io.set_flag(id, ON, false))
}

/// port: TimerSwitch.ResetIOState
pub fn timer_reset_io_state(io: &mut Io, id: u64) {
    traced(io, "TimerSwitch.ResetIOState", Some(id), Vec::new, |io| {
        base::reset_io_state(io, id);
        io.set_flag(id, ON, false);
        if io.is_invoking(id, "AdvanceTime") {
            timer_end(io, id);
        }
    })
}

fn generator(io: &Io, id: u64) -> &Generator {
    match &io.n(id).kind {
        Kind::Generator(g) => g,
        _ => panic!("io node {id} is not a generator"),
    }
}

/// port: ElectricGenerator.GetCurrentEnergy — `electricAmount`, gated by the powergrid stage.
pub fn generator_get_current_energy(io: &mut Io, id: u64) -> i32 {
    traced(io, "ElectricGenerator.GetCurrentEnergy", Some(id), Vec::new, |io| {
        let g = generator(io, id);
        let result = rsf_unity::cast::f32_i32(g.electric_amount);
        if g.required_powergrid_stage > 0 {
            if io.conv.powergrid() {
                return if g.current_powergrid_stage < g.required_powergrid_stage { 0 } else { result };
            }
            if g.if_powergrid_disabled == 0 {
                return 0;
            }
        }
        result
    })
}

/// port: ElectricGenerator.CalculateCurrentEnergy
pub fn generator_calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    traced(io, "ElectricGenerator.CalculateCurrentEnergy", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        generator_get_current_energy(io, id)
    })
}

/// port: ElectricGenerator.GetHasPower
pub fn generator_get_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) -> bool {
    traced(io, "ElectricGenerator.GetHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        let g = generator(io, id);
        if g.required_powergrid_stage > 0 {
            if io.conv.powergrid() {
                if g.current_powergrid_stage < g.required_powergrid_stage {
                    return false;
                }
            } else if g.if_powergrid_disabled == 0 {
                return false;
            }
        }
        base::get_has_power(io, id, amount, slot)
    })
}

/// port: ElectricGenerator.GetPassthroughAmount
pub fn generator_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "ElectricGenerator.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| generator_get_current_energy(io, id))
}

/// port: ElectricGenerator.UpdateOutputs — every output gets the full amount, no response time.
pub fn generator_update_outputs(io: &mut Io, id: u64) {
    traced(io, "ElectricGenerator.UpdateOutputs", Some(id), Vec::new, |io| {
        let e = generator_get_current_energy(io, id);
        io.m(id).current_energy = e;
        for i in 0..io.n(id).outputs.len() {
            let Some(to) = io.connected(id, i, false) else { continue };
            let slot = io.n(id).outputs[i].connected_to_slot;
            virt::update_from_input(io, to, e, slot);
        }
    })
}

/// port: ElectricGenerator.Server_OnPowergridStageChanged
pub fn generator_powergrid_stage_changed(io: &mut Io, id: u64, stage: i32) {
    if let Kind::Generator(g) = &mut io.m(id).kind {
        g.current_powergrid_stage = stage;
    }
    let e = generator_get_current_energy(io, id);
    io.m(id).current_energy = e;
    virt::update_has_power(io, id, e, 0);
    mark_dirty_force_update_outputs(io, id);
}
