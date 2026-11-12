//! The oracle's [`AnimalEnv`]: a ported state body's engine leaves answered from the records
//! nested in vanilla's call of that body, in order. Every answer is tallied (the count of what
//! the oracle still takes from vanilla instead of computing); a leaf ours calls that vanilla
//! didn't, or with other arguments, fails the life.

use std::collections::BTreeMap;

use serde_json::Value;

use super::facts;
use super::record::{Rec, f32_hex, subtree_end, v3};
use crate::animal::env::{AnimalEnv, Gait, MontageId};
use crate::math::V3;
use crate::montage::{Clip, Montage};
use crate::rng::UnityRandom;
use crate::senses::{Facts, Senses};

/// A montage ours started: its clock and the next frame its `PlayServerTick` steps.
#[derive(Debug, Clone)]
pub struct Clock {
    pub m: Montage,
    pub next_frame: u64,
}

/// The oracle state that outlives one call: Random, time, montage clocks, tallies.
#[derive(Debug, Default)]
pub struct EnvState {
    pub rng: UnityRandom,
    pub now: f64,
    pub frame: u64,
    /// `Time.deltaTime` (the deterministic capture's fixed frame).
    pub dt: f32,
    pub montages: Vec<Clock>,
    pub senses: Senses,
    pub bite_due: Option<f64>,
    pub tally: BTreeMap<String, usize>,
    /// What ours computed and vanilla's record confirmed, by kind.
    pub checked: BTreeMap<String, usize>,
    pub err: Option<String>,
}

impl EnvState {
    pub fn answer(&mut self, what: &str) {
        *self.tally.entry(what.into()).or_default() += 1;
    }

    pub fn checked(&mut self, what: &str) {
        *self.checked.entry(what.into()).or_default() += 1;
    }

    pub fn fail(&mut self, msg: String) {
        self.err.get_or_insert(msg);
    }

    /// `Senses.FindTarget` = `CanTarget(Target)`, vanilla's call `r` giving the target's facts;
    /// ours' CanTarget must agree with its result.
    pub fn find_target(&mut self, r: Option<&Rec>) -> Option<Facts> {
        let Some(r) = r else {
            self.fail("ours called SenseComponent.CanTarget, vanilla did not".into());
            return None;
        };
        let f = facts::facts(r);
        if f.as_ref().map(|f| f.id) != self.senses.target {
            self.fail(format!("CanTarget #{} on {:?}, ours' target {:?}", r.seq, f.as_ref().map(|f| f.id), self.senses.target));
        }
        let ours = self.senses.find_target(f.as_ref(), self.now).is_some();
        self.checked("senses:CanTarget");
        if Some(ours) != r.ret().and_then(Value::as_bool) {
            self.fail(format!("CanTarget #{}: ours {ours}", r.seq));
        }
        f.filter(|_| ours)
    }
}

pub struct RecEnv<'a, 's> {
    recs: &'a [Rec],
    cur: usize,
    end: usize,
    call: &'a Rec,
    pub st: &'s mut EnvState,
}

fn bits(a: V3) -> [u32; 3] {
    a.map(f32::to_bits)
}

impl<'a, 's> RecEnv<'a, 's> {
    /// The body of `recs[i]` (its nested records).
    pub fn new(recs: &'a [Rec], i: usize, st: &'s mut EnvState) -> Self {
        Self { recs, cur: i + 1, end: subtree_end(recs, i), call: &recs[i], st }
    }

