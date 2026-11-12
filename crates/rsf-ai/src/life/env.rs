//! The oracle's [`AnimalEnv`]: a ported state body's engine leaves, from the records nested in
//! vanilla's call of that body, in order. With a navmesh at hand ([`super::loco`]) the agent and
//! navmesh leaves are ours and the records only confirm them; the rest are answered from the
//! records and tallied. A leaf ours calls that vanilla didn't, or with other arguments, fails the
//! life.

use serde_json::Value;

use super::record::{Rec, f32_hex, subtree_end, v3};
use super::state::EnvState;
use crate::agent::DestParams;
use crate::agent::burst::Quat;
use crate::animal::env::{AnimalEnv, Gait, MontageId};
use crate::math::V3;
use crate::montage::Clip;

pub struct RecEnv<'a, 's> {
    recs: &'a [Rec],
    cur: usize,
    end: usize,
    pub(super) call: &'a Rec,
    pub st: &'s mut EnvState<'a>,
}

pub(super) fn bits(a: V3) -> [u32; 3] {
    a.map(f32::to_bits)
}

impl<'a, 's> RecEnv<'a, 's> {
    /// The body of `recs[i]` (its nested records).
    pub fn new(recs: &'a [Rec], i: usize, st: &'s mut EnvState<'a>) -> Self {
        Self { recs, cur: i + 1, end: subtree_end(recs, i), call: &recs[i], st }
    }

    /// The next nested record of `suffix` matching `pred`, its own subtree skipped.
    pub(super) fn find(&mut self, suffix: &str, pred: impl Fn(&Rec) -> bool) -> Option<&'a Rec> {
        let recs = self.recs;
        let i = (self.cur..self.end).find(|&i| recs[i].f.ends_with(suffix) && pred(&recs[i]))?;
        self.cur = subtree_end(recs, i);
        Some(&recs[i])
    }

    /// `find`, tallied; vanilla not calling it fails the life.
    pub(super) fn leaf(&mut self, suffix: &str, pred: impl Fn(&Rec) -> bool) -> Option<&'a Rec> {
        let r = self.find(suffix, pred);
        match r {
            Some(_) => self.st.answer(&format!("leaf:{suffix}")),
            None => self.st.fail(format!("ours called {suffix} in {}, vanilla did not", self.call.f)),
        }
        r
    }

    /// `find` for a call ours computes: vanilla not making it fails the life.
    pub(super) fn ours(&mut self, suffix: &str, pred: impl Fn(&Rec) -> bool) -> Option<&'a Rec> {
        let r = self.find(suffix, pred);
        if r.is_none() {
            self.st.fail(format!("ours called {suffix} in {}, vanilla did not", self.call.f));
        }
        r
    }

    pub(super) fn ret_bool(r: Option<&Rec>) -> bool {
        r.and_then(|r| r.ret()?.as_bool()).unwrap_or(false)
    }

    pub(super) fn check(&mut self, ok: bool, what: &str) {
        self.st.checked(what);
        if !ok {
            self.st.fail(format!("{what} differs in {} #{}", self.call.f, self.call.seq));
        }
    }

    /// The nested record of `suffix`, without moving the cursor.
    pub(super) fn peek(&self, suffix: &str) -> Option<&'a Rec> {
        self.recs[self.cur..self.end].iter().find(|r| r.f.ends_with(suffix))
    }

    /// `Time.time`.
    pub(super) fn time(&self) -> f32 {
        self.st.now as f32
    }
}

impl AnimalEnv for RecEnv<'_, '_> {
    fn now(&self) -> f64 {
        self.st.now
    }

    fn draw_range(&mut self, _: &'static str, min: f32, max: f32) -> f32 {
        self.st.rng.range(min, max)
    }

    fn draw_int(&mut self, _: &'static str, min: i32, max: i32) -> i32 {
        self.st.rng.range_int(min, max)
    }

    fn draw_value(&mut self, _: &'static str) -> f32 {
        self.st.rng.value()
    }

    fn position(&mut self) -> V3 {
        let theirs = self.call.pre_v3("Owner.transform.position").unwrap_or_default();
        let Some(ours) = self.st.loco.as_ref().map(|l| l.agent.position) else { return theirs };
        self.check(bits(ours) == bits(theirs), "agent: Owner.transform.position");
        ours
    }

    fn roam_reset(&mut self) {
        self.st.senses.clear_target();
    }

    fn nav_position(&mut self) -> V3 {
        let theirs = self.call.pre_v3("Agent.nextPosition.Value").unwrap_or_default();
        let Some(ours) = self.st.loco.as_ref().map(|l| l.agent.next_position()) else { return theirs };
        self.check(bits(ours) == bits(theirs), "agent: nextPosition");
        ours
    }

