//! `PoolPhysics.Engine`: the pool table's 2D ball simulation, state and queries; the tick is
//! pool_tick_port. Breadth pass: unwired. Callbacks (`OnBallPocketed`, `OnBallCollision`,
//! `OnWallCollision`) are a closure that gets the engine back, so a handler can change balls
//! mid-tick as vanilla's `Pooltable.OnBallPocketed` does.

use std::collections::HashMap;

use super::pool_data_port::{Ball, Pocket, RaycastHit, STOP_THRESHOLD_SQR, V2, Wall, intersect_ray_circle, intersect_ray_segment};
use crate::math::mathf;

/// Vanilla's `!(d < 0) && !(d > best)`: a NaN distance passes.
fn in_range(d: f32, best: f32) -> bool {
    use std::cmp::Ordering::{Greater, Less};
    d.partial_cmp(&0.0) != Some(Less) && d.partial_cmp(&best) != Some(Greater)
}

/// `PoolPhysics.Engine`
#[derive(Debug, Clone)]
pub struct Engine {
    pub drag_constant: f32,
    pub balls: Vec<Ball>,
    pub walls: Vec<Wall>,
    pub pockets: Vec<Pocket>,
    ball_index_lookup: HashMap<i32, usize>,
    has_initialised: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// `new Engine()` (or `Pool.Get<Engine>`): `Setup`.
    pub fn new() -> Self {
        let mut e = Engine { drag_constant: 0.55, balls: Vec::new(), walls: Vec::new(), pockets: Vec::new(), ball_index_lookup: HashMap::new(), has_initialised: false };
        e.setup();
        e
    }

    /// port: PoolPhysics.Engine.Setup
    #[crate::probe::hit]
    pub fn setup(&mut self) {
        self.ball_index_lookup = HashMap::new();
        self.has_initialised = true;
    }

    /// port: PoolPhysics.Engine.Teardown — lists cleared and freed; `hasInitialised` is never reset.
    #[crate::probe::hit]
    pub fn teardown(&mut self) {
        if self.has_initialised {
            self.balls.clear();
            self.walls.clear();
            self.pockets.clear();
            self.ball_index_lookup.clear();
        }
    }

    /// port: PoolPhysics.Engine.EnterPool
    #[crate::probe::hit]
    pub fn enter_pool(&mut self) {
        self.teardown();
    }

    /// port: PoolPhysics.Engine.LeavePool
    #[crate::probe::hit]
    pub fn leave_pool(&mut self) {
        self.setup();
    }

    /// port: PoolPhysics.Engine.get_IsReady
    #[crate::probe::hit]
    pub fn is_ready(&self) -> bool {
        self.has_initialised
    }

    /// port: PoolPhysics.Engine.AddBall — an id already present is ignored.
    #[crate::probe::hit]
    pub fn add_ball(&mut self, ball: Ball) {
        if self.has_initialised && !self.ball_index_lookup.contains_key(&ball.id) {
            self.ball_index_lookup.insert(ball.id, self.balls.len());
            self.balls.push(ball);
        }
    }

    /// port: PoolPhysics.Engine.AddWall
    #[crate::probe::hit]
    pub fn add_wall(&mut self, wall: Wall) {
        if self.has_initialised {
            self.walls.push(wall);
        }
    }

    /// port: PoolPhysics.Engine.AddPocket
    #[crate::probe::hit]
    pub fn add_pocket(&mut self, pocket: Pocket) {
        if self.has_initialised {
            self.pockets.push(pocket);
        }
    }

    /// port: PoolPhysics.Engine.RemoveBall — an unknown id only logs.
    #[crate::probe::hit]
    pub fn remove_ball(&mut self, id: i32) {
        if !self.has_initialised {
            return;
        }
        let Some(&i) = self.ball_index_lookup.get(&id) else { return };
        self.balls.remove(i);
        self.ball_index_lookup.remove(&id);
        self.rebuild_ball_index_lookup();
    }

