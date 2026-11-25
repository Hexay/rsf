//! The sight oracle (data/ai-lives/vision.jsonl, `ai-vision`): each `SenseComponent.Tick` that ran
//! re-runs from its entry snapshot (memory in dictionary order, target, attackers, the owner's
//! bounds and pose), with the bodies and facts its nested calls recorded, against its exit.

use std::collections::HashMap;

use serde_json::{Map, Value};

use super::facts;
use super::record::{Rec, f32_hex, f64_hex, v3};
use crate::sense::detect::Detect;
use crate::senses::{Facts, Senses};
use crate::vision::{Body, Me, Params, Sight, SightWorld, Status};

pub const TICK: &str = "Rust.Ai.Gen2.SenseComponent.Tick";
const UPDATE: &str = "Rust.Ai.Gen2.SenseComponent.UpdateEntityVisibility";
const MEM: &str = "entitiesWeAreAwareOf.*.";

/// A tick the refresh interval didn't turn away.
pub fn ran(r: &Rec) -> bool {
    r.f == TICK && r.pre.get("nextRefreshTime") != r.post.get("nextRefreshTime")
}

fn f(m: &Map<String, Value>, k: &str) -> Option<f32> {
    m.get(k).and_then(f32_hex)
}

/// The prefab's sense fields and the convars from a Tick record.
pub fn params(r: &Rec) -> Params {
    let d = Params::default();
    let s = |k: &str, or: f32| f(&r.statics, k).unwrap_or(or);
    Params {
        long_rect: r.pre_v3("LongRangeVisionRectangle").unwrap_or(d.long_rect),
        cone_half_angle: r.pre_f32("ShortRangeVisionCone.halfAngle").unwrap_or(d.cone_half_angle),
        cone_range: r.pre_f32("ShortRangeVisionCone.range").unwrap_or(d.cone_range),
        touch_distance: r.pre_f32("touchDistance").unwrap_or(d.touch_distance),
        reaction_time: s("ConVar.AI.npcReactionTime", d.reaction_time),
        watched_angle: s("ConVar.AI.watchedAngle", d.watched_angle),
        aimed_at_angle: s("ConVar.AI.aimedAtAngle", d.aimed_at_angle),
        min_refresh: s("Rust.Ai.Gen2.SenseComponent.minRefreshIntervalSeconds", d.min_refresh),
        max_refresh: s("Rust.Ai.Gen2.SenseComponent.maxRefreshIntervalSeconds", d.max_refresh),
    }
}

/// The record's `noiseRangeMultiplier`, `hearingRange`, `foodDetectionRange`, `fireDetectionRange`.
pub fn detect(r: &Rec) -> Detect {
    let d = Detect::default();
    Detect {
        noise_range_multiplier: r.pre_f32("noiseRangeMultiplier").unwrap_or(d.noise_range_multiplier),
        hearing_range: r.pre_f32("hearingRange").unwrap_or(d.hearing_range),
        food_range: r.pre_f32("foodDetectionRange").unwrap_or(d.food_range),
        fire_range: r.pre_f32("fireDetectionRange").unwrap_or(d.fire_range),
        ..d
    }
}

fn arr<'a>(m: &'a Map<String, Value>, k: &str) -> &'a [Value] {
    m.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn quat(v: &Value) -> Option<[f32; 4]> {
    let a = v.as_array()?;
    Some([f32_hex(a.first()?)?, f32_hex(a.get(1)?)?, f32_hex(a.get(2)?)?, f32_hex(a.get(3)?)?])
}

