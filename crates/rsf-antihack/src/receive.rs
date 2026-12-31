//! port: BasePlayer.UpdatePositionFromTick (BasePlayer.cs:15601): the per-tick distance gate in
//! front of the tick path.

use rsf_physics::Vec3;

use crate::config::Config;
use crate::ignore::Subject;
use crate::path::distance;
use crate::state::AntiHackState;

/// The position-relevant part of a `PlayerTick` and the player's state when it arrives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TickInput {
    pub position: Vec3,
    pub eye_pos: Vec3,
    /// `tick.parentID == parentEntity.uid`.
    pub parent_matches: bool,
    /// Mounted, or wounded and restrained: position comes from the mount.
    pub mounted: bool,
    /// `BasePlayer.wasStalled`.
    pub stalled: bool,
    pub has_parent: bool,
    /// The frame that reads this tick was added to `dt` already (a replay handles one frame's packets in several steps).
    pub frame_added: bool,
    /// What `AntiHack.ShouldIgnore` reads, with the last finalized `modelState`.
    pub who: Subject,
}

impl TickInput {
    pub fn at(position: Vec3) -> TickInput {
        TickInput {
            position,
            eye_pos: position + Vec3::UP * crate::EYE_HEIGHT,
            parent_matches: true,
            mounted: false,
            stalled: false,
            has_parent: false,
            frame_added: false,
            who: Subject::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Receipt {
    /// Appended to the tick path; validated at the next finalize.
    Added,
    /// Dropped without a reply (wrong parent, mounted, stalled within 0.5 m).
    Dropped,
    /// Dropped and `ForcePositionToParentOffset(force_to)` sent back.
    Rejected {
        force_to: Vec3,
        too_far: bool,
    },
    Kick(&'static str),
}

impl AntiHackState {
    /// One received tick. The caller skips sleeping, dead, spectating and loading players
    /// (BasePlayer.OnReceiveTick :15296-15344) and broadcasts nothing here.
    pub fn receive_tick(&mut self, cfg: &Config, tick: &TickInput, now: f32) -> Receipt {
        self.pending = true;
        if !tick.position.is_finite() || !tick.eye_pos.is_finite() {
            return Receipt::Kick("Kicked: Invalid Position");
        }
        if !tick.parent_matches {
            return Receipt::Dropped;
        }
        let pause = &mut self.player.tick_distance_pausetime;
        *pause = (*pause - if tick.frame_added { self.dt_before_frame } else { self.dt }).max(0.0);
        if tick.mounted {
            return Receipt::Dropped;
        }
        let end = self.path.end();
        if tick.stalled {
            let d = distance(tick.position, end);
            if d > 0.01 {
                self.reset_timer(now);
            }
            return if d > 0.5 {
                Receipt::Rejected {
                    force_to: end,
                    too_far: false,
                }
            } else {
                Receipt::Dropped
            };
        }
        if !self.should_ignore(cfg, &tick.who, now) {
            let d = distance(tick.position, end);
            let base = cfg.tick_max_distance;
            let falling =
                if cfg.flyhack_protection <= 0 || self.fly.is_in_air || self.recently_in_air(now) {
                    cfg.tick_max_distance_falling
                } else {
                    base
                };
            let parented = if tick.has_parent {
                cfg.tick_max_distance_parented
            } else {
                base
            };
            let forgiven = if self.player.tick_distance_pausetime > 0.0 {
                cfg.tick_distance_forgiveness
            } else {
                base
            };
            if d > base.max(falling).max(parented).max(forgiven) {
                self.reset_timer(now);
                return Receipt::Rejected {
                    force_to: end,
                    too_far: true,
                };
            }
        }
        self.path.add(tick.position);
        Receipt::Added
    }
}
