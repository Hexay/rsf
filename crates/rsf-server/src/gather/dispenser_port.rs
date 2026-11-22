//! `ResourceDispenser` members over `gather::dispenser::Dispenser` (ResourceDispenser.cs:100-128,
//! 228-231, 476-484). Breadth pass: unwired.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;

use super::dispenser::Dispenser;
use crate::combat::hit::HitInfo;
use crate::truth::components::GatherType;

/// port: ResourceDispenser.CountAllItems — `startingItemCounts` = the summed start amounts.
#[crate::probe::hit]
pub fn count_all_items(d: &mut Dispenser) {
    let mut num = 0.0f32;
    for c in &d.contained {
        num += c.start;
    }
    d.starting_item_counts = num;
}

/// `ResourceDispenser.cachedResourceItemTypes`: gather type → item ids.
pub type ResourceItemTypes = HashMap<GatherType, HashSet<i32>>;

/// port: ResourceDispenser.CacheResourceTypeItems — built once: wood for trees; stones, sulfur,
/// metal and hq metal ore for ores (`find` = `ItemManager.FindItemDefinition(name).itemid`).
#[crate::probe::hit]
pub fn cache_resource_type_items(cache: &mut Option<ResourceItemTypes>, find: impl Fn(&str) -> i32) {
    if cache.is_some() {
        return;
    }
    let mut m = ResourceItemTypes::new();
    m.insert(GatherType::Tree, HashSet::from([find("wood")]));
    m.insert(
        GatherType::Ore,
        HashSet::from([find("stones"), find("sulfur.ore"), find("metal.ore"), find("hq.metal.ore")]),
    );
    *cache = Some(m);
}

/// port: ResourceDispenser.OnResourceDispenserAttacked — `DoGather(info)`.
#[crate::probe::hit]
pub fn on_resource_dispenser_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    super::resource::do_gather(world, e, info);
}

/// port: ResourceDispenser.Start — `Initialize` (ours builds the dispenser whole: `Dispenser::new`).
#[crate::probe::hit]
pub fn start(d: &mut Dispenser) {
    count_all_items(d);
}
