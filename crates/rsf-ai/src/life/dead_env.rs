//! [`RecEnv`]'s death leaves: the killing hit from vanilla's `PlayDeathAnim` record (an input, as
//! the attacker's facts are), the agent's speed and the owner's facing from ours when it ran.

use super::env::RecEnv;
use super::record::f32_hex;
use crate::animal::env::Gait;
use crate::math::{self, V3};

impl RecEnv<'_, '_> {
    fn death_rec(&self) -> Option<&super::record::Rec> {
        self.peek(".PlayDeathAnim")
    }

    pub(super) fn rec_death_hit(&mut self) -> Option<V3> {
        let r = self.death_rec();
        if r.and_then(|r| r.v.get("diedOfNaturalCauses")?.as_bool()) != Some(false) {
            return None;
        }
        r.and_then(|r| r.v_v3("payload.hitInfo.attackNormal"))
    }

    pub(super) fn rec_agent_speed(&mut self) -> f32 {
        let theirs = self.death_rec().and_then(|r| r.v.get("this.Agent.speed").and_then(f32_hex)).unwrap_or(0.0);
        let Some(ours) = self.st.corpse.map(|c| c.speed) else {
            self.st.answer("leaf:Agent.speed");
            return theirs;
        };
        self.check(ours.to_bits() == theirs.to_bits(), &format!("agent: speed at death ({ours} vs {theirs})"));
        ours
    }

    pub(super) fn rec_gait_speed(&mut self, gait: Gait) -> f32 {
        let theirs = self.death_rec().and_then(|r| r.v.get("this.Agent.runSpeed").and_then(f32_hex)).unwrap_or(0.0);
        let Some(c) = self.st.corpse else {
            self.st.answer("leaf:Agent.runSpeed");
            return theirs;
        };
        let ours = c.speeds[gait.clamp(0, 5) as usize];
        self.check(ours.to_bits() == theirs.to_bits(), "agent: run speed");
        ours
    }

    pub(super) fn rec_forward(&mut self) -> V3 {
        let theirs = self.death_rec().and_then(|r| r.v_v3("this.Owner.transform.forward")).unwrap_or_default();
        let Some(c) = self.st.corpse else {
            self.st.answer("leaf:Owner.forward");
            return theirs;
        };
        // the rotation is ≤ 16 ulps from vanilla's (life::check_pose)
        let ours = math::rotate(c.rotation, [0.0, 0.0, 1.0]);
        self.check(math::distance(ours, theirs) < 1e-5, "agent: forward at death (≤ 1e-5)");
        ours
    }
}
