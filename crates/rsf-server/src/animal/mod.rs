//! Animals (`Rust.Ai.Gen2.BaseNPC2`: bears, boars, squirrels, crabs …): combat entities that take
//! damage through the generic `BaseCombatEntity` path (`combat::hurt`, their `baseProtection`),
//! die into their corpse (`State_Dead`, `corpse`) and are gathered from it. A replay's animals
//! follow the recording (`puppet`, `rsf.pins` `animals`); with `+rsf.ai` the others run ours'
//! brain (`brain`, docs/server/AI.md § Server), else they stand where they were saved or placed.
//! See docs/server/ANIMALS.md.

pub mod bite;
pub mod brain;
pub mod chicken;
pub mod corpse;
pub mod death_clip;
pub mod life_stats;
pub mod lootable_corpse;
pub mod pins;
pub mod puppet;
pub mod shadow;
pub mod shark;
pub mod swim_tick;
pub mod swimming;

use bevy_ecs::prelude::*;

use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// Whether the prefab is an animal (`BaseNPC2`).
pub fn is_animal(world: &World, prefab: u32) -> bool {
    world.resource::<Prefabs>().is_animal(prefab)
}

/// The net ids of the players whose position is within `radius` of `centre`.
/// TODO(exact): vanilla's order is BaseEntity.Query's grid order; ours is by id.
pub(crate) fn players_in_sphere(w: &World, centre: rsf_ai::math::V3, radius: f32) -> Vec<u64> {
    use crate::entity::{NetIndex, Transform, player::Player};
    let Some(ix) = w.get_resource::<NetIndex>() else { return Vec::new() };
    let mut out: Vec<u64> = ix
        .0
        .iter()
        .filter(|(_, e)| w.get::<Player>(**e).is_some())
        .filter_map(|(id, e)| w.get::<Transform>(*e).map(|t| (id.0, [t.position.x, t.position.y, t.position.z])))
        .filter(|(_, p)| rsf_ai::math::distance(*p, centre) <= radius)
        .map(|(id, _)| id)
        .collect();
    out.sort_unstable();
    out
}

pub fn is(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).is_some_and(|n| is_animal(world, n.prefab_id))
}

/// port: Rust.Ai.Gen2.BaseNPC2.get_displayName — its `PrefabInformation.title.english`, else "NPC".
#[crate::probe::hit]
pub fn display_name(world: &World, prefab: u32) -> String {
    let attrs = &world.resource::<Prefabs>().attributes;
    let title = attrs.find_first(prefab, "PrefabInformation").and_then(|a| a.fields["title"].as_str());
    title.unwrap_or("NPC").to_owned()
}

/// port: BaseCombatEntity.OnDied for a `BaseNPC2` — its `FSMComponent.OnDied` keeps it alive for
/// `State_Dead.OnStateEnter`: the death clip, then the corpse when its type has one, else `Kill`.
/// A brained or live livestock animal dies through its FSM, the others in `death_clip`. The
/// attacker's stats first (`life_stats`); no achievements. `info` `None`: livestock's old age.
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    if let Some(info) = info {
        life_stats::on_died(world, e, info);
        if world.get::<brain::Brain>(e).is_some() {
            return brain::on_died(world, e, info);
        }
    }
    if !brain::livestock::death::on_died(world, e, info) {
        death_clip::on_died(world, e, info);
    }
}

/// port: Rust.Ai.Gen2.CritterAnimal.AutoSaveSyncVars — always written: an unnamed critter's
/// `AnimalName` is `NetWrite.String(null)`, a 0 length (a loaded one keeps its record's bytes).
/// Frog overrides it to write nothing.
#[crate::probe::hit]
pub fn critter_save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if !crate::deployable::ctx::is(world, e, "CritterAnimal") || crate::deployable::ctx::is(world, e, "Frog") {
        return;
    }
    if let Some(b) = msg.base_entity.as_deref_mut().filter(|b| b.sync_vars.is_none()) {
        b.sync_vars = Some(vec![0; 4]);
    }
}
