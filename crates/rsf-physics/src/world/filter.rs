//! `QueryFilter`: what a query sees.

use crate::layers::{self, Layer};
use crate::shape::Owner;

/// Which colliders a query sees: a Unity layer mask, optionally one owner to skip
/// (`GamePhysics.Verify`'s `ignoreEntity`), and whether trigger colliders count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryFilter {
    pub mask: i32,
    pub ignore_owner: Option<Owner>,
    /// `QueryTriggerInteraction.Collide`, or `UseGlobal` (the install's `queriesHitTriggers` is
    /// true: PHYSICS.md § Triggers). Off by default: each query opts in where vanilla's does.
    pub hit_triggers: bool,
}

impl QueryFilter {
    pub const fn mask(mask: i32) -> QueryFilter {
        QueryFilter {
            mask,
            ignore_owner: None,
            hit_triggers: false,
        }
    }

    pub const fn with_triggers(self) -> QueryFilter {
        QueryFilter {
            hit_triggers: true,
            ..self
        }
    }

    pub const fn ignoring(self, owner: Owner) -> QueryFilter {
        QueryFilter {
            ignore_owner: Some(owner),
            ..self
        }
    }

    pub(super) fn accepts(&self, layer: Layer, owner: Owner) -> bool {
        layers::in_mask(self.mask, layer) && !(owner != 0 && self.ignore_owner == Some(owner))
    }

    pub(super) fn sees_terrain(&self) -> bool {
        layers::in_mask(self.mask, layers::layer::TERRAIN)
    }
}

impl Default for QueryFilter {
    fn default() -> Self {
        QueryFilter::mask(layers::DEFAULT_RAYCAST)
    }
}
