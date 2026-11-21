//! One player's finalize: AntiHack.ValidateMoves (AntiHack.cs:743) — noclip, then speed, then
//! fly, then tick overflow — and what BasePlayer.ServerFinalizePlayers does with the verdict.

use rsf_physics::game::GamePhysics;
use rsf_physics::{QueryFilter, Vec3};

use crate::config::Config;
use crate::env::{Env, MoveContext};
use crate::noclip::test_no_clipping;
use crate::path::distance;
use crate::state::{AntiHackState, AntiHackType, PositionChange, Violation};

/// The flyhack rewind's standing-room mask (AntiHack.cs:904).
const REWIND_CLEARANCE_MASK: i32 = 1_537_286_401;

/// `Vector3 ==`: approximate, squared distance under 1e-10 — a 1-ulp tick is `Same` (oracle).
fn unity_eq(a: Vec3, b: Vec3) -> bool {
    (a - b).length_squared() < 9.999_999_4e-11
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForceRpc {
    /// `ForcePositionTo(pos)`.
    PositionTo,
    /// `ForcePositionToParentOffset(pos, parentId)`.
    PositionToParentOffset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Force {
    pub rpc: ForceRpc,
    pub pos: Vec3,
}

/// What one finalize decided.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub change: PositionChange,
    /// The server-side position afterwards (`transform.position`).
    pub position: Vec3,
    /// RPCs to send the owner, in order.
    pub forces: Vec<Force>,
    pub violations: Vec<Violation>,
    /// `Ticks`: too many ticks buffered (logged, no violation).
    pub tick_overflow: bool,
}

/// The convenience summary of an `Outcome` plus `enforce`.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Accept,
    Correct(Vec3),
    Kick(String),
}

impl Outcome {
    /// The position the client ends up at: the last force sent, if any.
    pub fn verdict(&self) -> Verdict {
        match self.forces.last() {
            Some(f) => Verdict::Correct(f.pos),
            None => Verdict::Accept,
        }
    }
}

impl AntiHackState {
    /// Validates and clears the pending tick path. `position` is the server's position for the
    /// player at the start of this frame (`PlayerLocalPos`).
    pub fn finalize(
        &mut self,
        cfg: &Config,
        game: &GamePhysics,
        env: &dyn Env,
        ctx: &MoveContext,
        position: Vec3,
        now: f32,
    ) -> Outcome {
        let mut out = Outcome {
            change: PositionChange::Same,
            position,
            forces: Vec::new(),
            violations: Vec::new(),
            tick_overflow: false,
        };
        // port: BasePlayerJobs.GatherPosToValidateJob.Execute (GatherPosToValidateJob.cs:23)
        if !unity_eq(self.path.start(), self.path.end()) {
            self.validate_moves(cfg, game, env, ctx, now, &mut out);
        }
        // port: BasePlayer.GatherPlayersPosChanged (BasePlayer.cs:15863)
        if out.change == PositionChange::Valid {
            out.position = self.path.end();
            self.fade_violations(cfg, now);
        }
        // port: BasePlayer.ServerFinalizePlayers (BasePlayer.cs:15964). `PlayerLocalPos` is only
        // re-cached when some player moved validly, so one rejected player is forced back to — and
        // its path restarted at — the frame-start position even after a flyhack rewind.
        let restart = if out.change == PositionChange::Valid {
            out.position
        } else {
            position
        };
        if out.change == PositionChange::Invalid && cfg.forceposition {
            out.forces.push(Force {
                rpc: ForceRpc::PositionToParentOffset,
                pos: restart,
            });
        }
        self.path.reset(restart);
        self.dt = 0.0;
        self.pending = false;
        out
    }

