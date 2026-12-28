//! `DeliveryDrone`: its errand's states (`think`), each a goal for the motors (`drone_motors`). The errand itself
//! (marketplace, terminal, machine, state) is `Restored.delivery_drone`, as saved.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_unity::{mathf, unity};

use super::drone_state::{DeliveryFlight, THINK, errand, referred, state, with_y};
use super::{Timer, drone_route as route, marketplace, terminal, timer};
use crate::base::flags::RESERVED1;
use crate::deployable::ctx;
use crate::deployable::display::vending_drone::{DroneConfig, config};
use crate::entity::bounds::position;
use crate::entity::saved::Restored;

const THINK_SITE: &str = "DeliveryDrone.ServerInit";

fn wide(v: f32) -> f64 {
    f64::from(v)
}

/// The prefab's own numbers `think` reads.
struct Tuning {
    state_timeout: f32,
    tolerance: f32,
    cruise: f32,
    above_obstacle: f32,
    margin: f32,
    height_lock: f32,
    pick_up_ticks: i32,
}

impl Tuning {
    fn of(world: &World, e: Entity) -> Option<Self> {
        let io = ctx::prefab(world, e)?.io.as_ref()?;
        let f = |k: &str| io.get(k)?.as_f64().map(|v| v as f32);
        Some(Self {
            state_timeout: f("stateTimeout")?,
            tolerance: f("targetPositionTolerance")?,
            cruise: f("preferredCruiseHeight")?,
            above_obstacle: f("preferredHeightAboveObstacle")?,
            margin: f("marginAbovePreferredHeight")?,
            height_lock: f("obstacleHeightLockDuration")?,
            pick_up_ticks: i32::try_from(io.get("pickUpDelayInTicks")?.as_i64()?).ok()?,
        })
    }
}

/// port: DeliveryDrone.Think — `InvokeRandomized(0, 0.5, 0.25)`.
#[crate::probe::hit]
pub fn think(world: &mut World, e: Entity) {
    ctx::rearm_randomized(world, e, timer(Timer::Think), THINK.0, (THINK_SITE, THINK.1));
    let (Some(k), Some(c), Some(f)) = (Tuning::of(world, e), config(world, e, "config"), world.get::<DeliveryFlight>(e)) else { return };
    let changed = f.state_change;
    let job = errand(world, e);
    if (wide(crate::sim::realtime(world)) - wide(changed)) as f32 > k.state_timeout {
        tracing::error!("Delivery drone hasn't change state in too long, killing");
        return force_remove(world, e);
    }
    let market = referred(world, job.marketplace_id.0, marketplace::CLASS);
    let Some(market) = market.filter(|_| referred(world, job.terminal_id.0, terminal::CLASS).is_some()) else {
        tracing::error!("Delivery drone's marketplace or terminal was destroyed, killing");
        return force_remove(world, e);
    };
    let machine = referred(world, job.vending_machine_id.0, "VendingMachine");
    let velocity = super::drone_step::linear_velocity(world, e);
    let Some(mut flight) = world.get_mut::<DeliveryFlight>(e) else { return };
    let f = std::mem::take(&mut *flight);
    let Some(at) = position(world, e) else { return };
    let mut t = Thought { world, e, k, c, f, at, velocity, market, machine, state: job.state };
    let ends = t.run();
    let f = t.f;
    if let Some(mut flight) = world.get_mut::<DeliveryFlight>(e) {
        *flight = f;
    }
    if ends == End::Remove {
        force_remove(world, e);
    }
}

/// How a state's part of Think ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// `break`
    Break,
    /// `return`
    Return,
    /// ReturnDrone or ForceRemove
    Remove,
}

/// One Think's locals.
struct Thought<'w> {
    world: &'w mut World,
    e: Entity,
    k: Tuning,
    c: DroneConfig,
    f: DeliveryFlight,
    /// `currentPosition`
    at: Vec3,
    velocity: Vec3,
    market: Entity,
    machine: Option<Entity>,
    state: i32,
}

