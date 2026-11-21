//! `BaseNavigator`'s movement tick (`Think` → `UpdateMovement`) and facing overrides, with the
//! `NPCPlayerNavigator` overrides when [`Motion::npc_player`]. Unwired: no rsf-server host yet.

use rsf_ai::math::{add, distance, normalized, sub, V3};

use crate::math::{direction_2d, distance_2d, scale};
pub use crate::move_host::{AimTarget, Facing, Motion, MoveHost};
use crate::move_host::{BASE_NAV_MASK, BASE_NAV_MOVEMENT_FRAME_INTERVAL, MAX_STEP_UP_DISTANCE, STUCK_TRIGGER_DURATION};
use crate::nav::Speed;
use crate::navigator::{AgentHost, NavType, Navigator};

const UP: V3 = [0.0, 1.0, 0.0];

impl Navigator {
    /// port: BaseNavigator.Think
    pub fn think(&mut self, m: &mut Motion, h: &mut dyn MoveHost, delta: f32) {
        if self.cv.move_ && self.cv.navthink && h.has_entity() {
            self.update_navigation(m, h, delta);
        }
    }

    /// port: BaseNavigator.UpdateNavigation
    pub fn update_navigation(&mut self, m: &mut Motion, h: &mut dyn MoveHost, delta: f32) {
        self.update_movement(m, h, delta);
    }

    /// port: BaseNavigator.UpdateMovement
    fn update_movement(&mut self, m: &mut Motion, h: &mut dyn MoveHost, delta: f32) {
        if !self.cv.move_ || !self.can_update_movement(m, h) {
            return;
        }
        let mut to = h.position();
        if m.trigger_stuck_event {
            self.stuck_timer += delta;
            if self.current != NavType::None && self.stuck_timer >= STUCK_TRIGGER_DURATION {
                if distance(h.position(), self.stuck_check_position) <= m.stuck_distance {
                    h.on_stuck();
                }
                self.stuck_timer = 0.0;
                self.stuck_check_position = h.position();
            }
        }
        if self.current == NavType::Base {
            to = self.destination;
        } else if self.is_on_navmesh_link(h) {
            h.nav_link_traversal(delta, &mut to);
        } else if self.has_path(h) {
            to = self.next_path_position(h);
        } else if self.current == NavType::Custom {
            to = self.destination;
        }
        if self.validate_next_position(h, to) {
            let swimming = h.navigator_is_swimming();
            self.update_speed(m, h, delta, swimming);
            self.update_position_and_rotation(m, h, to, delta);
        }
    }

    /// port: BaseNavigator.CanUpdateMovement
    /// port: NPCPlayerNavigator.CanUpdateMovement
    pub fn can_update_movement(&mut self, m: &Motion, h: &mut dyn MoveHost) -> bool {
        if h.has_entity() && !h.is_alive() {
            return false;
        }
        if !m.npc_player {
            return true;
        }
        if h.npc_is_wounded() {
            return false;
        }
        if self.current == NavType::NavMesh && (h.npc_is_dormant() || !h.npc_sync_position()) && h.agent_enabled() {
            let at = h.server_position();
            self.set_destination(h, at, 1.0, 0.0, 0.0);
            return false;
        }
        true
    }

    /// port: BaseNavigator.CanEnableNavMeshNavigation
    /// port: NPCPlayerNavigator.CanEnableNavMeshNavigation
    pub fn can_enable_navmesh_navigation(&self, m: &Motion, h: &mut dyn MoveHost) -> bool {
        if !self.can_use_navmesh {
            return false;
        }
        !(m.npc_player && h.npc_is_mounted() && !m.can_navigate_mounted)
    }

    /// port: BaseNavigator.IsOnNavMeshLink
    pub fn is_on_navmesh_link(&self, h: &mut dyn MoveHost) -> bool {
        h.agent_enabled() && h.agent_is_on_off_mesh_link()
    }

    /// port: BaseNavigator.HasPath
    /// `Agent == null` is the host's (`agent_enabled` false).
    pub fn has_path(&self, h: &mut dyn MoveHost) -> bool {
        (h.agent_enabled() && h.agent_has_path()) || h.astar_peek().is_some()
    }

    /// port: BaseNavigator.IsSwimming
    pub fn is_swimming(&self, h: &mut dyn MoveHost) -> bool {
        h.navigator_is_swimming()
    }

