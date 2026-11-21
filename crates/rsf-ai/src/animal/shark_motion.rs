//! `SimpleShark`'s steering: the water-column clamp, the shrink-wrapped patrol ring, sphere-cast
//! obstacle avoidance and the turn/speed/position integration. Transform reads and writes, the
//! water level and physics are the host's ([`SharkEnv`]).

use super::shark::{SharkEnv, SimpleShark};
use crate::math::{self, V3};
use rsf_unity::{arr, mathf, rot, unity};

/// `SimpleShark.GenerateIdlePoints*`' `layerMask`.
const IDLE_MASK: i32 = 10551553;
/// `UpdateObstacleAvoidance`'s `layerMask`.
const OBSTACLE_MASK: i32 = 1503764737;
const UP: V3 = [0.0, 1.0, 0.0];
const ZERO: V3 = [0.0; 3];

fn scale(v: V3, k: f32) -> V3 {
    [v[0] * k, v[1] * k, v[2] * k]
}

fn neg(v: V3) -> V3 {
    [-v[0], -v[1], -v[2]]
}

/// `Vector3Ex.Direction(aimAt, aimFrom)`.
pub fn direction(at: V3, from: V3) -> V3 {
    arr::normalized(math::sub(at, from))
}

/// `Vector3.Distance`.
pub fn distance(a: V3, b: V3) -> f32 {
    arr::magnitude(math::sub(a, b))
}

/// `transform.forward` / `transform.right`.
fn forward(env: &mut impl SharkEnv) -> V3 {
    arr::rotate(env.rotation(), [0.0, 0.0, 1.0])
}

fn right(env: &mut impl SharkEnv) -> V3 {
    arr::rotate(env.rotation(), [1.0, 0.0, 0.0])
}

impl SimpleShark {
    /// port: SimpleShark.WaterClamp
    pub fn water_clamp(&self, env: &mut impl SharkEnv, mut point: V3) -> V3 {
        let (mut water, terrain) = env.water_and_terrain_surface(point);
        let mut min = terrain + self.min_floor_dist;
        let mut max = water - self.min_surface_dist;
        if env.convars().force_surface_amount != 0.0 {
            water = env.water_surface(point);
            min = water + env.convars().force_surface_amount;
            max = min;
        }
        point[1] = mathf::clamp(point[1], min, max);
        point
    }

    /// port: SimpleShark.GenerateIdlePoints_Shrinkwrap
    pub fn generate_idle_points_shrinkwrap(&mut self, env: &mut impl SharkEnv, center: V3, radius: f32, height_offset: f32, stagger_offset: f32) {
        const SITE: &str = "SimpleShark.GenerateIdlePoints_Shrinkwrap";
        self.patrol_path.clear();
        let mut deg = 0.0f32;
        let (water, terrain) = env.water_and_terrain_surface(center);
        for _ in 0..32 {
            deg += 360.0 / 32.0;
            let mut v = env.point_on_circle(center, radius * 2.0, deg);
            let dir = direction(center, v);
            v = match env.sphere_cast(v, self.obstacle_detection_radius, dir, radius + stagger_offset, IDLE_MASK) {
                Some(hit) => math::sub(hit.point, scale(dir, 6.0)),
                None => math::add(v, scale(dir, radius)),
            };
            if stagger_offset != 0.0 {
                let r = env.draw_range(SITE, 0.0 - stagger_offset, stagger_offset);
                v = math::add(v, scale(dir, r));
            }
            v[1] += env.draw_range(SITE, 0.0 - height_offset, height_offset);
            v[1] = mathf::clamp(v[1], terrain + 3.0, water - 3.0);
            self.patrol_path.push(v);
        }
    }

    /// port: SimpleShark.GetDesiredSpeed
    fn desired_speed(&self, env: &mut impl SharkEnv) -> f32 {
        if !self.is_startled(env) { self.min_speed } else { self.max_speed }
    }

    /// port: SimpleShark.GetTurnSpeed
    pub fn turn_speed(&self, env: &mut impl SharkEnv) -> f32 {
        if self.is_startled(env) {
            return self.max_turn_speed;
        }
        if self.obstacle_avoidance_scale != 0.0 {
            return mathf::lerp_exact(self.min_turn_speed, self.max_turn_speed, self.obstacle_avoidance_scale);
        }
        self.min_turn_speed
    }