impl Thought<'_> {
    fn run(&mut self) -> End {
        if self.machine.is_none() && self.state <= state::ASCEND_BEFORE_RETURN {
            self.set_state(state::RETURN_TO_TERMINAL);
        }
        let ground = route::minimum_height(self.world, self.e, Vec3::ZERO);
        if let Some(y) = self.f.go_to_y {
            if ((wide(y) - wide(self.at.y)) as f32).abs() >= self.k.tolerance {
                self.f.target = Some(with_y(self.at, y));
                return End::Return;
            }
            self.f.go_to_y = None;
            self.f.obstacle_block = ctx::now(self.world);
            self.f.minimum_y_lock = Some(self.at.y);
        }
        let end = self.step(ground);
        if end == End::Break {
            self.keep_above_lock();
        }
        end
    }

    /// The `switch` on the state.
    fn step(&mut self, ground: f32) -> End {
        let pad = marketplace::launch_point(self.world, self.market).unwrap_or(self.at);
        match self.state {
            state::TAKEOFF => self.go(unity::add_v(pad, unity::scale_v(Vec3::UP, 15.0)), state::FLY_TO_VENDING_MACHINE),
            state::FLY_TO_VENDING_MACHINE => {
                let Some(y) = self.clear_height() else { return End::Return };
                let Some((_, over)) = self.descent(y) else { return End::Return };
                self.go(over, state::DESCEND_TO_VENDING_MACHINE);
            }
            state::DESCEND_TO_VENDING_MACHINE => {
                let Some((wait, _)) = self.descent(self.at.y) else { return End::Return };
                self.go(wait, state::PICK_UP_ITEMS);
            }
            state::PICK_UP_ITEMS => {
                self.f.pick_up_ticks += 1;
                if self.f.pick_up_ticks >= self.k.pick_up_ticks {
                    self.set_state(state::ASCEND_BEFORE_RETURN);
                }
            }
            state::ASCEND_BEFORE_RETURN => {
                let Some((_, over)) = self.descent(ground + self.k.cruise) else { return End::Return };
                self.go(over, state::RETURN_TO_TERMINAL);
            }
            state::RETURN_TO_TERMINAL => {
                let Some(y) = self.clear_height() else { return End::Return };
                let y = if unity::distance_2d(self.at, pad) < 30.0 { mathf::max(pad.y, y) } else { y };
                self.go(with_y(pad, y), state::LANDING);
            }
            state::LANDING => {
                self.f.set_target(pad);
                if self.is_at(pad) {
                    return End::Remove;
                }
            }
            _ => return End::Remove,
        }
        End::Break
    }

    /// `num + marginAbovePreferredHeight` of CalculatePreferredY; `None` when something under the way is higher than
    /// the drone, which then climbs first.
    fn clear_height(&mut self) -> Option<f32> {
        let heights = route::Heights { cruise: self.k.cruise, above_obstacle: self.k.above_obstacle };
        let (y, blocked) = route::preferred_y(self.world, self.e, &self.c, &heights, (self.at, self.velocity));
        let over = y + self.k.margin;
        if blocked && self.at.y < y {
            self.f.set_go_to_y(self.at, over);
            return None;
        }
        Some(over)
    }

    fn descent(&self, y: f32) -> Option<(Vec3, Vec3)> {
        route::descent_points(self.world, self.machine?, &self.c, y)
    }

    fn is_at(&self, p: Vec3) -> bool {
        unity::distance_v(p, self.at) < self.k.tolerance
    }

    /// `SetGoalPosition(p); if (IsAtGoalPosition()) SetState(next)`
    fn go(&mut self, p: Vec3, next: i32) {
        self.f.set_target(p);
        if self.is_at(p) {
            self.set_state(next);
        }
    }

    fn set_state(&mut self, next: i32) {
        self.state = next;
        self.f.state_change = crate::sim::realtime(self.world);
        self.f.pick_up_ticks = 0;
        self.f.state_goal = None;
        self.f.go_to_y = None;
        if let Some(job) = self.world.get_mut::<Restored>(self.e).as_mut().and_then(|r| r.0.delivery_drone.as_mut()) {
            job.state = next;
        }
        ctx::set(self.world, self.e, RESERVED1, next >= state::ASCEND_BEFORE_RETURN);
    }

    fn keep_above_lock(&mut self) {
        let Some(lock) = self.f.minimum_y_lock else { return };
        if (wide(ctx::now(self.world)) - wide(self.f.obstacle_block)) as f32 > self.k.height_lock {
            self.f.minimum_y_lock = None;
        } else if let Some(t) = self.f.target.filter(|t| t.y < lock) {
            self.f.target = Some(with_y(t, lock));
        }
    }
}

/// port: DeliveryDrone.ForceRemove
#[crate::probe::hit]
fn force_remove(world: &mut World, e: Entity) {
    match referred(world, errand(world, e).marketplace_id.0, marketplace::CLASS) {
        Some(m) => marketplace::return_drone(world, m, e),
        None => crate::entity::kill::kill(world, e),
    }
}
