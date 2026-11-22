//! `Chainsaw` flag predicates and the NPC start (Chainsaw.cs:235-270). Breadth pass: unwired.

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

/// What `ServerNPCStart` does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcStart {
    /// `DoReload(default)` then `SetEngineStatus(true, SendNetworkUpdate_Flags)`.
    ReloadAndStart,
    Nothing,
}

/// port: Chainsaw.ServerNPCStart — only with the engine off and an NPC owner.
#[crate::probe::hit]
pub fn server_npc_start(world: &World, e: Entity, owner_is_npc: Option<bool>) -> NpcStart {
    if !has(world, e, ON) && owner_is_npc == Some(true) {
        NpcStart::ReloadAndStart
    } else {
        NpcStart::Nothing
    }
}