/// The memory as a snapshot holds it, in its order; the bodies of its keys.
fn memory(m: &Map<String, Value>) -> Vec<(u64, Status, Body)> {
    let k = |n: &str| arr(m, &format!("{MEM}{n}"));
    let fl = |n: &str, i: usize| k(n).get(i).and_then(f32_hex).unwrap_or_default();
    let b = |n: &str, i: usize| k(n).get(i).and_then(Value::as_bool).unwrap_or_default();
    k("Key")
        .iter()
        .enumerate()
        .filter_map(|(i, id)| {
            let st = Status {
                is_first_aware: b("Value.isFirstAware", i),
                clarity: fl("Value.clarity", i),
                time_visible: fl("Value.timeVisible", i),
                time_not_visible: fl("Value.timeNotVisible", i),
                time_aware_and_visible: fl("Value.timeAwareAndVisible", i),
                time_not_aware_and_visible: fl("Value.timeNotAwareAndVisible", i),
                time_watched: fl("Value.timeWatched", i),
                time_not_watched: fl("Value.timeNotWatched", i),
                time_aimed_at: fl("Value.timeAimedAt", i),
                time_not_aimed_at: fl("Value.timeNotAimedAt", i),
                last_known: k("Value.lastKnownPosition").get(i).and_then(v3)?,
                predicted: k("Value.predictedPosition").get(i).and_then(v3)?,
                last_time_surprised: k("Value.lastTimeSurprised").get(i).and_then(f64_hex),
                is_camping: b("Value.IsCamping", i),
                ..Status::default()
            };
            let body = Body {
                position: k("Key.transform.position").get(i).and_then(v3)?,
                rotation: k("Key.transform.rotation").get(i).and_then(quat)?,
                size_y: k("Key.bounds.size").get(i).and_then(v3)?[1],
                player: None,
            };
            Some((id.as_u64()?, st, body))
        })
        .collect()
}

struct Recorded {
    facts: HashMap<u64, Facts>,
    bodies: HashMap<u64, Body>,
    occlusion_asked: usize,
}

impl SightWorld for Recorded {
    fn facts(&self, id: u64) -> Option<Facts> {
        self.facts.get(&id).cloned()
    }

    fn body(&self, id: u64) -> Option<Body> {
        self.bodies.get(&id).cloned()
    }

    fn line_occluded(&mut self, _: [f32; 3], _: [f32; 3]) -> bool {
        self.occlusion_asked += 1;
        false
    }

    fn smoke_between(&self, _: [f32; 3], _: [f32; 3]) -> bool {
        false
    }
}

/// Checks `s[i]` (a Tick that ran, its calls up to `end`) with the owner's `team` senses.
/// Err = the first difference; Ok(false) = not checkable (players: LOS is not recorded).
pub fn check(team: &Senses, s: &[Rec], i: usize, end: usize) -> Result<bool, String> {
    let r = &s[i];
    let p = &r.pre;
    let mut senses = team.clone();
    senses.target = p.get("Target").and_then(Value::as_u64);
    senses.last_target_time = p.get("lastTargetTime").and_then(f64_hex);
    senses.last_switch_to_aggressor = p.get("lastTimeSwitchedTargetToFocusAggressor").and_then(f64_hex);
    senses.targeting_cooldown = r.pre_f32("TargetingCooldown").unwrap_or(5.0);
    senses.switch_cooldown = r.pre_f32("SwitchTargetToFocusAggressorCooldown").unwrap_or(5.0);
    senses.forget_after = r.pre_f32("timeToForgetSightings.Value").unwrap_or(30.0);
    senses.recent_attackers =
        arr(p, "recentAttackers.*.Key").iter().zip(arr(p, "recentAttackers.*.Value")).filter_map(|(k, v)| Some((k.as_u64()?, f64_hex(v)?))).collect();
    let mut w = Recorded { facts: HashMap::new(), bodies: HashMap::new(), occlusion_asked: 0 };
    let mut sight = Sight { params: params(r), ..Sight::default() };
    for (id, st, body) in memory(p) {
        sight.memory.insert(id, st);
        w.bodies.insert(id, body);
    }
    let mut near = Vec::new();
    for x in &s[i + 1..end] {
        if x.method() == "CanTarget"
            && let Some(f) = facts::facts(x)
        {
            w.facts.insert(f.id, f);
        }
        if x.f == UPDATE
            && let Some(id) = x.v.get("entity").and_then(Value::as_u64)
        {
            near.push(id);
            let body = || Some(Body { position: x.v_v3("entity.transform.position")?, rotation: quat(x.v.get("entity.transform.rotation")?)?, size_y: x.v_v3("entity.bounds.size")?[1], player: None });
            if let Some(b) = body() {
                w.bodies.insert(id, b);
            }
        }
    }
    if w.facts.values().any(Facts::non_npc_player) {
        return Ok(false);
    }
    sight.last_tick = p.get("_lastTickTime").and_then(f64_hex);
    sight.next_refresh = p.get("nextRefreshTime").and_then(f64_hex).unwrap_or(0.0);
    let pos = r.pre_v3("baseEntity.transform.position").ok_or("no position")?;
    let rot = p.get("baseEntity.transform.rotation").and_then(quat).ok_or("no rotation")?;
    let (scale, c, e) = (r.pre_v3("baseEntity.transform.lossyScale"), r.pre_v3("baseEntity.bounds.center"), r.pre_v3("baseEntity.bounds.extents"));
    let mut me = Me::new(r.ent.unwrap_or(0), pos, rot, scale.ok_or("no scale")?, c.ok_or("no center")?, e.ok_or("no extents")?);
    me.in_combat = p.get("baseEntity.flags").and_then(Value::as_i64).is_some_and(|f| f & 0x200 != 0);
    me.override_direction = p.get("_agent.overrideDirectionWS").is_some_and(|v| !v.is_null());
    me.day = r.statics.get("TOD_Sky.Instance.IsDay").and_then(Value::as_bool).unwrap_or(true);
    me.now = r.statics.get("UnityEngine.Time.timeAsDouble").and_then(f64_hex).ok_or("no timeAsDouble")?;
    if !sight.tick(&mut senses, &mut w, &me, &near) {
        return Err(format!("Tick #{}: ours turned it away (next {})", r.seq, sight.next_refresh));
    }
    compare(r, &sight, &senses)
}

