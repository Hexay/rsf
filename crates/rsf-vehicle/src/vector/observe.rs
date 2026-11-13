//! What a port left behind, as the vector's `post` records it: the vehicles' fields vanilla's
//! nodes hold, engine modules, used tanks, invokes, the `Random` state.

use rsf_vectors::check::Observed;
use rsf_vectors::format::f32_val;
use serde_json::{Map, Value};

use super::build::module_fields;
use super::oracle::VehOracle;

impl VehOracle<'_> {
    pub fn observe(self, ret: Option<Value>) -> Observed {
        let food: Vec<_> = self.food_fields().collect();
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
            for p in ["engineController.FuelSystem.", super::build::BOAT_FUEL] {
                put(&format!("{p}pendingFuel"), f32_val(v.fuel.pending_fuel));
                put(&format!("{p}nextFuelCheckTime"), f32_val(v.fuel.next_fuel_check_time));
                put(&format!("{p}cachedHasFuel"), Value::Bool(v.fuel.cached_has_fuel));
            }
            put("lastEngineOnTime", f32_val(v.car.last_engine_on_time));
            put("lastSetEngineState", Value::from(v.car.last_set_engine_state as i32));
            put("_steer", f32_val(v.ride.steer));
            put("_throttle", f32_val(v.ride.throttle));
            put("_brake", f32_val(v.ride.brake));
            put("timeSinceLastUsed", f32_val(v.ride.last_used));
            put("timeSinceBellDing", f32_val(v.ride.bell_ding));
            let extra = match v.kind {
                crate::Kind::ModularCar => super::build::seat_inputs_fields(v),
                crate::Kind::Heli => super::build::heli_fields(v),
                crate::Kind::Rowboat | crate::Kind::Rhib => super::boat::boat_fields(&v.boat),
                crate::Kind::Submarine => super::sub::sub_fields(&v.sub),
                crate::Kind::Train => super::train::train_fields(&v.train).into_iter().chain(super::train::pose(self.v, *id)).collect(),
                crate::Kind::Dpv => super::dpv::dpv_fields(&v.sub),
                crate::Kind::Horse => super::horse::horse_fields(&v.horse),
                _ => Vec::new(),
            };
            for (k, x) in extra {
                put(k, x);
            }
            o.nodes.insert(*id, m);
            for md in &v.car.modules {
                let Some(e) = md.engine else { continue };
                o.nodes.insert(e.id, module_fields(&e));
            }
        }
        for id in &self.used {
            if let Some((amounts, _)) = self.tanks.get(id) {
                let mut m = Map::new();
                m.insert("inventory.itemList.*.amount".into(), Value::from(amounts.clone()));
                // a used-up item leaves its slot at once (`Remove` → position -1)
                let pos = pre.node(*id).and_then(|n| n.v.get("inventory.itemList.*.position")).and_then(Value::as_array);
                if let Some(pos) = pos.filter(|_| amounts.first() == Some(&0)) {
                    let p: Vec<i64> = pos.iter().filter_map(Value::as_i64).map(|p| if p == 0 { -1 } else { p }).collect();
                    m.insert("inventory.itemList.*.position".into(), Value::from(p));
                }
                o.nodes.insert(*id, m);
            }
        }
        o.nodes.extend(food);
        for (id, names) in self.inv {
            o.inv.insert(id, names.into_iter().collect());
        }
        o.rng = self.rng.map(|r| r.s.map(i64::from));
        o
    }
}
