//! [`RecEnv`]'s agent and navmesh leaves: ours on the life's navmesh when it has one (vanilla's
//! nested record then only confirms the arguments and the result), else vanilla's answer.

use serde_json::Value;

use super::env::{RecEnv, bits};
use super::record::f32_hex;
use crate::agent::DestParams;
use crate::math::V3;

impl RecEnv<'_, '_> {
    pub(super) fn loco_donut(&mut self, center: V3, max: f32, min: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        let Some(l) = self.st.loco.as_mut() else {
            let r = self.leaf(".FindDonutPointsInCircle", |_| true)?;
            self.donut_args(r, center, max, min, angle, count);
            return if Self::ret_bool(Some(r)) { Self::donut_of(r) } else { None };
        };
        let ours = l.agent.donut(&l.nav, center, max, min, angle, count);
        let r = self.ours(".FindDonutPointsInCircle", |_| true)?;
        self.donut_args(r, center, max, min, angle, count);
        let theirs = if Self::ret_bool(Some(r)) { Self::donut_of(r) } else { None };
        let same = ours.as_ref().map(|v| v.iter().copied().map(bits).collect::<Vec<_>>())
            == theirs.as_ref().map(|v| v.iter().copied().map(bits).collect::<Vec<_>>());
        self.check(same, "navmesh: FindDonutPointsInCircle");
        ours
    }

    fn donut_args(&mut self, r: &super::record::Rec, center: V3, max: f32, min: f32, angle: f32, count: i32) {
        let f = |k: &str| r.v.get(k).and_then(f32_hex).map(f32::to_bits);
        let same = r.v_v3("center").map(bits) == Some(bits(center))
            && f("maxRadius") == Some(max.to_bits())
            && f("minRadius") == Some(min.to_bits())
            && f("angleOffset") == Some(angle.to_bits())
            && r.v.get("count").and_then(Value::as_i64) == Some(i64::from(count));
        self.check(same, "FindDonutPointsInCircle's arguments");
    }

    pub(super) fn loco_sample(&mut self, p: V3, max: f32) -> Option<V3> {
        let Some(l) = self.st.loco.as_mut() else {
            let r = self.leaf(".SamplePositionPoly", |_| true)?;
            return Self::ret_bool(Some(r)).then(|| r.v_v3("hit")).flatten();
        };
        let ours = l.agent.sample(&l.nav, p, max);
        let r = self.ours(".SamplePositionPoly", |_| true);
        let theirs = r.and_then(|r| Self::ret_bool(Some(r)).then(|| r.v_v3("hit")).flatten());
        self.check(ours.map(bits) == theirs.map(bits), "navmesh: SamplePosition");
        ours
    }

    pub(super) fn loco_destination(&mut self, p: V3, auto_braking: bool, d: DestParams) -> bool {
        let time = self.time();
        let r = match self.st.loco.is_some() {
            true => self.ours(".SetDestinationWithParams", |r| r.v.contains_key("targetPositionNS.Value")),
            false => self.leaf(".SetDestinationWithParams", |r| r.v.contains_key("targetPositionNS.Value")),
        };
        let same = r.is_some_and(|r| {
            r.v_v3("targetPositionNS.Value").map(bits) == Some(bits(p)) && r.v.get("autoBraking").and_then(Value::as_bool) == Some(auto_braking)
        });
        self.check(same, "SetDestinationWithParams' arguments");
        let theirs = Self::ret_bool(r);
        let Some(l) = self.st.loco.as_mut() else { return theirs };
        let ours = l.agent.set_destination_with(&l.nav, p, auto_braking, d, time);
        self.check(ours == theirs, "agent: SetDestinationWithParams");
        ours
    }
}
