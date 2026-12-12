//! The BasicAnimalFsm states' bodies (`State_*`): their own logic and draws, with the engine
//! behind [`AnimalEnv`]. Fields are the prefab's serialized values plus the state's runtime vars.

use super::chase::MoveToTarget;
use super::env::{AnimalEnv, Gait, MontageId, WaterAvoidance};
use crate::agent::DestParams;
use super::eqs::{sample_navigable, sort_by_score_desc};
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::montage::Clip;

/// `State_AnimalMontageLoop` (`State_AnimalIdle`: a random clip of `clips`; `State_AnimalSleep`: its one).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MontageLoop {
    pub min: f32,
    pub max: f32,
    pub speed: f32,
    pub fallback: f32,
    pub clips: Vec<Clip>,
    /// Idle picks with `Animations.GetRandom()`; Sleep plays its `Animation`.
    pub random: bool,
    pub remaining: f32,
    pub remaining_fallback: f32,
    pub anim: Option<MontageId>,
}

/// `State_Roam`.
#[derive(Debug, Clone, PartialEq)]
pub struct Roam {
    pub distance: [f32; 2],
    pub home_radius: f32,
    pub min_speed: Gait,
    pub max_speed: Gait,
    pub use_min_for_min_speed: bool,
    pub water: WaterAvoidance,
    pub spawn: Option<V3>,
}

impl Default for Roam {
    fn default() -> Self {
        Self {
            distance: [10.0, 20.0],
            home_radius: 50.0,
            min_speed: 0,
            max_speed: 4,
            use_min_for_min_speed: false,
            water: WaterAvoidance::None,
            spawn: None,
        }
    }
}

/// `State_AnimalBite`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bite {
    /// Its `State_AnimalChase` base, with the bite's own fields.
    pub chase: MoveToTarget,
    pub clip: Option<Clip>,
    pub speed: f32,
    pub fallback: f32,
    pub damage_at: f32,
    /// `ai.defaultInterpolationDelay`.
    pub interp: f32,
    pub remaining_fallback: f32,
    pub anim: Option<MontageId>,
}

pub(crate) const GET_RANDOM: &str = "ArrayEx.GetRandom";
/// The re-pick's call, when the capture's RandTap recorded it (else its draw stays unpinned).
const REPICK: &str = "State_AnimalMontageLoop.OnStateUpdate";

fn stop(env: &mut impl AnimalEnv, anim: &mut Option<MontageId>, interrupt: bool) {
    if let Some(a) = anim.take() {
        env.stop_montage(a, interrupt);
    }
}

impl MontageLoop {
    /// port: Rust.Ai.Gen2.State_AnimalIdle.GetAnimation
    /// port: Rust.Ai.Gen2.State_AnimalSleep.GetAnimation
    pub(crate) fn animation(&self, env: &mut impl AnimalEnv, site: &'static str) -> Option<Clip> {
        if !self.random {
            return self.clips.first().cloned();
        }
        if self.clips.is_empty() {
            return None;
        }
        let i = env.draw_int(site, 0, self.clips.len() as i32);
        self.clips.get(i as usize).cloned()
    }

    /// port: Rust.Ai.Gen2.State_AnimalMontage.PlayMontage
    pub(crate) fn play(&mut self, env: &mut impl AnimalEnv, clip: Option<Clip>) {
        stop(env, &mut self.anim, false);
        match clip {
            Some(c) => {
                self.anim = Some(env.play_montage(&c, self.speed, true));
                self.remaining_fallback = 0.0;
            }
            None => self.remaining_fallback = self.fallback,
        }
    }

