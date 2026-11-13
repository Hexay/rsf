//! [`FleeNav`] over the [`Oracle`]: roam/flee positions, the navigator's stopping distance, the
//! scarecrow's flags, attack side and beancans.

use rsf_ai::math::V3;
use serde_json::Value;

use super::host_impl::unrecorded;
use super::oracle::Oracle;
use super::value::v3;
use crate::nav::FleeNav;

/// `Flags.Reserved3`.
const RESERVED3: i64 = 0x200;

impl FleeNav for Oracle<'_> {
    fn best_roam_position(&mut self, anchor: V3, fallback: V3, min: f32, max: f32, from_anchor: bool) -> V3 {
        let args = [
            ("anchorPos", Oracle::pos_arg(anchor)),
            ("fallbackPos", Oracle::pos_arg(fallback)),
            ("minRange", Oracle::f_arg(min)),
            ("maxRange", Oracle::f_arg(max)),
        ];
        let name = if from_anchor { "BasePathFinder.GetBestRoamPositionFromAnchor" } else { "BasePathFinder.GetBestRoamPosition" };
        v3(&self.leaf(name, None, &args)).unwrap_or_else(|| unrecorded(name))
    }

    /// Gotcha: the probe does not record the `out` result; a found position is answered from the
    /// `SetDestination` that follows.
    fn best_flee_position(&mut self, from: u64, fallback: V3, min: f32, max: f32) -> Option<V3> {
        let args = [
            ("fleeFrom", Value::from(from)),
            ("fallbackPos", Oracle::pos_arg(fallback)),
            ("minRange", Oracle::f_arg(min)),
            ("maxRange", Oracle::f_arg(max)),
        ];
        let found = self.leaf("BasePathFinder.GetBestFleePosition", None, &args).as_bool().unwrap_or(false);
        found.then(|| self.next_arg_v3("BaseNavigator.SetDestination", "pos").unwrap_or_else(|| unrecorded("flee result")))
    }

    fn update_interval_elapsed(&mut self, interval: f32) -> bool {
        let r = self.leaf("BaseNavigator.UpdateIntervalElapsed", Some(self.owner), &[("updateInterval", Oracle::f_arg(interval))]);
        r.as_bool().unwrap_or_else(|| unrecorded("UpdateIntervalElapsed"))
    }

    fn stopping_distance(&mut self) -> f32 {
        self.stopping
    }

    fn set_stopping_distance(&mut self, d: f32) {
        self.stopping = d;
    }

    fn set_reserved3(&mut self, on: bool) {
        self.flags = if on { self.flags | RESERVED3 } else { self.flags & !RESERVED3 };
    }

    fn can_attack(&mut self, target: u64) -> bool {
        let r = self.leaf("ScarecrowNPC.CanAttack", Some(self.owner), &[("entity", Value::from(target))]);
        r.as_bool().unwrap_or(false)
    }

    fn start_attacking(&mut self, target: u64) {
        self.leaf("ScarecrowNPC.StartAttacking", Some(self.owner), &[("target", Value::from(target))]);
    }

    fn stop_attacking(&mut self) {
        self.act("ScarecrowNPC.StopAttacking", &[]);
    }

    /// Statics the probe cannot read: answered by whether vanilla went on to `TryUseThrownWeapon`.
    fn beancans_allowed(&mut self) -> bool {
        self.next_is("NPCPlayer.TryUseThrownWeapon")
    }

    fn try_use_thrown_weapon(&mut self, target: u64, attack_rate: f32) -> bool {
        let args = [("target", Value::from(target)), ("attackRate", Oracle::f_arg(attack_rate))];
        self.leaf("NPCPlayer.TryUseThrownWeapon", Some(self.owner), &args).as_bool().unwrap_or(false)
    }

    fn aiming(&mut self) -> bool {
        self.this_b("modelState.aiming")
    }

    fn roam_around_home_point(&mut self) -> bool {
        self.this_b("RoamAroundHomePoint")
    }
}
