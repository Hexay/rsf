//! ElectricBattery: charge from input 0, discharge through output 0 (output 1 = the "full" aux line).

use crate::base::{self, is_flickering, mark_dirty, mark_dirty_force_update_outputs};
use crate::graph::{Io, IoType, ON, RESERVED5, RESERVED6, RESERVED9, Send};
use crate::kind::{Battery, Kind};
use crate::trace::{flag, float, int, traced};
use crate::virt;

fn b(io: &Io, id: u64) -> &Battery {
    match &io.n(id).kind {
        Kind::Battery(b) => b,
        _ => panic!("io node {id} is not a battery"),
    }
}

fn bm(io: &mut Io, id: u64) -> &mut Battery {
    match &mut io.m(id).kind {
        Kind::Battery(b) => b,
        _ => panic!("io node {id} is not a battery"),
    }
}

use rsf_unity::mathf::floor_to_int;

/// port: ElectricBattery.GetCurrentEnergy
pub fn get_current_energy(io: &mut Io, id: u64) -> i32 {
    traced(io, "ElectricBattery.GetCurrentEnergy", Some(id), Vec::new, |io| io.n(id).current_energy)
}

/// port: ElectricBattery.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "ElectricBattery.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let n = io.n(id);
        let bt = b(io, id);
        match slot {
            0 if n.is_on() => floor_to_int(bt.max_output as f32 * if bt.rust_watt_seconds >= 1.0 { 1.0 } else { 0.0 }),
            1 if n.has(RESERVED9) => 1,
            _ => 0,
        }
    })
}

/// port: ElectricBattery.WantsPower
pub fn wants_power(io: &mut Io, id: u64, input: i32) -> bool {
    traced(io, "ElectricBattery.WantsPower", Some(id), || vec![("inputIndex", int(input))], |io| {
        let bt = b(io, id);
        bt.rust_watt_seconds < bt.max_capactiy_seconds
    })
}

/// port: ElectricBattery.DesiredPower — what charging may draw.
pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "ElectricBattery.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| {
        let bt = b(io, id);
        if bt.rust_watt_seconds >= bt.max_capactiy_seconds {
            return 0;
        }
        let cap = floor_to_int(bt.max_output as f32 * bt.maximum_inbound_energy_ratio);
        if !is_flickering(io, id) { io.n(id).current_energy.min(cap) } else { highest_input(io, id) }
    })
}

/// port: ElectricBattery.GetHighestInputFromHistory
fn highest_input(io: &Io, id: u64) -> i32 {
    b(io, id).input_history.iter().fold(0, |m, &x| if x > m { x } else { m })
}

/// port: ElectricBattery.IOStateChanged — flicker history; (re)arms or stops `AddCharge`.
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ElectricBattery.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::io_state_changed(io, id, amount, slot);
        if is_flickering(io, id) {
            let h = &mut bm(io, id).input_history;
            if h.len() >= 5 {
                h.remove(0);
            }
            h.push(amount);
        }
        if slot == 0 && b(io, id).rechargable {
            if !io.n(id).has(crate::graph::RESERVED8) && !is_flickering(io, id) {
                io.cancel_invoke(id, "AddCharge");
                bm(io, id).last_charge_in = 0.0;
            } else if !io.is_invoking(id, "AddCharge") {
                io.invoke_randomized(id, "AddCharge", 1.0, 1.0, 0.1);
            }
        }
    })
}

/// port: ElectricBattery.OnCircuitChanged
pub fn on_circuit_changed(io: &mut Io, id: u64, force: bool) {
    traced(io, "ElectricBattery.OnCircuitChanged", Some(id), || vec![("forceUpdate", flag(force))], |io| {
        base::on_circuit_changed(io, id, force);
        let d = get_drain(io, id);
        bm(io, id).active_drain = d;
    })
}

