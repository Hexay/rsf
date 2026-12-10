//! Riders in a vector's graph: the seat a player sits on, a taken driver seat, and a driver's
//! metabolism (`calories`, `hydration`) as a pedal bike's `HumanFuelSystem` reads and eats it.

use rsf_unity::cast::MonoClamp;
use serde_json::{Map, Value};

use super::build::{f32_of, i64_of};
use super::oracle::VehOracle;

const ATTRS: [&str; 2] = ["metabolism.calories", "metabolism.hydration"];

/// A `MetabolismAttribute`: `value`, `min`, `max`, `bonusMax`.
#[derive(Debug, Clone, Copy)]
pub struct Attr {
    pub value: f32,
    min: f32,
    max: f32,
    bonus_max: f32,
}

impl Attr {
    /// `Mathf.InverseLerp(min, max, value)`
    fn fraction(&self) -> f32 {
        if self.min == self.max { 0.0 } else { (((f64::from(self.value) - f64::from(self.min)) / (f64::from(self.max) - f64::from(self.min))) as f32).mono_clamp(0.0, 1.0) }
    }

    /// `Subtract`: clamped to `[min, max + bonusMax]`.
    fn subtract(&mut self, v: f32) {
        let hi = (f64::from(self.max) + f64::from(self.bonus_max)) as f32;
        self.value = ((f64::from(self.value) - f64::from(v)) as f32).mono_clamp(self.min, hi);
    }
}

impl VehOracle<'_> {
    /// The seat `player` sits on and whether it is a driver mount point (`mountPoints` of any node).
    pub(super) fn seat(&self, player: u64) -> Option<(u64, bool)> {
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

    /// A driver mount point of `ent` whose seat node has a `_mounted` player (the player itself
    /// need not be in the graph).
    pub(super) fn driver_seat_taken(&self, ent: u64) -> bool {
        let Some(n) = self.v.pre.node(ent) else { return false };
        let ms = n.v.get("mountPoints.*.mountable").and_then(Value::as_array);
        let ds = n.v.get("mountPoints.*.isDriver").and_then(Value::as_array);
        let (Some(ms), Some(ds)) = (ms, ds) else { return false };
        let taken = |m: &Value| m.as_u64().and_then(|s| self.v.pre.node(s)).and_then(|s| i64_of(s, "_mounted")).is_some_and(|p| p != 0);
        ms.iter().zip(ds).any(|(m, d)| d.as_bool() == Some(true) && taken(m))
    }

    /// `GetDriver()`'s metabolism: `None` without a driver; a driver outside the graph panics.
    fn food(&mut self, ent: u64) -> Option<(u64, [Attr; 2])> {
        let id = crate::env::Env::driver(self, ent).filter(|&p| p != 0)?;
        if !self.food.contains_key(&id) {
            let n = self.v.pre.node(id).unwrap_or_else(|| super::oracle::unrecorded("driver node"));
            let attr = |k: &str| {
                let f = |s: &str| f32_of(n, &format!("{k}.{s}")).unwrap_or_else(|| super::oracle::unrecorded("metabolism"));
                Attr { value: f("value"), min: f("min"), max: f("max"), bonus_max: f("bonusMax") }
            };
            self.food.insert(id, [attr(ATTRS[0]), attr(ATTRS[1])]);
        }
        Some((id, self.food[&id]))
    }

    pub(super) fn driver_food_of(&mut self, ent: u64) -> Option<[(f32, f32); 2]> {
        let (_, a) = self.food(ent)?;
        Some(a.map(|a| (a.value, a.fraction())))
    }

    pub(super) fn eat_food_of(&mut self, ent: u64, calories: f32, hydration: f32) -> Option<[(f32, f32); 2]> {
        let (id, mut a) = self.food(ent)?;
        let before = a.map(|a| a.value);
        a[0].subtract(calories);
        a[1].subtract(hydration);
        self.food.insert(id, a);
        Some([(before[0], a[0].value), (before[1], a[1].value)])
    }

    /// The eaten drivers' `value`s, as `post` records them.
    pub(super) fn food_fields(&self) -> impl Iterator<Item = (u64, Map<String, Value>)> + '_ {
        self.food.iter().map(|(id, a)| {
            let m = ATTRS.iter().zip(a).map(|(k, a)| (format!("{k}.value"), rsf_vectors::format::f32_val(a.value))).collect();
            (*id, m)
        })
    }
}
