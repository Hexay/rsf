//! Animals (`Rust.Ai.Gen2.BaseNPC2`: bears, boars, squirrels, crabs …): combat entities that take
//! damage through the generic `BaseCombatEntity` path (`combat::hurt`, their `baseProtection`),
//! die into their corpse (`State_Dead`, `corpse`) and are gathered from it. No AI: a replay's
//! animals follow the recording (`puppet`, `rsf.pins` `animals`); otherwise they stand where
//! they were saved or placed. See docs/server/ANIMALS.md.

pub mod bite;
pub mod chicken;
pub mod corpse;
pub mod pins;
pub mod puppet;

use bevy_ecs::prelude::*;

use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// Whether the prefab is an animal (`BaseNPC2`).
pub fn is_animal(world: &World, prefab: u32) -> bool {
    world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("BaseNPC2"))
}

pub fn is(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).is_some_and(|n| is_animal(world, n.prefab_id))
}

/// port: BaseCombatEntity.OnDied for a `BaseNPC2` — its `FSMComponent.OnDied` keeps it alive for
/// `State_Dead.OnStateEnter`: the corpse when its type has one, else `Kill`. The death clip
/// (`PlayDeathAnim`, whose length lives in the prefab's FSM, not in the truth dump) is skipped:
/// the corpse drops at once, as for a state without one. No achievements, stats or life story.
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity, _info: &HitInfo) {
    if !corpse::start_ragdoll(world, e) {
        crate::entity::kill::kill(world, e);
    }
}
