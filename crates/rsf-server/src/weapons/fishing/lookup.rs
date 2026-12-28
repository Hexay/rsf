//! `FishLookup`: which fish takes the bait.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::position::Body;
use super::{fishing_mut, overfished};
use crate::deep_sea::is_inside_deep_sea;
use crate::gather::pins::SpawnPins;
use crate::item_physics::live_water::water_info;
use crate::liquid::water::is_fresh_water;
use crate::rand::{range_as, range_int_as};
use crate::truth::ItemDefinitions;
use crate::truth::fishable::{Bait, Fishable, tag};

/// The recorded call these draws are in (tools/tap RandTap.cs); the other two name them in the census.
pub const CAST: &str = "BaseFishingRod.Server_RequestCast";
const GET_FISH: &str = "FishLookup.GetFish";
const LOAD_FISH: &str = "FishLookup.LoadFish";

/// What `GetFish` returns; `fish` is `None` where vanilla takes `FallbackFish`.
/// TODO(exact): `FallbackFish` (fishlookup.asset) is in no truth file yet.
#[derive(Debug)]
pub struct Bite {
    pub fish: Option<i32>,
    pub used_lure: i32,
    pub overfished: bool,
}

/// The bait in the rod.
#[derive(Debug, Clone, Copy)]
pub struct Lure {
    pub uid: u64,
    pub itemid: i32,
    pub amount: i32,
}

pub fn bait(world: &World, itemid: i32) -> Option<Bait> {
    world.resource::<ItemDefinitions>().get(itemid)?.compostable
}

/// `AvailableFish`'s itemids in array order; empty before the first `LoadFish`.
pub fn fish_order(world: &World) -> &[i32] {
    world.resource::<crate::entity::NetIndex>().1.fishing.available.as_deref().unwrap_or_default()
}

/// port: FishLookup.LoadFish —`lastShuffle` is never set, so every call but the first shuffles.
/// `call`: the recorded call its draw is in. TODO(exact): SurvivalFishTrap's calls, which shuffle the same static.
#[crate::probe::hit]
fn load_fish(world: &mut World, call: &str) {
    // the order of a window still to open has the shuffles of what ours creates now
    if world.get_resource::<SpawnPins>().is_some_and(|p| !p.clocks.fish_order.is_empty()) {
        return;
    }
    let fish = match fishing_mut(world).available.take() {
        Some(mut fish) => {
            if crate::deployable::ctx::now(world) > 5.0 {
                let seed = range_int_as(world, call, LOAD_FISH, 0, 10_000);
                crate::combat::drop_container::shuffle(&mut fish, seed.cast_unsigned());
            }
            fish
        }
        None => world.resource::<ItemDefinitions>().iter().filter(|d| d.fishable.is_some()).map(|d| d.itemid).collect(),
    };
    tracing::debug!(target: "rsf_server::validate", "LoadFish in {call} at {}: {fish:?}", crate::deployable::ctx::now(world));
    fishing_mut(world).available = Some(fish);
}

/// At the window's opening (`populate::pinned::start_clock`): the order vanilla held then, which no save has.
pub fn seed_order(world: &mut World) {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return };
    let order = std::mem::take(&mut pins.clocks.fish_order);
    if !order.is_empty() {
        fishing_mut(world).available = Some(order);
    }
}

/// port: ItemModBaitContainer.SetAllowedItems — its `LoadFish`; the container takes `BaitItems` in `item::contents`.
#[crate::probe::hit]
pub fn set_allowed_items(world: &mut World) {
    load_fish(world, "ItemModBaitContainer.SetAllowedItems");
}

/// port: FishLookup.GetFish — TODO(exact): `FallbackFish` ([`Bite`]), a water collider's `FishingType`
/// (`position::Body`), the fish trap's `overrideDepth`.
#[crate::probe::hit]
pub fn get_fish(world: &mut World, pos: Vec3, body: Body, lure: Lure, ignore: Option<i32>) -> Bite {
    load_fish(world, CAST);
    if !overfished::disabled(world) && overfished::is_overfished(world, pos) {
        return junk(world);
    }
    let available = fish_order(world).to_vec();
    pick(world, &available, pos, body, lure, ignore)
}

/// Any of `JunkItems` (in item order; only `AvailableFish` is shuffled), whatever the bait.
fn junk(world: &mut World) -> Bite {
    let is_junk = |f: &Fishable| f.is_junk && f.can_be_fished;
    let items = world.resource::<ItemDefinitions>().iter();
    let all: Vec<i32> = items.filter(|d| d.fishable.as_deref().is_some_and(is_junk)).map(|d| d.itemid).collect();
    let n = i32::try_from(all.len()).unwrap_or(i32::MAX);
    let fish = if n == 0 { None } else { usize::try_from(range_int_as(world, CAST, GET_FISH, 0, n)).ok().and_then(|i| all.get(i).copied()) };
    Bite { fish, used_lure: 1, overfished: true }
}

fn pick(world: &mut World, available: &[i32], pos: Vec3, body: Body, lure: Lure, ignore: Option<i32>) -> Bite {
    let mut used_lure = 1;
    let mut level = 0.0;
    if let Some(b) = bait(world, lure.itemid) {
        level = b.bait_value;
        if b.max_bait_stack > 0 {
            used_lure = lure.amount.min(b.max_bait_stack);
            level *= used_lure as f32;
        }
    }
    let mut water = body.fishing_type();
    if is_inside_deep_sea(pos) {
        water = water & !tag::OCEAN | tag::DEEP_SEA;
    }
    if is_fresh_water(world, pos) {
        water |= tag::RIVER;
    }
    let depth = if pos.y < -10.0 { 10.0 } else { water_info(world, pos, true, false).overall_depth };
    let n = available.len();
    if n == 0 {
        return Bite { fish: None, used_lure, overfished: false };
    }
    let mut at = usize::try_from(range_int_as(world, CAST, GET_FISH, 0, i32::try_from(n).unwrap_or(i32::MAX))).unwrap_or(0);
    for _ in 0..n {
        at += 1;
        if at >= n {
            at = 0;
        }
        let id = available[at];
        let Some(f) = world.resource::<ItemDefinitions>().get(id).and_then(|d| d.fishable.clone()) else { continue };
        if ignore != Some(id) && bites(&f, level, water, depth) && range_as(world, CAST, GET_FISH, 0.0, 1.0) - level * 3.0 * 0.01 <= f.chance {
            return Bite { fish: Some(id), used_lure, overfished: false };
        }
    }
    tracing::warn!(target: "rsf_server::validate", "FishLookup.GetFish: no fish fits; FallbackFish is not in the truth files");
    Bite { fish: None, used_lure, overfished: false }
}

/// `GetFish`'s filters before its draw.
fn bites(f: &Fishable, level: f32, water: i32, depth: f32) -> bool {
    let required = f.required_tag();
    f.can_be_fished
        && f.minimum_bait_level <= level
        && !(f.maximum_bait_level > 0.0 && level > f.maximum_bait_level)
        && (required == -1 || required & water != 0)
        && (water & tag::OCEAN == 0
            || !(f.minimum_water_depth > 0.0 && depth < f.minimum_water_depth)
                && !(f.maximum_water_depth > 0.0 && depth > f.maximum_water_depth))
}