    /// The next nested record of `suffix` matching `pred`, its own subtree skipped.
    fn find(&mut self, suffix: &str, pred: impl Fn(&Rec) -> bool) -> Option<&'a Rec> {
        let recs = self.recs;
        let i = (self.cur..self.end).find(|&i| recs[i].f.ends_with(suffix) && pred(&recs[i]))?;
        self.cur = subtree_end(recs, i);
        Some(&recs[i])
    }

    /// `find`, tallied; vanilla not calling it fails the life.
    fn leaf(&mut self, suffix: &str, pred: impl Fn(&Rec) -> bool) -> Option<&'a Rec> {
        let r = self.find(suffix, pred);
        match r {
            Some(_) => self.st.answer(&format!("leaf:{suffix}")),
            None => self.st.fail(format!("ours called {suffix} in {}, vanilla did not", self.call.f)),
        }
        r
    }

    fn ret_bool(r: Option<&Rec>) -> bool {
        r.and_then(|r| r.ret()?.as_bool()).unwrap_or(false)
    }

    fn check(&mut self, ok: bool, what: &str) {
        self.st.checked(what);
        if !ok {
            self.st.fail(format!("{what} differs in {}", self.call.f));
        }
    }

    /// The nested record of `suffix`, without moving the cursor.
    fn peek(&self, suffix: &str) -> Option<&'a Rec> {
        self.recs[self.cur..self.end].iter().find(|r| r.f.ends_with(suffix))
    }

    fn clock(&mut self, id: MontageId) -> Option<&mut Clock> {
        self.st.montages.get_mut(id as usize)
    }
}

impl AnimalEnv for RecEnv<'_, '_> {
    fn now(&self) -> f64 {
        self.st.now
    }

    fn rng(&mut self) -> &mut UnityRandom {
        &mut self.st.rng
    }

    fn position(&mut self) -> V3 {
        self.call.pre_v3("Owner.transform.position").unwrap_or_default()
    }

    fn roam_reset(&mut self) {
        self.st.senses.clear_target();
    }

    fn nav_position(&mut self) -> V3 {
        self.call.pre_v3("Agent.nextPosition.Value").unwrap_or_default()
    }

    fn donut_points(&mut self, center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        let r = self.leaf(".FindDonutPointsInCircle", |_| true)?;
        let f = |k: &str| r.v.get(k).and_then(f32_hex).map(f32::to_bits);
        let same = r.v_v3("center").map(bits) == Some(bits(center))
            && f("maxRadius") == Some(max_radius.to_bits())
            && f("minRadius") == Some(min_radius.to_bits())
            && f("angleOffset") == Some(angle.to_bits())
            && r.v.get("count").and_then(Value::as_i64) == Some(i64::from(count));
        self.check(same, "FindDonutPointsInCircle's arguments");
        if !Self::ret_bool(Some(r)) {
            return None;
        }
        Some(r.v.get("points")?.as_array()?.iter().filter_map(v3).collect())
    }

    fn shuffled(&mut self, _points: Vec<V3>) -> Option<Vec<V3>> {
        self.st.fail("unrecorded: the fallback donut's Environment.TickCount shuffle".into());
        None
    }

    fn favored_terrain(&mut self, p: V3) -> bool {
        let r = self.leaf(".IsPositionOnFavoredTerrain", |r| r.v.contains_key("positionWS"));
        self.check(r.and_then(|r| r.v_v3("positionWS")).map(bits) == Some(bits(p)), "IsPositionOnFavoredTerrain's point");
        Self::ret_bool(r)
    }

    fn water_depth(&mut self, _p: V3) -> f32 {
        self.st.fail("unrecorded: WaterLevel.GetOverallWaterDepth".into());
        0.0
    }

    fn sample_position(&mut self, _p: V3, _max_distance: f32) -> Option<V3> {
        let r = self.leaf(".SamplePositionPoly", |_| true)?;
        Self::ret_bool(Some(r)).then(|| r.v_v3("hit")).flatten()
    }

    fn can_swim(&mut self) -> bool {
        let r = self.peek(".TrySetRoamDestination").or(self.recs[..self.cur].iter().rev().find(|r| r.f.ends_with(".TrySetRoamDestination")));
        r.and_then(|r| r.pre.get("Agent.canSwim")?.as_bool()).unwrap_or(false)
    }

    fn in_water(&mut self, p: V3) -> bool {
        let r = self.leaf(".IsInWater", |r| r.v.contains_key("positionWS"));
        self.check(r.and_then(|r| r.v_v3("positionWS")).map(bits) == Some(bits(p)), "IsInWater's point");
        Self::ret_bool(r)
    }

