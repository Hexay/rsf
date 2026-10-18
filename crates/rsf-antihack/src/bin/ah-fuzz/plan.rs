//! Seeded movement scenarios: legal walking/sprinting/jumping over our physics' ground, and the
//! cheats AntiHack exists for (overspeed, flying, hovering, teleport hops, walls, digging).

use rsf_antihack::env::model_flags::{DUCKED, ON_GROUND, SPRINTING};
use rsf_physics::layers::{layer, mask};
use rsf_physics::{PhysicsWorld, QueryFilter, Vec3, v3};

use crate::session::{Input, TICK};

/// xorshift64* (acacia's fuzz.rs): no dependency, stable streams per seed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn f(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * ((self.next() >> 40) as f32 / (1u64 << 24) as f32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Walk,
    Sprint,
    Duck,
    Jump,
    Overspeed,
    FlyUp,
    Hover,
    Hop,
    Wall,
    Dig,
    Fall,
    Idle,
    /// Backing out slowly after repeated corrections (drains the speedhack carry-over, leaves rocks).
    Creep,
}

const WEIGHTS: &[(Kind, f32)] = &[
    (Kind::Walk, 22.0),
    (Kind::Sprint, 18.0),
    (Kind::Duck, 6.0),
    (Kind::Jump, 10.0),
    (Kind::Overspeed, 12.0),
    (Kind::FlyUp, 8.0),
    (Kind::Hover, 6.0),
    (Kind::Hop, 6.0),
    (Kind::Wall, 7.0),
    (Kind::Dig, 3.0),
    (Kind::Idle, 2.0),
];

struct Leg {
    kind: Kind,
    ticks: u32,
    yaw: f32,
    speed: f32,
    vy: f32,
    flags: i32,
    base_y: f32,
    target: Option<Vec3>,
}

pub struct Planner<'w> {
    rng: Rng,
    world: &'w PhysicsWorld,
    leg: Option<Leg>,
    legs: u32,
    /// Consecutive ticks answered with a ForcePosition.
    pub stuck: u32,
}

const DT: f32 = TICK.as_micros() as f32 / 1e6;