    /// port: Rust.Ai.Gen2.State_AnimalMontageLoop.OnStateEnter
    pub fn enter(&mut self, env: &mut impl AnimalEnv) -> Status {
        self.remaining = env.draw_range("State_AnimalMontageLoop.OnStateEnter", self.min, self.max);
        let clip = self.animation(env, GET_RANDOM);
        self.play(env, clip);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_AnimalMontageLoop.OnStateUpdate
    pub fn update(&mut self, env: &mut impl AnimalEnv, dt: f32) -> Status {
        self.remaining -= dt;
        if self.remaining <= 0.0 {
            return Status::SUCCESS;
        }
        if self.anim.is_some_and(|a| !env.montage_playing(a)) {
            let site = if env.recorded(REPICK) { REPICK } else { GET_RANDOM };
            let clip = self.animation(env, site);
            self.play(env, clip);
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_AnimalMontage.OnStateExit
    pub fn exit(&mut self, env: &mut impl AnimalEnv) {
        stop(env, &mut self.anim, true);
    }
}

impl Roam {
    /// port: Rust.Ai.Gen2.State_Roam.OnStateEnter
    pub fn enter(&mut self, env: &mut impl AnimalEnv) -> Status {
        env.roam_reset();
        if self.spawn.is_none() {
            self.spawn = Some(env.position());
        }
        if !self.try_set_destination(env) {
            return Status::FAILURE;
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_Roam.TrySetRoamDestination
    fn try_set_destination(&mut self, env: &mut impl AnimalEnv) -> bool {
        let next = env.nav_position();
        let dist = env.draw_range("State_Roam.TrySetRoamDestination", self.distance[0], self.distance[1]);
        let (points, connected) = sample_navigable(env, next, dist, dist, 8);
        let home = self.spawn.unwrap_or_else(|| env.position());
        let away = math::distance(home, env.position()) > self.home_radius;
        let to_home = math::normalized(math::sub(home, next));
        let mut scored: Vec<(V3, f32)> = Vec::with_capacity(points.len());
        for p in points {
            let mut s = 0.0f32;
            if away {
                s += math::remap_clamped(math::dot(to_home, math::normalize_xz(math::sub(p, next))), -1.0, 1.0, 0.0, 1.0);
                if env.favored_terrain(p) {
                    s += 0.25;
                }
            } else {
                s += env.draw_value("State_Roam.TrySetRoamDestination");
                if env.favored_terrain(p) {
                    s += 10.0;
                }
            }
            if self.water != WaterAvoidance::None && env.water_depth(p) > 0.01 {
                match self.water {
                    WaterAvoidance::Prefer => s += 0.5,
                    WaterAvoidance::Avoid => s -= 1.0,
                    _ => continue,
                }
            }
            scored.push((p, s));
        }
        sort_by_score_desc(&mut scored);
        for (p, _) in scored {
            let dest = if connected {
                p
            } else {
                match env.sample_position(p, 10.0) {
                    Some(h) => h,
                    None => continue,
                }
            };
            if (env.can_swim() || !env.in_water(dest)) && env.set_destination(dest, true, DestParams::default()) {
                let from = if self.use_min_for_min_speed { self.distance[0] } else { 0.0 };
                env.set_speed_ratio(math::inverse_lerp(from, self.distance[1], dist), self.min_speed, self.max_speed);
                return true;
            }
        }
        false
    }

    /// port: Rust.Ai.Gen2.State_Roam.OnStateUpdate
    pub fn update(&mut self, env: &mut impl AnimalEnv) -> Status {
        if !env.has_path() { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.State_Roam.OnStateExit
    pub fn exit(&mut self, env: &mut impl AnimalEnv) {
        env.reset_path();
    }
}

impl Bite {
    /// port: Rust.Ai.Gen2.State_AnimalBite.OnStateEnter
    pub fn enter(&mut self, env: &mut impl AnimalEnv) -> Status {
        if env.find_target().is_none() {
            return Status::FAILURE;
        }
        env.invoke_bite(self.damage_delay());
        self.play_montage(env);
        self.chase.enter(env)
    }

    /// port: Rust.Ai.Gen2.State_AnimalBite.PlayMontage
    fn play_montage(&mut self, env: &mut impl AnimalEnv) {
        match self.clip.clone() {
            Some(c) => {
                self.anim = Some(env.play_montage(&c, self.speed, false));
                self.remaining_fallback = 0.0;
            }
            None => {
                self.anim = None;
                self.remaining_fallback = self.fallback;
            }
        }
    }

    /// port: Rust.Ai.Gen2.State_AnimalBite.ScheduleDamage
    /// The `DoDamage` delay; None = at once.
    pub fn damage_delay(&self) -> Option<f32> {
        let c = self.clip.as_ref().filter(|_| self.damage_at > 0.0)?;
        let w = f64::from;
        let len = (w(c.length) / w(if self.speed > 0.0 { self.speed } else { 1.0 })) as f32;
        let a = (w(len) * w(self.damage_at) + w(self.interp)) as f32;
        Some(a.min(0f32.max(len - 0.25)))
    }

    /// port: Rust.Ai.Gen2.State_AnimalBite.OnStateUpdate
    pub fn update(&mut self, env: &mut impl AnimalEnv, dt: f32) -> Status {
        if self.chase.update(env, dt) == Status::FAILURE {
            return Status::FAILURE;
        }
        if let Some(a) = self.anim {
            return if env.montage_playing(a) { Status::NONE } else { Status::SUCCESS };
        }
        self.remaining_fallback -= dt;
        if self.remaining_fallback > 0.0 { Status::NONE } else { Status::SUCCESS }
    }

    /// port: Rust.Ai.Gen2.State_AnimalBite.OnStateExit
    pub fn exit(&mut self, env: &mut impl AnimalEnv) {
        env.cancel_bite();
        stop(env, &mut self.anim, true);
        self.chase.exit(env);
    }
}
