//! The harness's [`Env`]: clock, `Random` state, tanks and invokes from `pre`; leaves (GetSpeed,
//! WaterLevel.Test, HasDriver, IsDriver) from the vector's recorded direct callees, else from the
//! nodes where they hold the answer. A leaf neither holds panics with [`UNRECORDED`]: skipped.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_vectors::check::Observed;
use rsf_vectors::format::f32_val;
use rsf_vectors::{Trace, Vector};
use serde_json::{Map, Value};

use super::build::i64_of;
use crate::Vehicle;
use crate::env::Env;
use crate::rng::UnityRandom;

pub const UNRECORDED: &str = "leaf not recorded: ";

pub struct VehOracle<'a> {
    v: &'a Vector,
    pub trace: Trace,
    rng: Option<UnityRandom>,
    inv: BTreeMap<u64, BTreeSet<String>>,
    /// Tank id → slot amounts (and `MaxStackable` of slot 0), changed by `UseItem`.
    tanks: BTreeMap<u64, (Vec<i64>, i32)>,
    used: BTreeSet<u64>,
    /// The vehicles the port ran, reported after.
    pub out: BTreeMap<u64, Vehicle>,
}

fn unrecorded(f: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{f}"))
}

impl<'a> VehOracle<'a> {
    pub fn new(v: &'a Vector, probed: &HashSet<String>) -> Self {
        let inv = v.pre.nodes.iter().filter_map(|n| Some((n.id?, n.inv.iter().flatten().cloned().collect()))).collect();
        let rng = v.pre.rng.map(|s| UnityRandom { s: s.map(|x| x as u32) });
        Self { v, trace: Trace::new(probed), rng, inv, tanks: BTreeMap::new(), used: BTreeSet::new(), out: BTreeMap::new() }
    }

    /// The return vanilla recorded for the depth-1 call just entered, when it is `f`.
    fn recorded(&self, f: &str) -> Option<Value> {
        let i = self.trace.calls.len().checked_sub(1)?;
        let c = &self.trace.calls[i];
        let w = self.v.calls.get(i)?;
        (c.f == f && c.ret.is_none() && w.f == f).then(|| w.ret.clone()).flatten()
    }

    fn tank(&mut self, id: u64) -> Option<&mut (Vec<i64>, i32)> {
        if !self.tanks.contains_key(&id) {
            let n = self.v.pre.node(id)?;
            let amounts: Vec<i64> = n.v.get("inventory.itemList.*.amount")?.as_array()?.iter().filter_map(Value::as_i64).collect();
            let pos: Vec<i64> = n.v.get("inventory.itemList.*.position").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
            let stack = n.v.get("inventory.itemList.*.info.stackable").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_i64).unwrap_or(0);
            // slot 0 = the item at position 0
            let slot0 = pos.iter().position(|&p| p == 0);
            let ordered = match slot0 {
                Some(i) => std::iter::once(amounts[i]).chain(amounts.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| *a)).collect(),
                None => Vec::new(),
            };
            self.tanks.insert(id, (ordered, stack as i32));
        }
        self.tanks.get_mut(&id)
    }

    /// The seat `player` sits on and whether it is a driver mount point (`mountPoints` of any node).
    fn seat(&self, player: u64) -> Option<(u64, bool)> {
        let seat = self.v.pre.node(player).and_then(|p| i64_of(p, "mounted.uid")).filter(|&s| s != 0)? as u64;
        for n in &self.v.pre.nodes {
            let ms = n.v.get("mountPoints.*.mountable").and_then(Value::as_array);
            let ds = n.v.get("mountPoints.*.isDriver").and_then(Value::as_array);
            if let (Some(ms), Some(ds)) = (ms, ds)
                && let Some(i) = ms.iter().position(|m| m.as_u64() == Some(seat))
            {
                return Some((seat, ds.get(i).and_then(Value::as_bool).unwrap_or(false)));
            }
        }
        None
    }

    pub fn observe(self, ret: Option<Value>) -> Observed {
        let mut o = Observed { ret, calls: self.trace.calls, ..Default::default() };
        let pre = &self.v.pre;
        let has = |id: u64, k: &str| pre.node(id).and_then(|n| n.v.get(k)).is_some_and(|x| !x.is_null());
        for (id, v) in &self.out {
            let mut m = Map::new();
            let mut put = |k: &str, x: Value| {
                if has(*id, k) {
                    m.insert(k.into(), x);
                }
            };
            put("flags", Value::from(v.flags));
            put("engineController.FuelSystem.pendingFuel", f32_val(v.fuel.pending_fuel));
            put("engineController.FuelSystem.nextFuelCheckTime", f32_val(v.fuel.next_fuel_check_time));
            put("engineController.FuelSystem.cachedHasFuel", Value::Bool(v.fuel.cached_has_fuel));
            put("lastEngineOnTime", f32_val(v.car.last_engine_on_time));
            put("lastSetEngineState", Value::from(v.car.last_set_engine_state as i32));
            put("_steer", f32_val(v.ride.steer));
            put("_throttle", f32_val(v.ride.throttle));
            put("_brake", f32_val(v.ride.brake));
            put("timeSinceLastUsed", f32_val(v.ride.last_used));
            put("timeSinceBellDing", f32_val(v.ride.bell_ding));
            if v.kind == crate::Kind::ModularCar {
                for (k, x) in super::build::seat_inputs_fields(v) {
                    put(k, x);
                }
            }
            o.nodes.insert(*id, m);
            for md in &v.car.modules {
                let Some(e) = md.engine else { continue };
                let mut m = Map::new();
                m.insert("IsUsable".into(), Value::Bool(e.is_usable));
                m.insert("PerformanceFractionAcceleration".into(), f32_val(e.perf_acceleration));
                m.insert("PerformanceFractionTopSpeed".into(), f32_val(e.perf_top_speed));
                m.insert("PerformanceFractionFuelEconomy".into(), f32_val(e.perf_fuel_economy));
                m.insert("OverallPerformanceFraction".into(), f32_val(e.perf_overall));
                o.nodes.insert(e.id, m);
            }
        }
        for id in &self.used {
            if let Some((amounts, _)) = self.tanks.get(id) {
                let mut m = Map::new();
                m.insert("inventory.itemList.*.amount".into(), Value::from(amounts.clone()));
                o.nodes.insert(*id, m);
            }
        }
        for (id, names) in self.inv {
            o.inv.insert(id, names.into_iter().collect());
        }
        o.rng = self.rng.map(|r| r.s.map(i64::from));
        o
    }
}

