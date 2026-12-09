//! `PoolPhysics.Engine.Tick` and its stages. Breadth pass: unwired. `on` is the engine's
//! callbacks (see pool_physics_port).

use super::pool_data_port::{EngineEvent, MAX_SUBSTEPS, STOP_THRESHOLD_SQR, V2, closest_point_on_segment, deterministic_exp, sqrt};
use super::pool_physics_port::Engine;
use crate::math::{mathf, unity};

pub type OnEvent<'a> = dyn FnMut(&mut Engine, EngineEvent) + 'a;

impl Engine {
    /// port: PoolPhysics.Engine.Tick — substeps of integrate, walls, balls, pockets; then drag over
    /// the whole `delta`.
    #[crate::probe::hit]
    pub fn tick(&mut self, delta: f32, on: &mut OnEvent<'_>) {
        if !self.is_ready() || self.balls.is_empty() {
            return;
        }
        let n = self.compute_substeps(delta);
        let step = delta / n as f32;
        for _ in 0..n {
            self.integrate_positions(step);
            self.resolve_wall_collisions(on);
            self.resolve_ball_collisions(on);
            self.resolve_pockets(on);
        }
        self.apply_drag(delta);
    }

    /// port: PoolPhysics.Engine.ComputeSubsteps — enough that the fastest ball moves at most half
    /// the smallest radius per substep, 1..=32.
    #[crate::probe::hit]
    pub fn compute_substeps(&self, delta: f32) -> i32 {
        let mut max_sqr = 0.0f32;
        let mut min_radius = f32::MAX;
        for b in self.balls.iter().filter(|b| !b.is_kinematic) {
            let s = b.velocity.sqr_magnitude();
            if s > max_sqr {
                max_sqr = s;
            }
            if b.radius < min_radius {
                min_radius = b.radius;
            }
        }
        if max_sqr <= 0.0 || min_radius == f32::MAX || min_radius <= 0.0 {
            return 1;
        }
        let travel = sqrt(max_sqr) * delta;
        let half = min_radius * 0.5;
        mathf::clamp_int(mathf::ceil_to_int(travel / half), 1, MAX_SUBSTEPS)
    }

    /// port: PoolPhysics.Engine.IntegratePositions
    #[crate::probe::hit]
    pub fn integrate_positions(&mut self, delta: f32) {
        for b in self.balls.iter_mut().filter(|b| !b.is_kinematic) {
            b.position = b.position.add(b.velocity.scale(delta));
        }
    }

    /// port: PoolPhysics.Engine.ResolveWallCollisions — push out along the wall normal; an
    /// incoming ball reflects at 0.85.
    #[crate::probe::hit]
    pub fn resolve_wall_collisions(&mut self, on: &mut OnEvent<'_>) {
        if !self.is_ready() || self.walls.is_empty() {
            return;
        }
        for i in 0..self.balls.len() {
            let mut value = self.balls[i];
            if value.is_kinematic {
                continue;
            }
            for j in 0..self.walls.len() {
                let wall = self.walls[j];
                let closest = closest_point_on_segment(self.balls[i].position, wall.a, wall.b);
                if self.balls[i].position.sub(closest).magnitude() < value.radius {
                    let depth = value.position.sub(closest).dot(wall.normal);
                    value.position = value.position.add(wall.normal.scale(value.radius - depth));
                    if value.velocity.dot(wall.normal) < 0.0 {
                        value.velocity = V2::reflect(value.velocity, wall.normal);
                        value.velocity = value.velocity.scale(0.85);
                        let out = value.velocity.dot(wall.normal);
                        on(self, EngineEvent::WallCollision(value.position, out));
                    }
                    self.balls[i] = value;
                }
            }
        }
    }

    /// port: PoolPhysics.Engine.ApplyDrag — `exp(-drag·delta)` by a 4th-order polynomial; a ball
    /// left under the stop threshold stops.
    #[crate::probe::hit]
    pub fn apply_drag(&mut self, delta: f32) {
        if !self.is_ready() {
            return;
        }
        let k = deterministic_exp(((0.0 - f64::from(self.drag_constant)) * f64::from(delta)) as f32);
        for b in self.balls.clone() {
            if b.is_kinematic {
                continue;
            }
            let v = b.velocity.scale(k);
            self.set_ball_velocity(b.id, if v.sqr_magnitude() > STOP_THRESHOLD_SQR { v } else { V2::ZERO });
        }
    }

    /// port: PoolPhysics.Engine.ResolveBallCollisions — every ordered pair (i, j), each moved half
    /// the overlap; an approaching pair exchanges the normal velocity component.
    #[crate::probe::hit]
    pub fn resolve_ball_collisions(&mut self, on: &mut OnEvent<'_>) {
        if !self.is_ready() || self.balls.is_empty() {
            return;
        }
        for i in 0..self.balls.len() {
            let mut a = self.balls[i];
            if a.is_kinematic {
                continue;
            }
            for j in 0..self.balls.len() {
                if i == j {
                    continue;
                }
                let mut b = self.balls[j];
                if b.is_kinematic {
                    continue;
                }
                // the delta is a Vector3 local: Vector3 magnitude/normalized
                let d = b.position.sub(a.position).v3();
                let dist = unity::magnitude(d);
                let radii = a.radius + b.radius;
                if radii > dist {
                    let overlap = radii - dist;
                    let n = V2::from_v3(unity::normalized_v(d));
                    let push = n.scale(overlap).div(2.0);
                    a.position = a.position.sub(push);
                    b.position = b.position.add(push);
                    let closing = a.velocity.sub(b.velocity).dot(n);
                    if closing > 0.0 {
                        a.velocity = a.velocity.sub(n.scale(closing));
                        b.velocity = b.velocity.add(n.scale(closing));
                        on(self, EngineEvent::BallCollision(a.position.add(b.position).scale(0.5), closing));
                    }
                    self.balls[i] = a;
                    self.balls[j] = b;
                }
            }
        }
    }

    /// port: PoolPhysics.Engine.ResolvePockets — last ball first; one event per pocket it is in.
    #[crate::probe::hit]
    pub fn resolve_pockets(&mut self, on: &mut OnEvent<'_>) {
        if self.pockets.is_empty() {
            return;
        }
        for n in (0..self.balls.len()).rev() {
            let Some(&ball) = self.balls.get(n) else { continue };
            if ball.is_kinematic {
                continue;
            }
            for i in 0..self.pockets.len() {
                let p = self.pockets[i];
                if f64::from(ball.position.sub(p.position).sqr_magnitude()) < f64::from(p.radius) * f64::from(p.radius) {
                    on(self, EngineEvent::BallPocketed(ball.id));
                }
            }
        }
    }
}
