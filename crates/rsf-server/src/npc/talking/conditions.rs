//! port: ConversationData.ConversationCondition — the condition types ours' providers reach.
//! TODO the mission, apartment, livestock and food-toll types: their providers are not
//! `provider::ported`, so they read false here.

use bevy_ecs::prelude::*;

use super::provider;
use crate::truth::conversations::Condition;

/// `ConditionType` values.
const HAS_HEALTH: i32 = 1;
const HAS_SCRAP: i32 = 2;
const PROVIDER_BUSY: i32 = 3;
const CONVAR: i32 = 7;
const IS_NPC_IN_DEEP_SEA: i32 = 12;
const VEHICLE_PAD_REPAIRED: i32 = 26;

/// `GetNPCConvar`'s names (`NPC_ConVars`); any other string is false.
const NPC_CONVARS: [&str; 8] = [
    "vendor_minicopter_enabled",
    "vendor_attack_heli_enabled",
    "vendor_scrap_heli_enabled",
    "vendor_hab_enabled",
    "vendor_rowboat_enabled",
    "vendor_rhib_enabled",
    "vendor_sub_solo_enabled",
    "vendor_sub_duo_enabled",
];

/// port: ConversationData.ConversationCondition.Passes — the type's test, then `inverse`.
#[crate::probe::port(ent = None, player = player, vector = skip("the provider arg isn't recorded"))]
pub fn passes(world: &mut World, player: Entity, npc: Entity, c: &Condition) -> bool {
    let flag = match c.kind {
        HAS_SCRAP => i64::from(scrap(world, player)) >= i64::from(c.amount),
        HAS_HEALTH => crate::combat::state::health(world, player) >= c.amount as f32,
        PROVIDER_BUSY => provider::provider_busy(world, npc),
        CONVAR => npc_convar(world, &c.string),
        IS_NPC_IN_DEEP_SEA => crate::deep_sea::instance(world).is_some() && crate::deep_sea::is_entity_inside_deep_sea(world, npc),
        VEHICLE_PAD_REPAIRED => provider::is_pad_usable(world, npc),
        _ => false,
    };
    flag != c.inverse
}

/// port: ConversationData.ResponseNode.PassesConditions
#[crate::probe::hit]
pub fn passes_all(world: &mut World, player: Entity, npc: Entity, conditions: &[Condition]) -> bool {
    conditions.iter().all(|c| passes(world, player, npc, c))
}

/// port: ConversationData.ResponseNode.GetFailedSpeechNode — the first failing condition's.
#[crate::probe::hit]
pub fn failed_speech_node(world: &mut World, player: Entity, npc: Entity, conditions: &[Condition]) -> String {
    conditions.iter().find(|c| !passes(world, player, npc, c)).map_or_else(String::new, |c| c.failed.clone())
}

/// `GetAmount(ItemManager.FindItemDefinition("scrap").itemid)`.
pub fn scrap(world: &World, player: Entity) -> i32 {
    scrap_itemid(world).map_or(0, |id| crate::building::pay::get_amount(world, player, id))
}

pub fn scrap_itemid(world: &World) -> Option<i32> {
    world.resource::<crate::truth::ItemDefinitions>().by_name("scrap").map(|d| d.itemid)
}

/// port: ConversationData.ConversationCondition.GetNPCConvar
#[crate::probe::hit]
fn npc_convar(world: &World, name: &str) -> bool {
    NPC_CONVARS.contains(&name)
        && world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get(&format!("npc.{name}"))).is_some_and(crate::conn::convars::to_bool)
}
