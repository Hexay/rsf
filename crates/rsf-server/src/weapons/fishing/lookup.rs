//! `FishLookup`: which fish takes the bait.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::fishing_mut;
use super::position::Body;
use crate::deep_sea::is_inside_deep_sea;
use crate::item_physics::live_water::water_info;
use crate::liquid::water::is_fresh_water;
use crate::rand::{range, range_int};
use crate::truth::ItemDefinitions;
use crate::truth::fishable::{Bait, Fishable, tag};

const GET_FISH: &str = "FishLookup.GetFish";
const LOAD_FISH: &str = "FishLookup.LoadFish";

/// What `GetFish` returns; `fish` is `None` where vanilla takes `FallbackFish`.
/// TODO(exact): `FallbackFish` (fishlookup.asset) is in no truth file yet.
#[derive(Debug)]
pub struct Bite {
    pub fish: Option<i32>,
    pub used_lure: i32,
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

/// port: FishLookup.LoadFish — `lastShuffle` is never set, so every call but the first shuffles.
/// TODO(exact): the bait container's and SurvivalFishTrap's calls, which shuffle the same static.
#[crate::probe::hit]
fn load_fish(world: &mut World) -> Vec<i32> {
    match fishing_mut(world).available.take() {
        Some(mut fish) => {
            if crate::deployable::ctx::now(world) > 5.0 {
                let seed = range_int(world, LOAD_FISH, 0, 10_000);
                crate::combat::drop_container::shuffle(&mut fish, seed.cast_unsigned());
            }
            fish
        }
        None => world.resource::<ItemDefinitions>().iter().filter(|d| d.fishable.is_some()).map(|d| d.itemid).collect(),
    }
}

/// port: FishLookup.GetFish — TODO(exact): the overfished branch (no `OverfishedArea` is ever made).
#[crate::probe::hit]
pub fn get_fish(world: &mut World, pos: Vec3, body: Body, lure: Lure, ignore: Option<i32>) -> Bite {
    let available = load_fish(world);
    let fish = pick(world, &available, pos, body, lure, ignore);
    fishing_mut(world).available = Some(available);
    fish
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
        return Bite { fish: None, used_lure };
    }
    let mut at = usize::try_from(range_int(world, GET_FISH, 0, i32::try_from(n).unwrap_or(i32::MAX))).unwrap_or(0);
    for _ in 0..n {
        at += 1;
        if at >= n {
            at = 0;
        }
        let id = available[at];
        let Some(f) = world.resource::<ItemDefinitions>().get(id).and_then(|d| d.fishable.clone()) else { continue };
        if ignore != Some(id) && bites(&f, level, water, depth) && range(world, GET_FISH, 0.0, 1.0) - level * 3.0 * 0.01 <= f.chance {
            return Bite { fish: Some(id), used_lure };
        }
    }
    tracing::warn!(target: "rsf_server::validate", "FishLookup.GetFish: no fish fits; FallbackFish is not in the truth files");
    Bite { fish: None, used_lure }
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