/// port: ElectricBattery.GetDrain — what the outputs' consumers want, capped at `maxOutput` (aux: 1).
/// Vanilla sums over a HashSet; the cap makes the order irrelevant to the result.
pub fn get_drain(io: &mut Io, id: u64) -> i32 {
    traced(io, "ElectricBattery.GetDrain", Some(id), Vec::new, |io| {
        let main = reached(io, id, 0);
        let mut aux = 0;
        if io.n(id).has(RESERVED9) {
            for (e, i) in reached(io, id, 1) {
                if should_drain(io, e, id) {
                    aux += virt::desired_power(io, e, i);
                    if aux >= 1 {
                        aux = 1;
                        break;
                    }
                }
            }
        }
        let max = b(io, id).max_output;
        let mut total = aux;
        for (e, i) in main {
            if should_drain(io, e, id) {
                total += virt::desired_power(io, e, i);
                if total >= max {
                    total = max;
                    break;
                }
            }
        }
        total
    })
}

/// The (entity, input) set GetDrain sums for output `out`.
fn reached(io: &mut Io, id: u64, out: usize) -> Vec<(u64, i32)> {
    let mut set = Vec::new();
    if let Some(e) = io.connected(id, out, false) {
        let slot = io.n(id).outputs[out].connected_to_slot;
        if virt::wants_power(io, e, slot) {
            add_connected_recursive(io, e, slot, &mut set);
        } else {
            set.push((e, slot));
        }
    }
    set
}

/// port: ElectricBattery.AddConnectedRecursive
fn add_connected_recursive(io: &mut Io, root: u64, input: i32, set: &mut Vec<(u64, i32)>) {
    if !set.contains(&(root, input)) {
        set.push((root, input));
    }
    if !virt::wants_passthrough_power(io, root) {
        return;
    }
    for i in 0..io.n(root).outputs.len() {
        if io.n(root).outputs[i].ty != IoType::Electric {
            continue;
        }
        let Some(e) = io.connected(root, i, false) else { continue };
        let slot = io.n(root).outputs[i].connected_to_slot;
        if !set.contains(&(e, slot)) && virt::wants_power(io, e, slot) {
            add_connected_recursive(io, e, slot, set);
        }
    }
}

/// `ShouldDrainBattery`: same IO type; ComputerStationIO's only while its station is On.
fn should_drain(io: &Io, e: u64, battery: u64) -> bool {
    if io.n(e).ty == "ComputerStationIO" && !io.world.stations_on.contains(&e) {
        return false;
    }
    if let crate::kind::Kind::Crafter | crate::kind::Kind::Conveyor(_) = io.n(e).kind {
        return crate::crafter::should_drain(io, e);
    }
    io.n(e).io_type == io.n(battery).io_type
}

/// port: ElectricBattery.CheckDischarge (DischargeWorkQueue.RunJob, once a second)
pub fn check_discharge(io: &mut Io, id: u64) {
    traced(io, "ElectricBattery.CheckDischarge", Some(id), Vec::new, |io| {
        if b(io, id).rust_watt_seconds < 5.0 {
            set_discharging(io, id, false);
            return;
        }
        let wired = io.connected(id, 0, false).is_some() || io.connected(id, 1, false).is_some();
        let d = get_drain(io, id);
        bm(io, id).active_drain = d;
        set_discharging(io, id, wired);
    })
}

/// port: ElectricBattery.SetDischarging
fn set_discharging(io: &mut Io, id: u64, wants_on: bool) {
    crate::trace::mark("ElectricBattery.SetDischarging");
    set_passthrough_on(io, id, wants_on);
}

/// port: ElectricBattery.DischargeWorkQueue.RunJob
pub fn discharge_run_job(io: &mut Io, id: u64) {
    crate::trace::mark("ElectricBattery.DischargeWorkQueue.RunJob");
    if io.clock.time - b(io, id).last_discharge_check >= 1.0 {
        bm(io, id).last_discharge_check = io.clock.time;
        check_discharge(io, id);
    }
}