    fn validate_moves(
        &mut self,
        cfg: &Config,
        game: &GamePhysics,
        env: &dyn Env,
        ctx: &MoveContext,
        now: f32,
        out: &mut Outcome,
    ) {
        if self.should_ignore(cfg, &ctx.who, now) {
            out.change = PositionChange::Valid;
            return;
        }
        let len = self.path.length();
        let late = self.dt > cfg.maxdeltatime;
        // A rejected-by-check player leaves the pipeline; with `*_reject` off it stays `Same`.
        if let Some(c) = self.noclip_check(cfg, game, env, ctx) {
            if late {
                out.change = PositionChange::Invalid;
                return;
            }
            let v = self.add_violation(env, AntiHackType::NoClip, cfg.noclip_penalty * len, Some(c), now);
            out.violations.extend(v);
            if cfg.noclip_reject {
                out.change = PositionChange::Invalid;
            }
            return;
        }
        if self.speed_check(cfg, game.world, ctx) {
            if late {
                out.change = PositionChange::Invalid;
                return;
            }
            let v = self.add_violation(env, AntiHackType::SpeedHack, cfg.speedhack_penalty * len, None, now);
            out.violations.extend(v);
            if cfg.speedhack_reject {
                out.change = PositionChange::Invalid;
            }
            return;
        }
        if self.fly_check(cfg, game, env, ctx, now) {
            if late {
                out.change = PositionChange::Invalid;
                return;
            }
            let v = self.add_violation(env, AntiHackType::FlyHack, cfg.flyhack_penalty * len, None, now);
            out.violations.extend(v);
            if !cfg.flyhack_reject {
                return;
            }
            out.change = PositionChange::Invalid;
            if !self.flyhack_rewind(cfg, game, env, ctx, out) {
                return;
            }
        }
        // port: AntiHack.ValidateMoves "TickOverflowValidation" (AntiHack.cs:919)
        if self.dt < cfg.tick_buffer_server_lag_threshold
            && cfg.tick_buffer_preventions
            && ctx.raw_tick_count as f32
                >= cfg.tick_buffer_reject_threshold * cfg.tickrate_cl as f32
        {
            out.tick_overflow = true;
            out.change = PositionChange::Invalid;
            return;
        }
        out.change = PositionChange::Valid;
    }

    /// The flyhack rejection's rewind (AntiHack.cs:893-910). Returns `true` when vanilla puts the
    /// player back on the valid list instead (no grounded position yet).
    fn flyhack_rewind(
        &mut self,
        cfg: &Config,
        game: &GamePhysics,
        env: &dyn Env,
        ctx: &MoveContext,
        out: &mut Outcome,
    ) -> bool {
        let grounded = self.fly.last_grounded_position;
        if unity_eq(grounded, Vec3::ZERO) && ctx.connected {
            return true;
        }
        if distance(grounded, out.position) > 10.0 {
            return false;
        }
        let blocked = test_no_clipping(cfg, game, env, out.position, grounded).is_some();
        let r = crate::PLAYER_RADIUS;
        let (a, b) = (
            grounded + Vec3::UP * r,
            grounded + Vec3::UP * (ctx.height() - r),
        );
        let filter = QueryFilter::mask(REWIND_CLEARANCE_MASK);
        if !blocked && !game.world.check_capsule(a, b, r, &filter) {
            out.position = grounded;
            out.forces.push(Force {
                rpc: ForceRpc::PositionTo,
                pos: grounded,
            });
            self.player.violation_level = 0.0;
        }
        false
    }

    /// port: AntiHack.FadeViolations (AntiHack.cs:1701), with this finalize's `TickDeltaTime`.
    fn fade_violations(&mut self, cfg: &Config, now: f32) {
        let p = &mut self.player;
        if now - p.last_violation_time > cfg.relaxationpause {
            p.violation_level = (p.violation_level - cfg.relaxationrate * self.dt).max(0.0);
        }
    }

    /// port: AntiHack.EnforceViolations (AntiHack.cs:1710): the kick, run every server
    /// frame for every player (BasePlayer.ServerEnforceViolations :10983).
    pub fn enforce(&self, cfg: &Config) -> Option<Enforcement> {
        let p = &self.player;
        (cfg.enforcementlevel > 0 && p.violation_level > cfg.maxviolation).then_some(Enforcement {
            kind: p.last_violation_type,
            level: p.violation_level,
        })
    }
}

/// An `EnforceViolations` kick: the last violation's type and the level over the limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enforcement {
    pub kind: AntiHackType,
    pub level: f32,
}

impl Enforcement {
    /// The kick reason (the level is Mono's G7 `$"{float}"`).
    pub fn reason(&self) -> String {
        format!("{:?} Violation Level {}", self.kind, rsf_vectors::cs_format::single(self.level))
    }

    /// The `antihack.debuglevel >= 1` LogToConsole message.
    pub fn message(&self) -> String {
        format!("Enforcing (violation of {})", rsf_vectors::cs_format::single(self.level))
    }
}
