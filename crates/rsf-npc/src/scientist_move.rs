//! `ScientistBrain`'s moving states: Chase and Combat thinks, Roam and Dismounted entries.

use rsf_ai::math::{add, distance, V3};

use crate::base_states as base;
use crate::brain::Core;
use crate::event::Status;
use crate::nav::{MovePointQuery, Npc, Speed};
use crate::scientist::{input_target, Roam, Scientist};

const UP: V3 = [0.0, 1.0, 0.0];
/// `ChaseState`'s LOS linecast mask.
const CHASE_LOS_MASK: i32 = 1_218_519_297;

impl Scientist {
    /// port: ScientistBrain+ChaseState.StateThink
    pub(crate) fn chase_think(&mut self, core: &Core, h: &mut dyn Npc) -> Status {
        if self.chase.error {
            return Status::Error;
        }
        let Some(target) = input_target(core) else { return Status::Error };
        let me = h.position(core.owner).unwrap_or_default();
        let at = h.position(target).unwrap_or_default();
        let n = h.nav_params();
        let num = distance(at, me);
        if h.is_los(Some(target)) || num <= n.face_target_chase_distance || self.common.time_in_state <= 5.0 {
            h.set_facing_entity(target);
        } else {
            h.clear_facing_override();
        }
        h.set_current_speed(if num <= 10.0 { Speed::Normal } else { Speed::Fast });
        let time = h.time();
        if time > self.chase.next_position_update_time {
            self.chase.next_position_update_time = time + h.range("ScientistBrain+ChaseState.StateThink", 0.5, 1.0);
            let Some(pos) = self.chase_destination(core, h, target, me, at, num) else { return Status::Error };
            h.set_destination(pos, if num < 10.0 { Speed::Normal } else { Speed::Fast }, 0.0);
        }
        if h.moving() { Status::Running } else { Status::Finished }
    }

    /// The move-point / LOS-sample choice of the chase think; None = no flag (Error).
    fn chase_destination(&mut self, core: &Core, h: &mut dyn Npc, target: u64, me: V3, at: V3, num: f32) -> Option<V3> {
        let n = h.nav_params();
        let zone = h.information_zone(at)?;
        let max = n.best_movement_point_max_distance;
        let mut pos = me;
        let mut point = h.best_move_point_near(zone, target, max, MovePointQuery::default());
        let mut flag = point.is_some();
        if !flag && n.can_path_find_to_chase_target_if_no_move_point {
            let num2 = max * n.path_find_chase_los_distance_multiplier;
            let home = core.memory.position.get(4).unwrap_or_default();
            if num <= num2 && distance(at, home) <= num2 {
                let is_player = h.combat(target).is_some_and(|c| c.is_player);
                let mut sample = me;
                let mut clear = false;
                for _ in 0..n.path_find_chase_los_attempt_count {
                    sample = add(h.random_position_around(at, 1.5, 7.0), UP);
                    if is_player {
                        clear = !h.linecast(add(at, UP), sample, CHASE_LOS_MASK);
                    }
                    if clear {
                        break;
                    }
                }
                if clear {
                    pos = sample;
                }
                flag = clear;
                let time = h.time();
                self.chase.next_position_update_time = time + h.range("ScientistBrain+ChaseState.StateThink", 5.0, 8.0);
            }
        }
        if !flag && n.can_use_random_move_point_if_non_found {
            point = h.best_move_point_near(zone, target, max, MovePointQuery { return_closest: false, return_random: true });
            if point.is_some() {
                self.chase.next_position_update_time = h.time() + 15.0;
            }
            flag = true;
        }
        if !flag {
            let q = MovePointQuery { return_closest: true, return_random: n.can_path_find_to_chase_target_if_no_move_point };
            point = h.best_move_point_near(zone, target, max, q);
            flag = point.is_some();
        }
        if let Some(p) = point {
            h.set_used_by(p, Some(5.0));
            let (pp, r) = (h.point_position(p), h.point_radius(p));
            pos = h.random_position_around(pp, 0.0, r - 0.3);
        }
        flag.then_some(pos)
    }

    /// port: ScientistBrain+CombatState.StateThink
    pub(crate) fn combat_think(&mut self, core: &Core, h: &mut dyn Npc) -> Status {
        match input_target(core) {
            Some(t) => h.set_facing_entity(t),
            None => h.clear_facing_override(),
        }
        let time = h.time();
        if time > self.combat.next_action_time {
            const SITE: &str = "ScientistBrain+CombatState.StateThink";
            if h.range_int(SITE, 0, 3) == 1 {
                self.combat.next_action_time = time + h.range(SITE, 1.0, 2.0);
                h.set_ducked(true);
                h.stop();
            } else {
                self.combat.next_action_time = time + h.range(SITE, 2.0, 3.0);
                h.set_ducked(false);
                let to = h.random_position_around(self.combat.start, 1.0, 2.0);
                h.set_destination(to, Speed::Normal, 0.0);
            }
        }
        Status::Running
    }
}

/// port: ScientistBrain+DismountedState.StateEnter
pub(crate) fn dismounted_enter(core: &Core, h: &mut dyn Npc, pos: V3) -> bool {
    if !core.path_finder {
        return false;
    }
    let Some(zone) = h.information_zone(pos) else { return false };
    let point = h.best_cover_point(zone, pos, pos, 25.0, 50.0);
    if let Some(p) = point {
        h.set_used_by(p, Some(10.0));
    }
    let to = point.map_or(pos, |p| h.point_position(p));
    h.set_destination(to, Speed::Fast, 0.0)
}

/// port: ScientistBrain+RoamState.StateEnter
pub(crate) fn roam_enter(r: &mut Roam, core: &Core, h: &mut dyn Npc, pos: V3) {
    r.base.enter(h.time());
    r.error = true;
    if let Some(p) = r.point.take() {
        h.clear_if_used_by(p);
    }
    if !core.path_finder {
        return;
    }
    let n = h.nav_params();
    let anchor = base::roam_anchor(core, n.max_roam_distance_from_home, pos);
    let fwd = h.eyes_body_forward();
    r.point = h.best_roam_point(anchor, pos, fwd, n.max_roam_distance_from_home, n.best_roam_point_max_distance);
    if let Some(p) = r.point {
        let at = h.point_position(p);
        if h.set_destination(at, Speed::Slow, 0.0) {
            h.set_used_by(p, None);
            r.error = false;
        } else {
            h.set_used_by(p, Some(600.0));
        }
    }
}
