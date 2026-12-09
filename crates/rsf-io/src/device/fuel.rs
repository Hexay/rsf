//! FuelGenerator: a root that outputs `outputEnergy` while On. Input 0 (> 0) turns it on, input 1
//! off; On burns `fuelPerSec` from slot 0 (the host's inventory, mirrored into `fuel`) every
//! `fuelTickRate` s and turns off when empty.

use crate::base::mark_dirty;
use crate::device::Device;
use crate::graph::{Io, ON, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// `InvokeRepeating(FuelConsumption, fuelTickRate, fuelTickRate)`.
pub const FUEL_CONSUMPTION: &str = "FuelConsumption";
/// Host request: `slot.UseItem(fuel_used)` on slot 0 (then `take_used`).
pub const USE_FUEL: &str = "FuelGenerator.UseFuel";

#[derive(Debug, Clone, PartialEq)]
pub struct FuelGenerator {
    pub output_energy: i32,
    pub fuel_per_sec: f32,
    /// `fuelTickRate` (protected, not in the prefab).
    pub fuel_tick_rate: f32,
    pub pending_fuel: f32,
    /// Slot 0's amount (0 when empty).
    pub fuel: i32,
    /// Fuel burnt since the host last took it.
    pub fuel_used: i32,
}

impl Default for FuelGenerator {
    fn default() -> Self {
        Self { output_energy: 35, fuel_per_sec: 1.0, fuel_tick_rate: 3.0, pending_fuel: 0.0, fuel: 0, fuel_used: 0 }
    }
}

fn gen_mut(io: &mut Io, id: u64) -> Option<&mut FuelGenerator> {
    match &mut io.m(id).kind {
        Kind::Device(Device::FuelGenerator(x)) => Some(x),
        _ => None,
    }
}

fn output(io: &Io, id: u64) -> i32 {
    match &io.n(id).kind {
        Kind::Device(Device::FuelGenerator(x)) => x.output_energy,
        _ => 0,
    }
}

/// The host's slot 0 amount into the node.
pub fn set_fuel(io: &mut Io, id: u64, amount: i32) {
    // read first: see media::set_in_call
    if !matches!(&io.n(id).kind, Kind::Device(Device::FuelGenerator(x)) if x.fuel != amount) {
        return;
    }
    if let Some(x) = gen_mut(io, id) {
        x.fuel = amount;
    }
}

/// The fuel burnt since the last call (the host's `UseItem` amount).
pub fn take_used(io: &mut Io, id: u64) -> i32 {
    gen_mut(io, id).map_or(0, |x| std::mem::take(&mut x.fuel_used))
}

/// port: FuelGenerator.UseFuel — `pendingFuel += seconds * fuelPerSec` rounds once (Mono).
pub fn use_fuel(io: &mut Io, id: u64, seconds: f32) -> bool {
    traced(io, "FuelGenerator.UseFuel", Some(id), || vec![("seconds", crate::trace::float(seconds))], |io| {
        let Some(x) = gen_mut(io, id).filter(|x| x.fuel >= 1) else { return false };
        x.pending_fuel = (f64::from(x.pending_fuel) + f64::from(seconds) * f64::from(x.fuel_per_sec)) as f32;
        if x.pending_fuel >= 1.0 {
            let n = rsf_unity::mathf::floor_to_int(x.pending_fuel);
            x.fuel -= n;
            x.fuel_used += n;
            x.pending_fuel -= n as f32;
            io.host_invokes.push((id, USE_FUEL));
        }
        true
    })
}

/// port: FuelGenerator.CalculateCurrentEnergy
pub fn calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    traced(io, "FuelGenerator.CalculateCurrentEnergy", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if io.n(id).has(ON) { output(io, id) } else { 0 }
    })
}

/// port: FuelGenerator.UpdateCurrentEnergy
fn update_current_energy(io: &mut Io, id: u64) {
    let e = calculate_current_energy(io, id, 0, 0);
    io.m(id).current_energy = e;
}

fn tick_rate(io: &Io, id: u64) -> f32 {
    match &io.n(id).kind {
        Kind::Device(Device::FuelGenerator(x)) => x.fuel_tick_rate,
        _ => 3.0,
    }
}

/// port: FuelGenerator.TurnOn
pub fn turn_on(io: &mut Io, id: u64) {
    traced(io, "FuelGenerator.TurnOn", Some(id), Vec::new, |io| {
        if io.n(id).has(ON) || !use_fuel(io, id, 1.0) {
            return;
        }
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, true));
        update_current_energy(io, id);
        mark_dirty(io, id);
        let t = tick_rate(io, id);
        io.invoke_repeating(id, FUEL_CONSUMPTION, t, t);
    })
}

/// port: FuelGenerator.TurnOff
pub fn turn_off(io: &mut Io, id: u64) {
    traced(io, "FuelGenerator.TurnOff", Some(id), Vec::new, |io| {
        if !io.n(id).has(ON) {
            return;
        }
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, false));
        update_current_energy(io, id);
        mark_dirty(io, id);
        io.cancel_invoke(id, FUEL_CONSUMPTION);
    })
}

/// port: FuelGenerator.SetGeneratorState (RPC_EngineSwitch)
pub fn set_generator_state(io: &mut Io, id: u64, on: bool) {
    traced(io, "FuelGenerator.SetGeneratorState", Some(id), || vec![("wantsOn", crate::trace::flag(on))], |io| {
        if on { turn_on(io, id) } else { turn_off(io, id) }
    })
}

/// port: FuelGenerator.FuelConsumption
pub fn fuel_consumption(io: &mut Io, id: u64) {
    traced(io, "FuelGenerator.FuelConsumption", Some(id), Vec::new, |io| {
        let t = tick_rate(io, id);
        if !use_fuel(io, id, t) {
            turn_off(io, id);
        }
    })
}

/// port: FuelGenerator.Init — On: energy and the fuel clock; then IOEntity's.
pub fn init(io: &mut Io, id: u64) {
    traced(io, "FuelGenerator.Init", Some(id), Vec::new, |io| {
        if io.n(id).has(ON) {
            update_current_energy(io, id);
            let t = tick_rate(io, id);
            io.invoke_repeating(id, FUEL_CONSUMPTION, t, t);
        }
        crate::conn::init(io, id);
    })
}

/// port: FuelGenerator.UpdateFromInput
pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "FuelGenerator.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 0 && amount > 0 {
            turn_on(io, id);
        }
        if slot == 1 && amount > 0 {
            turn_off(io, id);
        }
        crate::base::update_from_input(io, id, amount, slot);
    })
}

/// port: FuelGenerator.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "FuelGenerator.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if slot != 0 { 0 } else { io.n(id).current_energy }
    })
}