    fn set_destination(&mut self, p: V3, auto_braking: bool) -> bool {
        let r = self.leaf(".SetDestinationWithParams", |r| r.v.contains_key("targetPositionNS.Value"));
        let same = r.is_some_and(|r| {
            r.v_v3("targetPositionNS.Value").map(bits) == Some(bits(p))
                && r.v.get("autoBraking").and_then(Value::as_bool) == Some(auto_braking)
        });
        self.check(same, "SetDestinationWithParams' arguments");
        Self::ret_bool(r)
    }

    fn set_speed_ratio(&mut self, ratio: f32, min: Gait, max: Gait) {
        let r = self.find(".SetSpeedRatio", |_| true);
        let same = r.is_some_and(|r| {
            r.v.get("ratio").and_then(f32_hex).map(f32::to_bits) == Some(ratio.to_bits())
                && r.v.get("minSpeed").and_then(Value::as_i64) == Some(i64::from(min))
                && r.v.get("maxSpeed").and_then(Value::as_i64) == Some(i64::from(max))
        });
        self.check(same, "SetSpeedRatio's arguments");
    }

    fn has_path(&mut self) -> bool {
        self.st.answer("leaf:hasPath");
        self.call.pre.get("Agent.hasPath").and_then(Value::as_bool).unwrap_or(false)
    }

    fn reset_path(&mut self) {}

    fn play_montage(&mut self, clip: &Clip, speed: f32, pause_agent: bool) -> MontageId {
        let r = self.find(".PlayServerAndTakeFromPool", |_| true);
        let same = r.is_some_and(|r| {
            r.v.get("data.length").and_then(f32_hex).map(f32::to_bits) == Some(clip.length.to_bits())
                && r.v.get("playbackSpeed").and_then(f32_hex).map(f32::to_bits) == Some(speed.to_bits())
                && r.v.get("pauseAgent").and_then(Value::as_bool) == Some(pause_agent)
        });
        self.check(same, "the montage played");
        // PlayServer stops whatever the player was playing
        for c in &mut self.st.montages {
            c.m.playing = false;
        }
        self.st.montages.push(Clock { m: Montage::start(clip.length, speed), next_frame: self.st.frame });
        (self.st.montages.len() - 1) as MontageId
    }

    fn montage_playing(&mut self, id: MontageId) -> bool {
        let (frame, dt) = (self.st.frame, self.st.dt);
        let Some(c) = self.clock(id) else { return false };
        while c.next_frame < frame {
            c.m.tick(dt);
            c.next_frame += 1;
        }
        let ours = c.m.playing;
        if let Some(t) = self.call.pre.get("animState.isPlaying").and_then(Value::as_bool) {
            self.check(t == ours, "montage isPlaying");
        }
        ours
    }

    fn stop_montage(&mut self, id: MontageId, _interrupt: bool) {
        if let Some(c) = self.clock(id) {
            c.m.playing = false;
        }
    }

    fn find_target(&mut self) -> Option<u64> {
        let r = self.find(".CanTarget", |_| true);
        self.st.find_target(r).map(|f| f.id)
    }

    fn invoke_bite(&mut self, delay: Option<f32>) {
        self.st.bite_due = delay.map(|d| self.st.now + f64::from(d));
    }

    fn cancel_bite(&mut self) {
        self.st.bite_due = None;
    }

    fn chase_enter(&mut self) -> u8 {
        self.base_call(".OnStateEnter")
    }

    fn chase_update(&mut self, _dt: f32) -> u8 {
        self.base_call(".OnStateUpdate")
    }

    fn chase_exit(&mut self) {
        self.base_call(".OnStateExit");
    }
}

impl RecEnv<'_, '_> {
    /// The body's `base.X()` call (the first nested record of that method), answered.
    fn base_call(&mut self, method: &str) -> u8 {
        let r = self.leaf(method, |_| true);
        r.and_then(|r| r.ret()?.as_u64()).unwrap_or(0) as u8
    }
}
