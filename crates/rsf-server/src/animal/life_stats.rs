//! An animal's part in its attacker's life story and stats: `BaseNPC2.OnAttacked`'s
//! `LifeStoryShotHit` (rsf_ai::animal::base_npc2::on_attacked) and `State_Dead.OnStateEnter`'s
//! `deathStatName` stat and `LifeStoryKill`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::entity::player::Player;

/// Truth gen2.json's `State_Dead.deathStatName` by prefab id (empty names left out).
pub fn death_stats(gen2_json: &str) -> HashMap<u32, String> {
    let Ok(j) = serde_json::from_str::<Value>(gen2_json) else { return HashMap::new() };
    j.get("prefabs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let id = u32::try_from(p.get("prefabID")?.as_u64()?).ok()?;
            let name = p.get("fsm")?.get("dead")?.get("deathStatName")?.as_str()?;
            (!name.is_empty()).then(|| (id, name.to_owned()))
        })
        .collect()
}

/// `info.InitiatorPlayer` that is not an NPC.
fn initiator_player(world: &World, info: &HitInfo) -> Option<Entity> {
    info.initiator.filter(|&a| world.get::<Player>(a).is_some() && !crate::npc::is(world, a))
}

/// `BaseNPC2.OnAttacked` after the base: the initiating player's `LifeStoryShotHit` unless melee.
pub fn on_attacked(world: &mut World, info: &HitInfo) {
    let Some(a) = info.initiator.filter(|&a| world.get::<Player>(a).is_some()) else { return };
    if !info.damage_types.is_melee_type() {
        crate::entity::player_life::life_story_shot_hit(world, a, info.weapon);
    }
}

/// `State_Dead.OnStateEnter`'s stats: the non-NPC initiating player gets `deathStatName` (Steam
/// and Life) and `LifeStoryKill`.
pub fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
    let Some(a) = initiator_player(world, info) else { return };
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id);
    let stat = world.get_resource::<super::brain::Ai>().zip(prefab).and_then(|(ai, p)| ai.death_stats.get(&p).cloned());
    if let Some(stat) = stat {
        crate::entity::life_story::add_life_stat(world, a, &stat, 1);
    }
    crate::entity::player_life::life_story_kill(world, a, e);
}
