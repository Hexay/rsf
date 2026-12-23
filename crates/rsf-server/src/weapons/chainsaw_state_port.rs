//! `Chainsaw` flag predicates (Chainsaw.cs:235-250). Breadth pass: unwired.

use bevy_ecs::prelude::*;

use crate::base::flags::{BUSY, ON, RESERVED6, RESERVED7, RESERVED8, has};

/// port: Chainsaw.EngineOn
#[crate::probe::hit]
pub fn engine_on(world: &World, e: Entity) -> bool {
    has(world, e, ON)
}

/// port: Chainsaw.IsAttacking
#[crate::probe::hit]
pub fn is_attacking(world: &World, e: Entity) -> bool {
    has(world, e, BUSY)
}

/// port: Chainsaw.Flags_IsHittingSomething — `HasAnyFlag(Reserved6 | Reserved7 | Reserved8)`.
#[crate::probe::hit]
pub fn flags_is_hitting_something(world: &World, e: Entity) -> bool {
    has(world, e, RESERVED6) || has(world, e, RESERVED7) || has(world, e, RESERVED8)
}