/// port: ElectricBattery.SetPassthroughOn
pub fn set_passthrough_on(io: &mut Io, id: u64, on: bool) {
    traced(io, "ElectricBattery.SetPassthroughOn", Some(id), || vec![("wantsOn", flag(on))], |io| {
        if on == io.n(id).is_on() && !b(io, id).was_loaded {
            return;
        }
        bm(io, id).was_loaded = false;
        io.set_flag(id, ON, on);
        if on {
            if !io.is_invoking(id, "TickUsage") {
                io.invoke_randomized(id, "TickUsage", 1.0, 1.0, 0.1);
            }
        } else {
            io.cancel_invoke(id, "TickUsage");
        }
        mark_dirty(io, id);
    })
}

/// port: ElectricBattery.TickUsage
pub fn tick_usage(io: &mut Io, id: u64) {
    traced(io, "ElectricBattery.TickUsage", Some(id), Vec::new, |io| {
        let old = b(io, id).rust_watt_seconds;
        let had = old > 0.0;
        let bt = bm(io, id);
        if bt.rust_watt_seconds >= 1.0 {
            bt.rust_watt_seconds -= bt.active_drain as f32;
        }
        if bt.rust_watt_seconds <= 0.0 {
            bt.rust_watt_seconds = 0.0;
        }
        let has = bt.rust_watt_seconds > 0.0;
        charge_changed(io, id, old);
        if had != has {
            mark_dirty(io, id);
            io.send(id, Send::Update);
        }
    })
}

/// port: ElectricBattery.ChargeChanged (+ RefreshFullChargeFlag)
pub fn charge_changed(io: &mut Io, id: u64, old: f32) {
    traced(io, "ElectricBattery.ChargeChanged", Some(id), || vec![("oldCharge", float(old))], |io| io.flags_scope(id, Some(Send::Flags), |io| {
        let bt = b(io, id).clone();
        let half = bt.rust_watt_seconds > bt.max_capactiy_seconds * 0.25;
        let very = bt.rust_watt_seconds > bt.max_capactiy_seconds * 0.75;
        let n = io.m(id);
        if n.has(RESERVED5) != half || n.has(RESERVED6) != very {
            n.set(RESERVED5, half);
            n.set(RESERVED6, very);
        }
        // Mathf.RoundToInt = Math.Round: ties to even
        let full = ((bt.rust_watt_seconds / 60.0) as f64).round_ties_even() as i32 as f32 >= bt.max_capactiy_seconds / 60.0;
        let was = n.has(RESERVED9);
        let flip = if full && !was {
            true
        } else {
            !full && was && (bt.active_drain as f32 > bt.last_charge_in || bt.last_charge_in == 0.0)
        };
        if flip {
            n.set(RESERVED9, full);
            mark_dirty_force_update_outputs(io, id);
        }
    }))
}

/// port: ElectricBattery.SetCharge
pub fn set_charge(io: &mut Io, id: u64, charge: f32) {
    traced(io, "ElectricBattery.SetCharge", Some(id), || vec![("charge", float(charge))], |io| {
        let old = b(io, id).rust_watt_seconds;
        bm(io, id).rust_watt_seconds = charge;
        charge_changed(io, id, old);
    })
}

/// port: ElectricBattery.AddCharge (every ~1 s while powered)
pub fn add_charge(io: &mut Io, id: u64) {
    traced(io, "ElectricBattery.AddCharge", Some(id), Vec::new, |io| {
        let old = b(io, id).rust_watt_seconds;
        let have = if is_flickering(io, id) { highest_input(io, id) } else { io.n(id).current_energy };
        let want = virt::desired_power(io, id, 0);
        let bt = bm(io, id);
        let num = have.min(want) as f32 * 1.0 * bt.charge_ratio;
        bt.last_charge_in = num;
        if num > 0.0 {
            let v = bt.rust_watt_seconds + num;
            bt.rust_watt_seconds = if v < 0.0 { 0.0 } else if v > bt.max_capactiy_seconds { bt.max_capactiy_seconds } else { v };
            charge_changed(io, id, old);
        }
    })
}