    fn donut_points(&mut self, center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        self.loco_donut(center, max_radius, min_radius, angle, count)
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

    fn sample_position(&mut self, p: V3, max_distance: f32) -> Option<V3> {
        self.loco_sample(p, max_distance)
    }

    fn can_swim(&mut self) -> bool {
        if let Some(l) = &self.st.loco {
            return l.agent.p.can_swim;
        }
        let r = self.peek(".TrySetRoamDestination").or(self.recs[..self.cur].iter().rev().find(|r| r.f.ends_with(".TrySetRoamDestination")));
        r.and_then(|r| r.pre.get("Agent.canSwim")?.as_bool()).unwrap_or(false)
    }

    fn in_water(&mut self, p: V3) -> bool {
        let r = self.leaf(".IsInWater", |r| r.v.contains_key("positionWS"));
        self.check(r.and_then(|r| r.v_v3("positionWS")).map(bits) == Some(bits(p)), "IsInWater's point");
        Self::ret_bool(r)
    }

    fn set_destination(&mut self, p: V3, auto_braking: bool, d: DestParams) -> bool {
        self.loco_destination(p, auto_braking, d)
    }

    fn set_speed_ratio(&mut self, ratio: f32, min: Gait, max: Gait) {
        let r = self.find(".SetSpeedRatio", |_| true);
        let same = r.is_some_and(|r| {
            r.v.get("ratio").and_then(f32_hex).map(f32::to_bits) == Some(ratio.to_bits())
                && r.v.get("minSpeed").and_then(Value::as_i64) == Some(i64::from(min))
                && r.v.get("maxSpeed").and_then(Value::as_i64) == Some(i64::from(max))
        });
        self.check(same, "SetSpeedRatio's arguments");
        if let Some(l) = &mut self.st.loco {
            l.agent.set_speed_ratio(ratio, min, max);
        }
    }

    fn has_path(&mut self) -> bool {
        let theirs = self.call.pre.get("Agent.hasPath").and_then(Value::as_bool).unwrap_or(false);
        let Some(ours) = self.st.loco.as_ref().map(|l| l.agent.following) else {
            self.st.answer("leaf:hasPath");
            return theirs;
        };
        self.check(ours == theirs, "agent: hasPath");
        ours
    }

    fn reset_path(&mut self) {
        if let Some(l) = &mut self.st.loco {
            l.agent.reset_path();
        } else if let Some(c) = &mut self.st.corpse {
            // the dying state's exit, after OnDied dropped the agent: `_desiredSpeed = 0`
            c.speed = 0.0;
        }
    }

    fn play_montage(&mut self, clip: &Clip, speed: f32, pause_agent: bool) -> MontageId {
        self.rec_play_montage(clip, speed, pause_agent)
    }

    fn montage_playing(&mut self, id: MontageId) -> bool {
        self.rec_montage_playing(id)
    }

    fn stop_montage(&mut self, id: MontageId, _interrupt: bool) {
        self.rec_stop_montage(id);
    }

    fn play_root_motion(&mut self, clip: &Clip) -> MontageId {
        self.rec_play_root_motion(clip.length)
    }

    fn death_hit(&mut self) -> Option<V3> {
        self.rec_death_hit()
    }

    fn agent_speed(&mut self) -> f32 {
        self.rec_agent_speed()
    }

    fn gait_speed(&mut self, gait: Gait) -> f32 {
        self.rec_gait_speed(gait)
    }

    fn forward(&mut self) -> V3 {
        self.rec_forward()
    }

    fn swimming(&mut self) -> bool {
        self.st.answer("leaf:IsSwimming");
        self.peek(".PlayDeathAnim").and_then(|r| r.v.get("this.Agent.IsSwimming")?.as_bool()).unwrap_or(false)
    }

    fn invoke_ragdoll(&mut self, delay: f32) {
        self.st.ragdoll_due = Some(self.st.now + f64::from(delay));
    }

    fn start_ragdoll(&mut self) {
        self.ours(".StartRagdoll", |_| true);
        // the corpse's loot slots draw (LootSpawnSlots: not in the capture)
        if let Some(s) = self.call.post_rng {
            self.st.rng = s;
            self.st.answer("leaf:StartRagdoll loot draws");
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

    fn find_target_position(&mut self) -> Option<V3> {
        let r = self.find(".CanTarget", |_| true);
        self.st.find_target(r).map(|f| f.position)
    }

    fn clear_target(&mut self) {
        self.st.senses.clear_target();
    }

    fn rotation(&mut self) -> Quat {
        if let Some(l) = &self.st.loco {
            return l.agent.rotation;
        }
        let q = self.call.pre.get("Owner.transform.rotation").and_then(Value::as_array);
        let q: Vec<f32> = q.into_iter().flatten().filter_map(f32_hex).collect();
        q.try_into().unwrap_or([0.0, 0.0, 0.0, 1.0])
    }

    fn set_rotation(&mut self, q: Quat) {
        if let Some(l) = &mut self.st.loco {
            l.agent.rotation = q;
        }
    }

    fn angular_speed(&mut self) -> f32 {
        self.st.loco.as_ref().map_or(0.0, |l| l.agent.p.angular_speed)
    }
}

impl RecEnv<'_, '_> {
    /// Vanilla's donut points of record `r`.
    pub(super) fn donut_of(r: &Rec) -> Option<Vec<V3>> {
        Some(r.v.get("points")?.as_array()?.iter().filter_map(v3).collect())
    }
}
