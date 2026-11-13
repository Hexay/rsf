//! The fluid ports' engine answers from a vector: climate, the outside test, the pump's water
//! and the splash targets, each from its recorded callees in order.

use std::collections::VecDeque;

use rsf_vectors::Vector;
use rsf_vectors::format::f32_of;
use serde_json::Value;

use crate::env::{Climate, Splashable};
use crate::kind::UNPORTED;

pub struct FluidAnswers {
    climate: [VecDeque<Option<f32>>; 3],
    outside: VecDeque<Option<bool>>,
    water: Option<String>,
    /// The `BaseEntity.IsVisible` targets of a splash cache refresh, with their class.
    pub candidates: Vec<Splashable>,
    /// `X.WantsSplash`'s targets in call order (a cache kept from before the vector).
    pub wanted: Vec<Splashable>,
    wants: VecDeque<Option<bool>>,
    splashes: VecDeque<Option<i32>>,
}

fn unported(what: &str) -> ! {
    std::panic::panic_any(format!("{UNPORTED}{what}"))
}

/// A splash target's class from its traced `Class.WantsSplash` / `Class.DoSplash`.
fn class(f: &str) -> &'static str {
    match f.split('.').next() {
        Some("PlanterBox") => "PlanterBox",
        Some("BasePlayer") => "BasePlayer",
        Some("BaseOven") => "BaseOven",
        _ => "PlanterBox",
    }
}

impl FluidAnswers {
    pub fn new(v: &Vector) -> Self {
        let rets = |f: &str| v.calls.iter().filter(|c| c.f == f).map(|c| c.ret.clone()).collect::<Vec<_>>();
        let floats = |f: &str| rets(f).iter().map(|r| r.as_ref().and_then(f32_of)).collect::<VecDeque<_>>();
        let held = |n: &rsf_vectors::format::Node| n.v.get("inventory.itemList.*.info.shortname")?.as_array()?.first()?.as_str().map(str::to_string);
        let water = v.post.nodes.iter().chain(&v.pre.nodes).filter(|n| n.id == v.ent).find_map(held);
        let splash = |suffix: &str| v.calls.iter().filter(move |c| c.f.ends_with(suffix)).collect::<Vec<_>>();
        let target = |c: &rsf_vectors::format::Call, cls: &'static str| c.ent.map(|id| Splashable { id, class: cls });
        let wanted: Vec<Splashable> = splash(".WantsSplash").into_iter().filter_map(|c| target(c, class(&c.f))).collect();
        let class_of = |id: u64| wanted.iter().find(|s| s.id == id).map_or("PlanterBox", |s| s.class);
        let candidates = v.calls.iter().filter(|c| c.f == "BaseEntity.IsVisible").filter_map(|c| target(c, class_of(c.ent?))).collect();
        Self {
            climate: [floats("Climate.GetFog"), floats("Climate.GetRain"), floats("Climate.GetSnow")],
            outside: rets("WaterCatcher.TestIsOutside").iter().map(|r| r.as_ref().and_then(Value::as_bool)).collect(),
            water,
            candidates,
            wanted: wanted.clone(),
            wants: splash(".WantsSplash").iter().map(|c| c.ret.as_ref().and_then(Value::as_bool)).collect(),
            splashes: splash(".DoSplash").iter().map(|c| c.ret.as_ref().and_then(Value::as_i64).map(|x| x as i32)).collect(),
        }
    }

    pub fn climate(&mut self, what: Climate) -> f32 {
        self.climate[what as usize].pop_front().flatten().unwrap_or_else(|| unported("Climate not recorded"))
    }

    pub fn is_outside(&mut self) -> bool {
        self.outside.pop_front().flatten().unwrap_or_else(|| unported("WaterCatcher.TestIsOutside not recorded"))
    }

    pub fn water_at(&mut self) -> Option<String> {
        Some(self.water.clone().unwrap_or_else(|| unported("WaterResource not recorded")))
    }

    pub fn wants_splash(&mut self) -> bool {
        self.wants.pop_front().flatten().unwrap_or_else(|| unported("WantsSplash not recorded"))
    }

    pub fn do_splash(&mut self) -> i32 {
        self.splashes.pop_front().flatten().unwrap_or_else(|| unported("DoSplash not recorded"))
    }
}