    /// port: SimpleShark.GetCurrentSpeed
    fn current_speed(&self) -> f32 {
        self.current_speed
    }

    /// port: SimpleShark.UpdateObstacleAvoidance
    pub(super) fn update_obstacle_avoidance(&mut self, env: &mut impl SharkEnv, delta: f32) {
        self.time_since_last_obstacle_check += delta;
        if self.time_since_last_obstacle_check < 0.5 {
            return;
        }
        let fwd = forward(env);
        let pos = env.position();
        let (r, range) = (self.obstacle_detection_radius, self.obstacle_detection_range);
        if let Some(mut hit) = env.sphere_cast(pos, r, fwd, range, OBSTACLE_MASK) {
            let side = scale(right(env), 0.25);
            let low = math::add(pos, scale([0.0, -1.0, 0.0], 0.25));
            let a = env.sphere_cast(math::add(low, side), r, fwd, range, OBSTACLE_MASK).map_or(ZERO, |h| h.point);
            let b = env.sphere_cast(math::sub(low, side), r, fwd, range, OBSTACLE_MASK).map_or(ZERO, |h| h.point);
            if !arr::eq(a, ZERO) && !arr::eq(b, ZERO) {
                // TODO(exact): no rsf-unity Plane port; `new Plane(a, b, c).normal` = Normalize(Cross(b - a, c - a)).
                let normal = arr::normalized(arr::cross(math::sub(a, hit.point), math::sub(b, hit.point)));
                if !arr::eq(normal, ZERO) {
                    hit.normal = normal;
                }
            }
            self.cached_obstacle_normal = hit.normal;
            self.cached_obstacle_distance = hit.distance;
            self.obstacle_avoidance_scale = 1.0 - mathf::inverse_lerp_exact(2.0, range * 0.75, hit.distance);
        } else {
            // TODO(exact): rsf-unity has no bit-exact Mathf.MoveTowards (this one narrows each step).
            self.obstacle_avoidance_scale = mathf::move_towards(self.obstacle_avoidance_scale, 0.0, self.time_since_last_obstacle_check * 2.0);
            if self.obstacle_avoidance_scale == 0.0 {
                self.cached_obstacle_distance = 0.0;
            }
        }
        self.time_since_last_obstacle_check = 0.0;
    }

    /// port: SimpleShark.UpdateDirection
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub(super) fn update_direction(&mut self, env: &mut impl SharkEnv, delta: f32) {
        let dest = self.water_clamp(env, self.destination);
        let pos = env.position();
        let mut v = direction(dest, pos);
        if self.obstacle_avoidance_scale != 0.0 {
            let right = right(env);
            let side = if !arr::eq(self.cached_obstacle_normal, ZERO) {
                let q = rot::look_rotation_forced_up(arr::vec3(self.cached_obstacle_normal), arr::vec3(UP));
                let lhs = arr::arr(unity::rotate(q, arr::vec3([0.0, 0.0, 1.0])));
                if !(arr::dot(lhs, right) > arr::dot(lhs, neg(right))) { neg(right) } else { right }
            } else {
                right
            };
            v = arr::normalized(scale(side, self.obstacle_avoidance_scale));
        }
        if !arr::eq(v, ZERO) {
            let b = unity::look_rotation(arr::vec3(v), arr::vec3(UP));
            let q = unity::lerp(arr::quat4(env.rotation()), b, delta * self.turn_speed(env));
            env.set_rotation(arr::arr4(q));
        }
    }

    /// port: SimpleShark.UpdatePosition
    pub(super) fn update_position(&self, env: &mut impl SharkEnv, delta: f32) {
        let fwd = forward(env);
        let p = math::add(env.position(), scale(scale(fwd, self.current_speed()), delta));
        let p = self.water_clamp(env, p);
        env.set_position(p);
    }

    /// port: SimpleShark.UpdateSpeed
    pub(super) fn update_speed(&mut self, env: &mut impl SharkEnv, delta: f32) {
        let d = self.desired_speed(env);
        self.current_speed = mathf::lerp_exact(self.current_speed, d, delta * 4.0);
    }
}