impl Env for VehOracle<'_> {
    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.trace)
    }

    fn time(&self) -> f32 {
        self.v.pre.time().unwrap_or_else(|| unrecorded("Time.time"))
    }

    fn fixed_dt(&self) -> f32 {
        self.v.pre.s.get("UnityEngine.Time.fixedDeltaTime").and_then(rsf_vectors::format::f32_of).unwrap_or_else(|| unrecorded("fixedDeltaTime"))
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        match self.rng.as_mut() {
            Some(r) => r.range(min, max),
            None => unrecorded("Random.state"),
        }
    }

    fn fuel_item(&mut self, tank: u64) -> Option<(i32, i32)> {
        let Some((amounts, stack)) = self.tank(tank) else { unrecorded("tank node") };
        amounts.first().map(|&a| (a as i32, *stack))
    }

    fn use_item(&mut self, tank: u64, amount: i32) -> bool {
        if amount <= 0 {
            return false;
        }
        self.used.insert(tank);
        let Some((amounts, _)) = self.tank(tank) else { return false };
        let Some(a) = amounts.first_mut() else { return false };
        *a = (*a - amount as i64).max(0);
        let gone = *a == 0;
        if gone {
            amounts.remove(0);
        }
        gone
    }

    fn set_flags(&mut self, v: &mut Vehicle, on: i32, off: i32) {
        let old = v.flags;
        let next = (old | on) & !off;
        if next != old {
            v.flags = next;
            crate::on_flags_changed(self, v, old, next);
        }
    }

    fn invoke(&mut self, ent: u64, method: &'static str, _delay: f32) {
        self.inv.entry(ent).or_default().insert(method.to_string());
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        self.inv.entry(ent).or_default().remove(method);
    }

    fn client_rpc(&mut self, _ent: u64, _name: &'static str, _arg: Option<bool>) {}

    fn water_test(&mut self, _ent: u64) -> bool {
        self.recorded("WaterLevel.Test").and_then(|x| x.as_bool()).unwrap_or_else(|| unrecorded("WaterLevel.Test"))
    }

    fn speed(&mut self, _ent: u64) -> f32 {
        let f = self.trace.calls.last().map(|c| c.f.clone()).unwrap_or_default();
        self.recorded(&f).and_then(|x| rsf_vectors::format::f32_of(&x)).unwrap_or_else(|| unrecorded("GetSpeed"))
    }

    fn has_driver(&mut self, ent: u64) -> bool {
        if let Some(b) = self.recorded("BaseVehicle.HasDriver").and_then(|x| x.as_bool()) {
            return b;
        }
        let drives = |p: &rsf_vectors::Node| p.id.is_some_and(|id| self.seat(id).is_some_and(|(_, d)| d) && seat_of_vehicle(self.v, id, ent));
        self.v.pre.nodes.iter().any(|p| p.ty == "BasePlayer" && drives(p))
    }

    fn is_driver(&mut self, ent: u64, player: u64) -> bool {
        if let Some(b) = self.recorded("BaseVehicle.IsDriver").and_then(|x| x.as_bool()) {
            return b;
        }
        self.seat(player).is_some_and(|(_, d)| d) && seat_of_vehicle(self.v, player, ent)
    }

    fn seat_of(&mut self, _ent: u64, player: u64) -> Option<(u64, bool)> {
        self.seat(player)
    }
}

/// The player's seat hangs under vehicle `ent` (its parent chain).
fn seat_of_vehicle(v: &Vector, player: u64, ent: u64) -> bool {
    let mut id = v.pre.node(player).and_then(|p| i64_of(p, "mounted.uid")).unwrap_or(0) as u64;
    for _ in 0..4 {
        if id == ent {
            return true;
        }
        id = match v.pre.node(id).and_then(|n| i64_of(n, "parentEntity.uid")) {
            Some(p) if p != 0 => p as u64,
            _ => return false,
        };
    }
    false
}