    /// port: BaseNavigator.GetNextPathPosition
    fn next_path_position(&self, h: &mut dyn MoveHost) -> V3 {
        if let Some((node, n)) = h.astar_peek()
            && n > 0
        {
            return node.unwrap_or_else(|| h.position());
        }
        h.agent_next_position_ws()
    }

    /// port: BaseNavigator.ValidateNextPosition
    fn validate_next_position(&self, h: &mut dyn MoveHost, to: V3) -> bool {
        let ok = h.valid_bounds(to);
        if h.has_entity() && !ok && !h.is_destroyed() {
            // TODO(exact): `this.ToString()` / `Vector3.ToString()` formatting
            h.debug_log(&format!("Invalid NavAgent Position: {to:?} (destroying)"));
            h.kill();
            return false;
        }
        true
    }

    /// port: BaseNavigator.UpdateSpeed
    fn update_speed(&self, m: &Motion, h: &mut dyn MoveHost, _delta: f32, swimming: bool) {
        let mut num = self.target_speed(m);
        if m.low_health_speed_reduction_trigger_fraction > 0.0 && h.health_fraction() <= m.low_health_speed_reduction_trigger_fraction {
            num = num.min(m.speed * m.low_health_max_speed_fraction);
        }
        h.set_agent_speed(num * if swimming { m.swimming_speed_multiplier } else { 1.0 });
    }

    /// port: BaseNavigator.GetTargetSpeed
    pub fn target_speed(&self, m: &Motion) -> f32 {
        m.speed * self.current_speed_fraction
    }

    /// port: BaseNavigator.SetCurrentSpeed
    pub fn set_current_speed(&mut self, speed: Speed) {
        self.current_speed_fraction = self.speed_fraction(speed);
    }

    /// port: BaseNavigator.ReachedPosition
    pub fn reached_position(&self, h: &mut dyn MoveHost, p: V3) -> bool {
        distance(p, h.position()) <= self.stopping_distance
    }

    /// port: BaseNavigator.UpdatePositionAndRotation
    /// port: NPCPlayerNavigator.UpdatePositionAndRotation
    fn update_position_and_rotation(&mut self, m: &mut Motion, h: &mut dyn MoveHost, to: V3, delta: f32) {
        self.base_update_position(m, h, &mut to.clone(), delta);
        if m.npc_player && m.facing == Facing::None {
            match self.current {
                NavType::NavMesh => {
                    let v = h.agent_desired_velocity_ws();
                    h.set_aim_direction(normalized(v));
                }
                NavType::AStar | NavType::Base => {
                    let at = h.position();
                    h.set_aim_direction(direction_2d(to, at));
                }
                _ => {}
            }
        }
    }

    fn base_update_position(&mut self, m: &mut Motion, h: &mut dyn MoveHost, to: &mut V3, mut delta: f32) {
        if self.current == NavType::AStar
            && let Some((_, n)) = h.astar_peek()
            && n > 0
        {
            let (at, step) = (h.position(), h.agent_speed() * delta);
            h.set_position(crate::math::move_towards_v(at, *to, step));
            let local = h.local_position();
            h.set_server_position(local);
            if self.reached_position(h, *to) {
                if h.astar_pop() == 0 {
                    self.stop(h);
                    return;
                }
                if let Some((Some(p), _)) = h.astar_peek() {
                    *to = p;
                }
            }
        }
        if self.current == NavType::NavMesh {
            let dest = h.agent_destination_ws();
            if self.reached_position(h, dest) {
                self.stop(h);
            }
            if h.has_entity() {
                h.set_server_position(*to);
            }
        }
        if self.current == NavType::Base {
            m.frame_count += 1;
            m.accum_delta += delta;
            if m.frame_count < BASE_NAV_MOVEMENT_FRAME_INTERVAL {
                return;
            }
            m.frame_count = 0;
            delta = m.accum_delta;
            m.accum_delta = 0.0;
            let sp = h.server_position();
            let dir = direction_2d(self.destination, sp);
            let speed = h.agent_speed();
            let next = add(sp, scale(scale(dir, delta), speed));
            let step_up = scale(UP, MAX_STEP_UP_DISTANCE);
            let from = add(sp, step_up);
            let ray = normalized(sub(add(next, step_up), add(sp, step_up)));
            let max = distance(from, add(next, step_up)) + 0.25;
            if h.raycast(from, ray, max, BASE_NAV_MASK) {
                return;
            }
            let origin = add(next, scale(UP, MAX_STEP_UP_DISTANCE + 0.3));
            let Some(ground) = h.sphere_cast(origin, 0.25, [0.0, -1.0, 0.0], 10.0, BASE_NAV_MASK) else { return };
            if ground[1] - sp[1] > MAX_STEP_UP_DISTANCE {
                return;
            }
            h.set_server_position(ground);
            if self.reached_position(h, *to) {
                self.stop(h);
            }
        }
        if m.facing != Facing::None {
            self.apply_facing_direction_override(m, h);
        }
    }

