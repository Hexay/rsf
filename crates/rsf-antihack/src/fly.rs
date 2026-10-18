//! Flyhack: a ground probe under each path step; airborne steps accumulate climb and horizontal
//! travel against the jump height (AntiHack.AreFlying / TestAreFlying, AntiHack.cs:1446-1675).

use rsf_physics::game::GamePhysics;
use rsf_physics::layers::layer;
use rsf_physics::{ColliderRef, QueryFilter, Vec3, Volume};

use crate::config::Config;
use crate::env::{Env, MoveContext, PlayerBelow, model_flags};
use crate::path::magnitude_2d;
use crate::state::AntiHackState;

/// The ground probe's mask (AntiHack.cs:1523).
pub const FLYHACK_MASK: i32 = 1_503_895_809;

/// One step's ground probe: the overlap (AntiHack.cs:1504-1628) then DetermineInAirJob.
fn in_air(
    cfg: &Config,
    game: &GamePhysics,
    env: &dyn Env,
    ctx: &MoveContext,
    check: Vec3,
    on_player: &mut bool,
) -> bool {
    let probe = Volume::Capsule {
        a: check + Vec3::UP * (0.5 - cfg.flyhack_extrusion),
        b: check + Vec3::UP * 1.3,
        radius: 0.5 - cfg.flyhack_margin,
    };
    let mut hits = Vec::new();
    game.world
        .overlap(&probe, &QueryFilter::mask(FLYHACK_MASK), &mut hits);
    let mut air = true;
    for c in hits {
        *on_player = false;
        let described = match c {
            ColliderRef::Terrain => None,
            _ => game.world.describe(c),
        };
        match described {
            Some((l, owner)) if l == layer::PLAYER_SERVER => match env.player_below(owner) {
                PlayerBelow::Itself | PlayerBelow::Unsupported | PlayerBelow::Sleeping => {}
                PlayerBelow::Standing => {
                    *on_player = true;
                    air = false;
                }
            },
            _ => air = false,
        }
        if !air {
            break;
        }
    }
    // port: AntiHackJobs.DetermineInAirJob.Execute (DetermineInAirJob.cs:33)
    if cfg.flyhack_protection >= 2 {
        let water = check - Vec3::UP * cfg.flyhack_extrusion;
        if ctx.on_ladder || env.water_valid(game.world, water) || env.in_elevator(check) {
            air = false;
        }
        air
    } else {
        !ctx.on_ladder && !ctx.swimming && ctx.model_flags & model_flags::ON_GROUND == 0
    }
}

impl AntiHackState {
    /// Whether this finalize's path flies. Updates the in-air state and last grounded position
    /// as vanilla does on every validated finalize.
    pub fn fly_check(
        &mut self,
        cfg: &Config,
        game: &GamePhysics,
        env: &dyn Env,
        ctx: &MoveContext,
        now: f32,
    ) -> bool {
        // port: AntiHackJobs.ProcessFlyhackPauseTimeJob.Execute (ProcessFlyhackPauseTimeJob.cs:19)
        self.fly.pause_time = (self.fly.pause_time - self.dt).max(0.0);
        if cfg.flyhack_protection <= 0 || self.path.count() == 0 {
            return false;
        }
        // port: AntiHackJobs.GatherFlyingBatchesJob.Execute (GatherFlyingBatchesJob.cs:38)
        let steps = if cfg.flyhack_protection >= 3 {
            self.path
                .curve(cfg.flyhack_maxsteps, cfg.flyhack_stepsize.max(0.1))
        } else {
            vec![(self.path.start(), self.path.end())]
        };
        let mut on_player = self.fly.is_on_player;
        let air: Vec<bool> = steps
            .iter()
            .map(|&(a, b)| in_air(cfg, game, env, ctx, (a + b) * 0.5, &mut on_player))
            .collect();
        self.fly.is_on_player = on_player;
        let f = &mut self.fly;
        let was_in_air = f.is_in_air;
        // port: AntiHackJobs.CacheInAirStateJob.Execute (CacheInAirStateJob.cs:22)
        for (&(a, _), &air) in steps.iter().zip(&air) {
            if !f.is_in_air {
                f.last_grounded_position = a;
            }
            f.is_in_air = air;
        }
        // port: AntiHackJobs.TestAreFlyingJob.Execute (TestAreFlyingJob.cs:43)
        let paused = f.pause_time > 0.0;
        let vertical = if paused {
            cfg.flyhack_forgiveness_vertical_inertia
        } else {
            cfg.flyhack_forgiveness_vertical
        };
        let horizontal = if paused {
            cfg.flyhack_forgiveness_horizontal_inertia
        } else {
            cfg.flyhack_forgiveness_horizontal
        };
        let mut flying = false;
        for (&(a, b), &air) in steps.iter().zip(&air) {
            if flying {
                continue;
            }
            if air {
                let v = b - a;
                let (up, flat) = (v.y.abs(), magnitude_2d(v));
                let mut moved = false;
                if v.y >= 0.0 {
                    f.vertical_distance += v.y;
                    moved = true;
                }
                if up < flat {
                    f.horizontal_distance += flat;
                    moved = true;
                }
                if moved
                    && (f.vertical_distance > crate::JUMP_HEIGHT + vertical
                        || f.horizontal_distance > 5.0 + horizontal)
                {
                    flying = true;
                }
            } else {
                if was_in_air {
                    f.last_in_air_time = now;
                }
                f.horizontal_distance = 0.0;
                f.vertical_distance = 0.0;
            }
        }
        flying
    }
}
