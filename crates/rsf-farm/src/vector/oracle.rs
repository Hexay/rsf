//! The harness's [`Env`]: engine leaves answered from the vector. A leaf vanilla called directly
//! from the checked fn is its recorded callee's return (in call order); one nested deeper is read
//! back from the field its result was stored in (a time cache's `cachedValue`, `terrainTypeValue`,
//! `underWater`), after the call, else before it. Anything else panics with [`UNRECORDED`]: the
//! vector is skipped, not failed.

use std::collections::HashMap;

use rsf_vectors::format::f32_of;
use rsf_vectors::{Trace, Vector};
use serde_json::Value;

use crate::model::{Env, Leaf};
use crate::rng::UnityRandom;

pub const UNRECORDED: &str = "leaf not recorded: ";

pub struct Oracle<'a> {
    v: &'a Vector,
    used: HashMap<&'static str, usize>,
    /// Node id → is a planter.
    planters: Vec<u64>,
}

impl<'a> Oracle<'a> {
    pub fn new(v: &'a Vector, planters: Vec<u64>) -> Self {
        Self { v, used: HashMap::new(), planters }
    }

    fn callee(&mut self, f: &'static str) -> Option<Value> {
        let n = self.used.entry(f).or_default();
        let hit = self.v.calls.iter().filter(|c| c.f == f).nth(*n)?.ret.clone();
        *n += 1;
        hit
    }

    fn field(&self, ent: u64, k: &str) -> Option<Value> {
        let post = self.v.post.node(ent).and_then(|n| n.v.get(k));
        post.or_else(|| self.v.pre.node(ent).and_then(|n| n.v.get(k))).cloned()
    }

    fn answer(&mut self, leaf: Leaf, ent: u64) -> Option<f32> {
        let planter = self.planters.contains(&ent);
        let (callee, field): (&'static str, &str) = match leaf {
            Leaf::SunRaycast => ("GrowableEntity.SunRaycast", "sunExposure.cachedValue"),
            Leaf::ArtificialLight => ("GrowableEntity.CalculateArtificialLightExposure", "artificialLightExposure.cachedValue"),
            Leaf::ArtificialTemperature if planter => ("GrowableEntity.CalculateArtificialTemperature", "plantArtificalTemperature.cachedValue"),
            Leaf::ArtificialTemperature => ("GrowableEntity.CalculateArtificialTemperature", "artificialTemperatureExposure.cachedValue"),
            // a planter's: Max(climate, 15) is what its cache holds, and Max(that, 15) the same
            Leaf::Temperature if planter => ("Climate.GetTemperature", "plantTemperature.cachedValue"),
            Leaf::Temperature => ("Climate.GetTemperature", ""),
            Leaf::Rain => ("Climate.GetRain", ""),
            Leaf::Outside => ("WaterCatcher.TestIsOutside", ""),
            Leaf::GroundType => ("GrowableEntity.GetGroundTypeValue", "terrainTypeValue"),
            Leaf::Biome => ("TerrainBiomeMap.GetBiomeMaxType", ""),
            Leaf::UnderWater => ("WaterLevel.Test", "underWater"),
        };
        let v = self.callee(callee).or_else(|| (!field.is_empty()).then(|| self.field(ent, field)).flatten())?;
        match v {
            Value::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
            Value::Number(n) => n.as_f64().map(|x| x as f32),
            other => f32_of(&other),
        }
    }
}

impl Env for Oracle<'_> {
    fn leaf(&mut self, leaf: Leaf, ent: u64, _pos: [f32; 3]) -> f32 {
        match self.answer(leaf, ent) {
            Some(x) => x,
            None => std::panic::panic_any(format!("{UNRECORDED}{leaf:?}")),
        }
    }

    /// Replays the DroppedItem's recorded `WaterLevel.Test`s (for an entity outside the graph) and
    /// syncs Random to vanilla's exit state, ≤ 64 draws ahead (no farming draw follows a drop).
    fn dropped(&mut self, rng: &mut UnityRandom, mut trace: Option<&mut Trace>) {
        const TEST: &str = "WaterLevel.Test";
        let n = self.used.entry(TEST).or_default();
        while let Some(c) = self.v.calls.iter().filter(|c| c.f == TEST).nth(*n) {
            let ent = c.args.get("forEntity").and_then(Value::as_u64);
            if ent.is_none_or(|e| self.v.pre.node(e).is_some()) {
                break;
            }
            if let Some(t) = trace.as_deref_mut() {
                let args: Vec<(&str, Value)> = c.args.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
                t.enter(TEST, c.ent, &args);
                t.exit(c.ret.clone());
            }
            *n += 1;
        }
        let Some(want) = self.v.post.rng.map(|s| s.map(|x| x as u32)) else { return };
        let mut r = *rng;
        for _ in 0..=64 {
            if r.s == want {
                *rng = r;
                return;
            }
            r.next_u32();
        }
    }
}
