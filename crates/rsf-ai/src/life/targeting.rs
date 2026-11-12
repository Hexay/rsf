//! Re-targeting (`SenseComponent.TickTargeting`, between FSM ticks): ours from the record's entry
//! snapshot (target, cooldowns, the aware entities in dictionary order, our bounds and pose) and
//! the facts of its nested `CanTarget` calls, against the target at its exit.

use std::collections::HashMap;

use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

use super::facts;
use super::record::{Rec, f32_hex, f64_hex, v3 as rec_v3};
use super::state::EnvState;
use crate::math;
use crate::senses::{Facts, Seen};

const TICK_TARGETING: &str = "Rust.Ai.Gen2.SenseComponent.TickTargeting";

/// A record ours checks: an aware entity in memory (the rest return before scoring).
pub fn is_checked(r: &Rec) -> bool {
    r.f == TICK_TARGETING && floats(r, "entitiesWeAreAwareOf.*.Value.clarity").iter().any(|&c| c >= 1.0)
}

fn floats(r: &Rec, k: &str) -> Vec<f32> {
    r.pre.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(f32_hex).collect()).unwrap_or_default()
}

fn vecs(r: &Rec, k: &str) -> Vec<[f32; 3]> {
    r.pre.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(rec_v3).collect()).unwrap_or_default()
}

fn pv(p: [f32; 3]) -> Vec3 {
    v3(p[0], p[1], p[2])
}

/// `baseEntity.WorldSpaceBounds()` from the record.
fn bounds(r: &Rec) -> Option<Obb> {
    let q: Vec<f32> = r.pre.get("baseEntity.transform.rotation")?.as_array()?.iter().filter_map(f32_hex).collect();
    let q: Quat = match q.as_slice() {
        &[x, y, z, w] => quat(x, y, z, w),
        _ => return None,
    };
    let b = Bounds { center: pv(r.pre_v3("baseEntity.bounds.center")?), extents: pv(r.pre_v3("baseEntity.bounds.extents")?) };
    Some(Obb::new(pv(r.pre_v3("baseEntity.transform.position")?), pv(r.pre_v3("baseEntity.transform.lossyScale")?), q, b))
}

/// Checks `s[i]` (a TickTargeting record, its calls up to `end`) on a copy of the senses.
pub fn check(env: &mut EnvState, s: &[Rec], i: usize, end: usize) {
    let r = &s[i];
    if r.pre.get("lockState.IsLocked").and_then(Value::as_bool) != Some(false) {
        return env.fail(format!("TickTargeting #{}: locked or unrecorded lock", r.seq));
    }
    let Some(obb) = bounds(r) else { return env.fail(format!("TickTargeting #{}: no bounds", r.seq)) };
    let known: HashMap<u64, Facts> =
        s[i + 1..end].iter().filter(|x| x.method() == "CanTarget").filter_map(facts::facts).map(|f| (f.id, f)).collect();
    let keys: Vec<u64> =
        r.pre.get("entitiesWeAreAwareOf.*.Key").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
    let (clarity, seen, unseen) = (floats(r, "entitiesWeAreAwareOf.*.Value.clarity"), floats(r, "entitiesWeAreAwareOf.*.Value.timeVisible"), floats(r, "entitiesWeAreAwareOf.*.Value.timeNotVisible"));
    let (predicted, at) = (vecs(r, "entitiesWeAreAwareOf.*.Value.predictedPosition"), vecs(r, "entitiesWeAreAwareOf.*.Key.transform.position"));
    let mut memory = Vec::new();
    for (n, k) in keys.iter().enumerate() {
        // not CanTarget-queried: vanilla returned before reading memory
        let Some(f) = known.get(k) else { continue };
        let (Some(&c), Some(&tv), Some(&tn), Some(&p), Some(&pos)) = (clarity.get(n), seen.get(n), unseen.get(n), predicted.get(n), at.get(n)) else {
            return env.fail(format!("TickTargeting #{}: short memory arrays", r.seq));
        };
        memory.push(Seen { facts: Facts { position: pos, ..f.clone() }, clarity: c, time_visible: tv, time_not_visible: tn, predicted: p });
    }
    let mut ours = env.senses.clone();
    ours.target = r.pre.get("Target").and_then(Value::as_u64);
    ours.last_target_time = r.pre.get("lastTargetTime").and_then(f64_hex);
    ours.last_switch_to_aggressor = r.pre.get("lastTimeSwitchedTargetToFocusAggressor").and_then(f64_hex);
    ours.targeting_cooldown = r.pre_f32("TargetingCooldown").unwrap_or(ours.targeting_cooldown);
    ours.switch_cooldown = r.pre_f32("SwitchTargetToFocusAggressorCooldown").unwrap_or(ours.switch_cooldown);
    let target = ours.target.and_then(|t| known.get(&t)).cloned();
    let now = f64::from(r.time.unwrap_or(0.0));
    let distance = |p: [f32; 3]| {
        let c = obb.closest_point(pv(p));
        math::magnitude(math::sub([c.x, c.y, c.z], p))
    };
    ours.tick_targeting(target.as_ref(), &memory, distance, now);
    env.checked("senses:TickTargeting");
    let theirs = (r.post.get("Target").and_then(Value::as_u64), r.post.get("lastTargetTime").and_then(f64_hex));
    if (ours.target, ours.last_target_time) != theirs {
        env.fail(format!("TickTargeting #{}: target {:?}, vanilla {theirs:?}", r.seq, (ours.target, ours.last_target_time)));
    }
}
