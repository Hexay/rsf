//! Port of vanilla's movement AntiHack (tick distance, noclip, speed, fly, inside-terrain, the
//! violation level and its kick) over `rsf-physics`, as pure logic the server calls per tick and
//! per server frame. See docs/antihack/ANTIHACK.md.
//!
//! Per player: [`AntiHackState::receive_tick`] for each tick, [`AntiHackState::advance`] every
//! server frame, [`AntiHackState::finalize`] on frames with pending ticks, then
//! [`AntiHackState::terrain_check`] on the player's slice and [`AntiHackState::enforce`].

pub mod config;
pub mod dismount;
pub mod env;
mod fly;
mod ignore;
pub mod noclip;
pub mod path;
mod receive;
pub mod speed;
pub mod state;
pub mod terrain;
mod validate;

#[cfg(feature = "oracle")]
pub mod oracle;

pub use config::Config;
pub use env::{Env, MoveContext, OceanOnly, PlayerBelow};
pub use fly::FLYHACK_MASK;
pub use ignore::Subject;
pub use receive::{Receipt, TickInput};
pub use state::{AntiHackState, AntiHackType, PositionChange, Violation};
pub use terrain::{InsideTerrain, TerrainVerdict, terrain_due};
pub use validate::{Enforcement, Force, ForceRpc, Outcome, Verdict};

/// `BasePlayer.GetRadius()` (BasePlayer.cs:17138).
pub const PLAYER_RADIUS: f32 = 0.5;
/// `BasePlayer.GetJumpHeight()` (BasePlayer.cs:17143).
pub const JUMP_HEIGHT: f32 = 1.5;
/// `PlayerEyes.EyeOffset.y`.
pub const EYE_HEIGHT: f32 = 1.5;

/// port: BasePlayer.GetHeight(bool) (BasePlayer.cs:17124).
pub fn player_height(ducked: bool) -> f32 {
    if ducked { 1.1 } else { 1.8 }
}

/// port: BasePlayer.IsDucked(float) (BasePlayer.cs:17588).
pub fn is_ducked(ducking: f32) -> bool {
    ducking > 0.5
}

#[cfg(test)]
mod tests;