    /// port: BaseNavigator.ApplyFacingDirectionOverride
    /// port: NPCPlayerNavigator.ApplyFacingDirectionOverride
    pub fn apply_facing_direction_override(&self, m: &mut Motion, h: &mut dyn MoveHost) {
        if !m.npc_player || m.facing == Facing::None || h.npc_is_unity_null() {
            return;
        }
        if m.facing == Facing::Direction {
            h.set_aim_direction(m.facing_direction_override);
        } else if let Some(t) = m.facing_entity {
            let dir = aim_direction(h, t);
            m.facing_direction_override = dir;
            h.set_aim_direction(dir);
        }
    }

    /// port: BaseNavigator.Init
    /// port: NPCPlayerNavigator.Init
    /// `BaseEntity` / `Agent` / `NPCPlayerEntity` are the host's (it is bound to them); `Agent != null`.
    pub fn init(&mut self, h: &mut dyn MoveHost, acceleration: f32, turn_speed: f32, default_area: &str) {
        h.set_agent_acceleration(acceleration);
        h.set_agent_angular_speed(turn_speed);
        h.init_query_filter(default_area);
        self.set_current_type(h, NavType::None);
    }

    /// port: BaseNavigator.StopNavMesh
    pub fn stop_navmesh(&mut self, h: &mut dyn AgentHost) {
        self.set_navmesh_enabled(h, false);
    }
}

impl Motion {
    /// port: BaseNavigator.SetFacingDirectionEntity
    pub fn set_facing_direction_entity(&mut self, id: Option<u64>) {
        self.facing = Facing::Entity;
        self.facing_entity = id;
    }

    /// port: BaseNavigator.SetFacingDirectionOverride
    pub fn set_facing_direction_override(&mut self, dir: V3) {
        self.facing = Facing::Direction;
        self.override_facing_direction = true;
        self.facing_direction_override = dir;
    }

    /// port: BaseNavigator.ClearFacingDirectionOverride
    pub fn clear_facing_direction_override(&mut self) {
        self.facing = Facing::None;
        self.override_facing_direction = false;
        self.facing_entity = None;
    }

    /// port: BaseNavigator.TopologyPreference
    pub fn topology_preference(&self) -> i32 {
        self.topology_preference
    }

    /// port: BaseNavigator.TopologyPrevent
    pub fn topology_prevent(&self) -> i32 {
        self.topology_prevent
    }
}

/// port: BaseNavigator.GetNavMeshAgentID
/// `settings` = `NavMesh.GetSettingsByIndex(i)`'s (agentTypeID, `GetSettingsNameFromID`) in index order.
pub fn nav_mesh_agent_id(settings: &[(i32, String)], name: &str) -> i32 {
    settings.iter().find(|(_, n)| n == name).map_or(-1, |(id, _)| *id)
}

/// port: NPCPlayerNavigator.GetAimDirection
pub fn aim_direction(h: &mut dyn MoveHost, target: u64) -> V3 {
    let me = h.position();
    let Some(t) = h.aim_target(target) else {
        let fwd = h.npc_body_forward();
        return direction_2d(add(me, scale(fwd, 1000.0)), me);
    };
    if distance_2d(me, t.position) <= 0.75 {
        return direction_2d(t.position, me);
    }
    let eyes = h.npc_eyes_position();
    normalized(sub(target_aim_position_offset(&t), eyes))
}

/// port: NPCPlayerNavigator.TargetAimPositionOffset
pub fn target_aim_position_offset(t: &AimTarget) -> V3 {
    if t.is_player {
        if t.sleeping_or_wounded {
            return add(t.position, scale(UP, 0.1));
        }
        if let Some(e) = t.eyes {
            return sub(e, scale(UP, 0.15));
        }
    }
    t.center
}