    /// port: PoolPhysics.Engine.GetBall — default for an unknown id.
    #[crate::probe::hit]
    pub fn get_ball(&self, id: i32) -> Ball {
        if !self.has_initialised {
            return Ball::default();
        }
        self.ball_index_lookup.get(&id).map_or_else(Ball::default, |&i| self.balls[i])
    }

    fn with_ball(&mut self, id: i32, f: impl FnOnce(&mut Ball)) {
        if !self.has_initialised {
            return;
        }
        if let Some(&i) = self.ball_index_lookup.get(&id) {
            f(&mut self.balls[i]);
        }
    }

    /// port: PoolPhysics.Engine.SetBallPosition — also stops it.
    #[crate::probe::hit]
    pub fn set_ball_position(&mut self, id: i32, pos: V2) {
        self.with_ball(id, |b| {
            b.position = pos;
            b.velocity = V2::ZERO;
        });
    }

    /// port: PoolPhysics.Engine.SetBallVelocity
    #[crate::probe::hit]
    pub fn set_ball_velocity(&mut self, id: i32, vel: V2) {
        self.with_ball(id, |b| b.velocity = vel);
    }

    /// port: PoolPhysics.Engine.SetBallIsKinematic — kinematic also stops it.
    #[crate::probe::hit]
    pub fn set_ball_is_kinematic(&mut self, id: i32, is_kinematic: bool) {
        self.with_ball(id, |b| {
            b.is_kinematic = is_kinematic;
            if is_kinematic {
                b.velocity = V2::ZERO;
            }
        });
    }

    /// port: PoolPhysics.Engine.ApplyForce — added straight to the velocity.
    #[crate::probe::hit]
    pub fn apply_force(&mut self, id: i32, force: V2) {
        self.with_ball(id, |b| b.velocity = b.velocity.add(force));
    }

    /// port: PoolPhysics.Engine.HasMovingBalls
    #[crate::probe::hit]
    pub fn has_moving_balls(&self) -> bool {
        self.balls.iter().any(|b| !b.is_kinematic && b.velocity.sqr_magnitude() > STOP_THRESHOLD_SQR)
    }

    /// port: PoolPhysics.Engine.Raycast — walls first, then non-kinematic balls; each hit no
    /// farther than the best so far replaces it.
    #[crate::probe::hit]
    pub fn raycast(&self, origin: V2, direction: V2, max_distance: f32, ignore_ball_id: i32, include_balls: bool, include_walls: bool) -> Option<RaycastHit> {
        if !self.has_initialised || max_distance <= 0.0 || direction.sqr_magnitude() <= mathf::EPSILON {
            return None;
        }
        let direction = direction.normalized();
        let mut hit = None;
        let mut best = max_distance;
        if include_walls {
            for (i, w) in self.walls.iter().enumerate() {
                if let Some(d) = intersect_ray_segment(origin, direction, w.a, w.b)
                    && in_range(d, best)
                {
                    best = d;
                    hit = Some(RaycastHit { point: origin.add(direction.scale(d)), normal: w.normal, distance: d, ball_id: -1, wall_index: i as i32 });
                }
            }
        }
        if include_balls {
            for b in self.balls.iter().filter(|b| !b.is_kinematic && b.id != ignore_ball_id) {
                if let Some(d) = intersect_ray_circle(origin, direction, b.position, b.radius)
                    && in_range(d, best)
                {
                    let point = origin.add(direction.scale(d));
                    best = d;
                    hit = Some(RaycastHit { point, normal: point.sub(b.position).normalized(), distance: d, ball_id: b.id, wall_index: -1 });
                }
            }
        }
        hit
    }

    /// port: PoolPhysics.Engine.RebuildBallIndexLookup
    #[crate::probe::hit]
    pub fn rebuild_ball_index_lookup(&mut self) {
        self.ball_index_lookup.clear();
        for (i, b) in self.balls.iter().enumerate() {
            self.ball_index_lookup.insert(b.id, i);
        }
    }
}
