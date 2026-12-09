//! Speedhack: horizontal distance per finalize against a speed budget, with a clamped
//! carry-over accumulator (AntiHack.AreSpeeding, AntiHack.cs:1310, and its jobs).

use rsf_cast::MonoClamp;
use rsf_physics::{PhysicsWorld, Vec3, v3};

use crate::config::Config;
use crate::env::{MoveContext, model_flags};
use crate::path::{magnitude, magnitude_2d};
use crate::state::AntiHackState;

/// `Mathf.Lerp`: `t` clamped to 0..1.
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.mono_clamp(0.0, 1.0)
}

/// `BasePlayerJobs.RDC`: running, ducking, crawling blend factors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rdc {
    pub running: f32,
    pub ducking: f32,
    pub crawling: f32,
}

/// port: AntiHackJobs.CalculateRDCsJob.Execute (CalculateRDCsJob.cs:23); below protection 2
/// vanilla assumes a sprinting, standing player (AntiHack.cs:1366).
pub fn rdc(cfg: &Config, ctx: &MoveContext) -> Rdc {
    if cfg.speedhack_protection < 2 {
        return Rdc {
            running: 1.0,
            ducking: 0.0,
            crawling: 0.0,
        };
    }
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    Rdc {
        running: flag(ctx.model_flags & model_flags::SPRINTING != 0),
        ducking: flag(crate::is_ducked(ctx.ducking) || ctx.swimming),
        crawling: flag(ctx.crawling),
    }
}

/// port: AntiHackJobs.CalcSpeedHackSpeedJob.Execute (CalcSpeedHackSpeedJob.cs:24): m/s allowed.
pub fn max_speed(cfg: &Config, ctx: &MoveContext, r: Rdc) -> f32 {
    let base = 1.0 - ctx.clothing_move_speed_reduction;
    let water = base + ctx.clothing_water_speed_bonus;
    let mods = ctx.modifiers_movement_multiplier;
    let weapon = ctx.weapon_move_speed_scale;
    let walk_run = lerp(2.8, 5.5, r.running);
    if ctx.swimming {
        return if r.crawling > 0.0 {
            lerp(2.8, 0.72, r.crawling) * mods * water
        } else {
            lerp(walk_run, 1.7, r.ducking) * water * weapon * mods
        };
    }
    if ctx.water_factor < cfg.speedhack_water_threshold {
        if r.crawling > 0.0 {
            return lerp(2.8, 0.72, r.crawling) * base * mods;
        }
        let v = lerp(walk_run, 1.7, r.ducking) * base * weapon * mods;
        return lerp(v, 0.0, ctx.drag.max(ctx.clothing_move_speed_reduction));
    }
    let (a, b) = if r.crawling > 0.0 {
        let c = lerp(2.8, 0.72, r.crawling) * mods;
        (c * water, c * base)
    } else {
        let ducked = lerp(walk_run, 1.7, r.ducking) * weapon * mods;
        (
            lerp(walk_run, 1.7, 1.0) * water * weapon * mods,
            lerp(
                ducked * base,
                0.0,
                ctx.drag.max(ctx.clothing_move_speed_reduction),
            ),
        )
    };
    a.max(b)
}

/// The slope allowance as written; off, as vanilla runs it. `HYP_SLOPE_ALLOWANCE` turns it on.
fn slope_allowance() -> bool {
    #[cfg(feature = "oracle")]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| crate::oracle::hyp("SLOPE_ALLOWANCE"))
    }
    #[cfg(not(feature = "oracle"))]
    {
        false
    }
}

fn xz(v: Vec3) -> Vec3 {
    v3(v.x, 0.0, v.z)
}

impl AntiHackState {
    /// Whether this finalize's path is too fast. Advances the speed state as vanilla does even
    /// when the check is off (ProgressSpeedingStatesJob).
    pub fn speed_check(&mut self, cfg: &Config, world: &PhysicsWorld, ctx: &MoveContext) -> bool {
        let dt = self.dt;
        let s = &mut self.speed;
        s.pause_time = (s.pause_time - dt).max(0.0);
        s.extra_speed_time = (s.extra_speed_time - dt).max(0.0);
        if cfg.speedhack_protection == 0 {
            return false;
        }
        let (start, end) = (self.path.start(), self.path.end());
        let speed = max_speed(cfg, ctx, rdc(cfg, ctx));
        // port: AntiHackJobs.CalcDistAndBudgetJob.Execute (CalcDistAndBudgetJob.cs:33)
        let v = end - start;
        let mut dist = if ctx.swimming && cfg.speedhack_protection >= 3 {
            magnitude(v)
        } else {
            magnitude_2d(v)
        };
        let budget = speed * dt;
        // Vanilla schedules this job over `AsDeferredJobArray().AsReadOnly()` (AntiHack.cs:1422),
        // which captures the list's length (0) at schedule time: the downhill allowance never
        // applies. Oracle: every such finalize's distance moves by exactly `dist - budget`.
        if slope_allowance() && !ctx.swimming && dist > budget {
            // port: AntiHackJobs.AdjustDistBasedOnNormalsJob.Execute (AdjustDistBasedOnNormalsJob.cs:27)
            let n = world.terrain_normal(start.x, start.z);
            let slope = xz(n).dot(xz(v)).max(0.0) * cfg.speedhack_slopespeed * dt;
            dist = (dist - slope).max(0.0);
        }
        // port: AntiHackJobs.TestAreSpeedingJob.Execute (TestAreSpeedingJob.cs:29)
        let forgiveness = if s.pause_time > 0.0 {
            cfg.speedhack_forgiveness_inertia
        } else {
            cfg.speedhack_forgiveness
        }
        .max(0.1);
        let cap = forgiveness + cfg.speedhack_forgiveness.max(0.1);
        s.distance = s.distance.mono_clamp(-cap, cap);
        let extra = if s.extra_speed_time > 0.0 {
            s.extra_speed * dt
        } else {
            0.0
        };
        s.distance = (s.distance - budget - extra).mono_clamp(-cap, cap);
        if s.distance > forgiveness {
            return true;
        }
        s.distance = (s.distance + dist).mono_clamp(-cap, cap);
        s.distance > forgiveness
    }
}