/// Known diff: same keys, other order — the dictionary's free list after a removal isn't recorded.
pub const KNOWN_ORDER: &str = "known (dict free list): ";
/// Known diff: clarity ≤ 2 ulps off — the eye transform's matrix → quaternion step isn't modelled.
pub const KNOWN_ULP: &str = "known (eye rotation ulps): ";

fn compare(r: &Rec, sight: &Sight, senses: &Senses) -> Result<bool, String> {
    let q = &r.post;
    let theirs: Vec<(u64, Status)> = memory(q).into_iter().map(|(id, st, _)| (id, st)).collect();
    let ours: Vec<(u64, Status)> = sight.memory.iter().map(|(id, st)| (id, st.clone())).collect();
    let at = |what: &str| format!("Tick #{} ent {:?}: {what}", r.seq, r.ent);
    if ours.iter().map(|e| e.0).ne(theirs.iter().map(|e| e.0)) {
        let (mut a, mut b): (Vec<u64>, Vec<u64>) = (ours.iter().map(|e| e.0).collect(), theirs.iter().map(|e| e.0).collect());
        let msg = format!("memory keys {a:?}, vanilla {b:?}");
        a.sort_unstable();
        b.sort_unstable();
        return Err(if a == b { format!("{KNOWN_ORDER}{}", at(&msg)) } else { at(&msg) });
    }
    for ((id, a), (_, b)) in ours.iter().zip(&theirs) {
        if format!("{a:?}") != format!("{b:?}") || !bits_eq(a, b) {
            let near = bits_eq(&Status { clarity: b.clarity, ..a.clone() }, b) && a.clarity.to_bits().abs_diff(b.clarity.to_bits()) <= 2;
            let msg = at(&format!("entry {id}:\n  ours    {a:?}\n  vanilla {b:?}"));
            return Err(if near { format!("{KNOWN_ULP}{msg}") } else { msg });
        }
    }
    let target = (senses.target, senses.last_target_time);
    let vt = (q.get("Target").and_then(Value::as_u64), q.get("lastTargetTime").and_then(f64_hex));
    if target != vt {
        return Err(at(&format!("target {target:?}, vanilla {vt:?}")));
    }
    let next = q.get("nextRefreshTime").and_then(f64_hex);
    if Some(sight.next_refresh) != next || q.get("HasPlayerInVicinity").and_then(Value::as_bool) != Some(sight.has_player) {
        return Err(at(&format!("next refresh {} (player {}), vanilla {next:?}", sight.next_refresh, sight.has_player)));
    }
    Ok(true)
}

fn bits_eq(a: &Status, b: &Status) -> bool {
    let fs = |s: &Status| {
        [s.clarity, s.time_visible, s.time_not_visible, s.time_aware_and_visible, s.time_not_aware_and_visible, s.time_watched, s.time_not_watched, s.time_aimed_at, s.time_not_aimed_at]
            .into_iter()
            .chain(s.last_known)
            .chain(s.predicted)
            .map(f32::to_bits)
            .collect::<Vec<_>>()
    };
    fs(a) == fs(b) && a.last_time_surprised.map(f64::to_bits) == b.last_time_surprised.map(f64::to_bits)
}
