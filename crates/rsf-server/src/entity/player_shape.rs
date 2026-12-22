//! `BasePlayer.playerCollider`'s sizes (`PreInitShared`'s `CapsuleColliderInfo`s).

use bevy_ecs::prelude::*;
use rsf_antihack::PLAYER_RADIUS;
use rsf_antihack::env::model_flags;

/// The size `playerCollider`'s last `RefreshColliderSize` set. Kept across moves; dropped with the
/// collider (`DisablePlayerCollider`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerShape {
    Standing,
    Ducked,
    Crawling,
    LyingDown,
}

impl PlayerShape {
    /// port: BasePlayer.RefreshColliderSize's choice — mounted: standing (TODO: a seat's
    /// `customPlayerCollider`); incapacitated or asleep: lying down; crawling; ducked or swimming.
    /// A forced refresh evaluates `IsSwimming()` now; ConnectedPlayersUpdate's passes the cached one
    /// (`of_cached`).
    #[crate::probe::hit]
    pub fn of(world: &World, e: Entity) -> Self {
        Self::pick(world, e, super::standing::is_swimming)
    }

    /// [`of`](Self::of) with `swimmingState`.
    pub fn of_cached(world: &World, e: Entity) -> Self {
        Self::pick(world, e, super::antihack_speed::swimming_state)
    }

    fn pick(world: &World, e: Entity, swimming: fn(&World, Entity) -> bool) -> Self {
        use super::player::{Player, flags};
        use crate::combat::wounded::{INCAPACITATED, WOUNDED};
        let (flags, model) = world.get::<Player>(e).map_or((0, 0), |p| (p.flags, p.model_state.flags));
        if world.get::<crate::vehicle::Mounted>(e).is_some() {
            Self::Standing
        } else if flags & (INCAPACITATED | flags::SLEEPING) != 0 {
            Self::LyingDown
        } else if flags & WOUNDED != 0 {
            Self::Crawling
        } else if model & model_flags::DUCKED != 0 || swimming(world, e) {
            Self::Ducked
        } else {
            Self::Standing
        }
    }

    /// The size the collider has: the last refresh's, `of_cached` before the first.
    pub fn current(world: &World, e: Entity) -> Self {
        world.get::<Self>(e).copied().unwrap_or_else(|| Self::of_cached(world, e))
    }

    /// `hasUprightCollider`, for an unmounted player.
    pub fn upright(self) -> bool {
        matches!(self, Self::Standing | Self::Ducked)
    }

    /// `playerCollider.height`.
    pub fn height(self) -> f32 {
        match self {
            Self::Standing => 1.8,
            Self::Ducked => 1.5,
            Self::Crawling => PLAYER_RADIUS,
            Self::LyingDown => 0.0,
        }
    }

    /// `playerCollider.radius`.
    pub fn radius(self) -> f32 {
        if self == Self::LyingDown { PLAYER_RADIUS - 0.1 } else { PLAYER_RADIUS }
    }

    /// `playerCollider.center.y`.
    pub fn center(self) -> f32 {
        match self {
            Self::Standing | Self::Ducked => self.height() * 0.5,
            Self::Crawling | Self::LyingDown => self.radius(),
        }
    }

    /// The capsule's lower and upper sphere centres: one shorter than 2r is a sphere at its centre.
    pub fn spheres(self) -> (f32, f32) {
        match self {
            Self::Standing | Self::Ducked => (self.radius(), self.height() - self.radius()),
            Self::Crawling | Self::LyingDown => (self.radius(), self.radius()),
        }
    }
}