impl<'w> Planner<'w> {
    pub fn new(seed: u64, world: &'w PhysicsWorld) -> Planner<'w> {
        Planner {
            rng: Rng::new(seed),
            world,
            leg: None,
            legs: 0,
            stuck: 0,
        }
    }

    /// Walkable surface under `p` (rocks and buildings included), searched from 1 m above.
    fn ground(world: &PhysicsWorld, x: f32, z: f32, y: f32) -> f32 {
        let f = QueryFilter::mask(mask::SERVER_PLAYER_GROUNDED);
        world
            .raycast(v3(x, y + 1.0, z), -Vec3::UP, 80.0, &f)
            .map_or_else(|| world.terrain_height(x, z), |h| h.point.y)
    }

    /// Mostly random, but inland when the ocean is near.
    fn heading(&mut self, pos: Vec3) -> f32 {
        let yaw = self.rng.f(0.0, 360.0);
        let r = yaw.to_radians();
        let ahead = pos + v3(r.sin(), 0.0, r.cos()) * 15.0;
        if self.world.terrain_height(ahead.x, ahead.z) > 3.0 {
            return yaw;
        }
        (-pos.x).atan2(-pos.z).to_degrees() + self.rng.f(-50.0, 50.0)
    }

    fn wall_target(&self, pos: Vec3) -> Option<Vec3> {
        let solid = |l| l == layer::WORLD || l == layer::DEFAULT || l == layer::CONSTRUCTION;
        self.world
            .statics()
            .iter()
            .filter(|c| solid(c.layer))
            .map(|c| c.geom.aabb())
            .filter(|b| b.extent().x.min(b.extent().z) > 1.0 && b.extent().y > 1.0)
            .map(|b| b.center())
            .filter(|c| (c.y - self.world.terrain_height(c.x, c.z)).abs() < 6.0)
            .map(|c| ((c - pos).length(), c))
            .filter(|(d, _)| *d < 80.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| c)
    }

    fn pick(&mut self, pos: Vec3, airborne: bool) -> Leg {
        let total: f32 = WEIGHTS.iter().map(|w| w.1).sum();
        let mut roll = self.rng.f(0.0, total);
        let mut kind = Kind::Walk;
        for &(k, w) in WEIGHTS {
            if roll < w {
                kind = k;
                break;
            }
            roll -= w;
        }
        if airborne {
            kind = Kind::Fall;
        }
        let mut leg = Leg {
            kind,
            ticks: (self.rng.f(0.4, 3.0) / DT) as u32,
            yaw: self.heading(pos),
            speed: 2.6,
            vy: 0.0,
            flags: ON_GROUND,
            base_y: pos.y,
            target: None,
        };
        match kind {
            Kind::Sprint => (leg.speed, leg.flags) = (self.rng.f(4.5, 5.4), ON_GROUND | SPRINTING),
            Kind::Duck => (leg.speed, leg.flags) = (self.rng.f(1.0, 1.65), ON_GROUND | DUCKED),
            Kind::Overspeed => {
                leg.speed = self.rng.f(5.6, 14.0);
                leg.flags |= if self.rng.f(0.0, 1.0) < 0.5 {
                    SPRINTING
                } else {
                    0
                };
            }
            Kind::Jump => {
                (leg.vy, leg.speed, leg.ticks) = (self.rng.f(3.0, 9.0), self.rng.f(0.0, 5.0), 200)
            }
            Kind::FlyUp => (leg.vy, leg.speed) = (self.rng.f(0.8, 5.0), self.rng.f(0.0, 2.0)),
            Kind::Hover => (leg.vy, leg.speed) = (6.0, self.rng.f(2.0, 7.0)),
            Kind::Hop => leg.speed = self.rng.f(1.2, 8.0),
            Kind::Wall => {
                leg.target = self.wall_target(pos);
                if let Some(t) = leg.target {
                    leg.yaw = (t.x - pos.x).atan2(t.z - pos.z).to_degrees();
                    leg.speed = self.rng.f(2.0, 5.0);
                    leg.ticks = (((t - pos).length() + 3.0) / leg.speed / DT) as u32;
                }
            }
            Kind::Dig => (leg.vy, leg.ticks) = (self.rng.f(1.0, 4.0), (1.4 / DT) as u32),
            Kind::Fall => leg.ticks = 400,
            _ => {}
        }
        leg
    }

    /// The next tick from `pos`. `Some(label)` when a new scenario starts.
    pub fn next(&mut self, pos: Vec3) -> (Input, Option<String>) {
        let mut label = None;
        let world = self.world;
        let ground_here = Self::ground(world, pos.x, pos.z, pos.y);
        let stuck = self.stuck >= 12 && self.leg.as_ref().is_some_and(|l| l.kind != Kind::Creep);
        let done = stuck || self.leg.as_ref().is_none_or(|l| l.ticks == 0);
        if done {
            let mut leg = self.pick(pos, pos.y - ground_here > 0.6);
            if stuck {
                self.stuck = 0;
                let back = self.leg.as_ref().map_or(0.0, |l| l.yaw + 180.0);
                (leg.kind, leg.yaw, leg.speed, leg.flags) = (Kind::Creep, back, 0.6, ON_GROUND);
                leg.ticks = (2.0 / DT) as u32;
            }
            self.legs += 1;
            label = Some(format!("s{} {:?}", self.legs, leg.kind).to_lowercase());
            self.leg = Some(leg);
        }
        let Some(leg) = self.leg.as_mut() else {
            unreachable!("leg picked above")
        };
        leg.ticks = leg.ticks.saturating_sub(1);
        let r = leg.yaw.to_radians();
        let fwd = v3(r.sin(), 0.0, r.cos());
        let mut p = pos + fwd * (leg.speed * DT);
        let (mut flags, mut ducking) = (leg.flags, 0.0);
        let kind = leg.kind;
        match kind {
            Kind::Walk | Kind::Sprint | Kind::Duck | Kind::Overspeed | Kind::Creep => {
                p.y = Self::ground(world, p.x, p.z, pos.y);
                if kind == Kind::Duck {
                    ducking = 1.0;
                }
            }
            Kind::Jump | Kind::Fall => {
                leg.vy -= 9.81 * DT;
                p.y = pos.y + leg.vy * DT;
                flags = 0;
                let g = Self::ground(world, p.x, p.z, pos.y);
                if p.y <= g {
                    p.y = g;
                    leg.ticks = 0;
                }
            }
            Kind::FlyUp => {
                p.y = pos.y + leg.vy * DT;
                flags = 0;
            }
            Kind::Hover => {
                let rise = (leg.base_y + 2.5 - pos.y).clamp(0.0, leg.vy * DT);
                p.y = pos.y + rise;
                flags = 0;
            }
            Kind::Hop => {
                if leg.speed > 0.0 {
                    p = pos + fwd * leg.speed;
                    leg.speed = 0.0;
                }
                p.y = Self::ground(world, p.x, p.z, pos.y);
            }
            Kind::Wall => p.y = world.terrain_height(p.x, p.z),
            Kind::Dig => {
                let half = (0.7 / DT) as u32;
                let dy = if leg.ticks > half { -leg.vy } else { leg.vy } * DT;
                p.y = (pos.y + dy).min(world.terrain_height(p.x, p.z) + 0.05);
            }
            Kind::Idle => p = pos,
        }
        let input = Input {
            pos: p,
            yaw: leg.yaw,
            flags,
            ducking,
            buttons: 0,
        };
        (input, label)
    }
}
