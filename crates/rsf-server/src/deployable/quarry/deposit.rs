//! `ResourceDepositManager` over the server's world: the per-cell deposits (shared by every
//! extractor in a cell, never saved: a restart redraws them from the seed), the map lookups their
//! generation reads, `World.Salt`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_deploy::quarry::{self as q, Deposit, DepositEnv};

use crate::populate::Spawner;
use crate::truth::ItemDefinitions;
use crate::world::WorldInfo;
use crate::world::layers::TerrainLayers;

/// `ResourceDepositManager._deposits`
#[derive(Resource, Default, Debug)]
pub struct ResourceDeposits(pub HashMap<(i32, i32), Deposit>);

/// A quarry's `_linkedDeposit`: its own (static) or its cell's in [`ResourceDeposits`].
#[derive(Debug, Clone, PartialEq)]
pub enum Linked {
    Own(Deposit),
    Cell((i32, i32)),
}

/// The map's layers (none loaded: no biome, no topology) and the item table.
pub struct LayerEnv<'a> {
    pub layers: Option<&'a TerrainLayers>,
    pub item: &'a dyn Fn(&str) -> Option<i32>,
}

impl DepositEnv for LayerEnv<'_> {
    fn procedural(&self) -> bool {
        true
    }

    fn biome(&self, x: f32, z: f32, mask: i32) -> f32 {
        self.layers.map_or(0.0, |l| l.biome.biome(l.normalize(x), l.normalize(z), mask))
    }

    fn topology(&self, x: f32, z: f32, mask: i32) -> bool {
        self.layers.is_some_and(|l| l.topology.topology(l.normalize(x), l.normalize(z)) & mask != 0)
    }

    fn item(&self, shortname: &str) -> Option<i32> {
        (self.item)(shortname)
    }
}

/// `World.Salt` = `World.InitSalt(server.salt)`; vanilla's 0 hashes the machine's device id
/// (not reproducible: ours keeps 654321, InitSalt's fallback).
pub fn salt(world: &World) -> u32 {
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    let salt = vars.and_then(|v| v.get("server.salt")).and_then(|s| s.parse::<i32>().ok()).unwrap_or(1) as u32;
    if salt == 0 { 654_321 } else { salt }
}

/// port: ResourceDepositManager.GetOrCreate — the cell of `pos`, drawn on first use.
#[crate::probe::hit]
pub fn get_or_create(world: &mut World, pos: [f32; 3]) -> (i32, i32) {
    let cell = q::index_from(pos[0], pos[2]);
    if world.get_resource::<ResourceDeposits>().is_some_and(|d| d.0.contains_key(&cell)) {
        return cell;
    }
    let seed = world.get_resource::<WorldInfo>().map_or(0, |w| w.seed);
    let defs = world.resource::<ItemDefinitions>();
    let item = |n: &str| defs.by_name(n).map(|d| d.itemid);
    let env = LayerEnv { layers: world.get_resource::<Spawner>().map(Spawner::layers), item: &item };
    let d = q::create_from_position(&env, pos, seed, salt(world));
    world.get_resource_or_insert_with(ResourceDeposits::default).0.insert(cell, d);
    cell
}

/// The static table for a quarry's `staticType`.
pub fn static_deposit(world: &World, static_type: i32) -> Deposit {
    let defs = world.resource::<ItemDefinitions>();
    q::static_deposit(&|n| defs.by_name(n).map(|d| d.itemid), static_type)
}

/// The deposit `linked` names, out of its home until [`put`] (a tick runs with the world free).
pub fn take(world: &mut World, linked: &mut Linked) -> Option<Deposit> {
    match linked {
        Linked::Own(d) => Some(std::mem::take(d)),
        Linked::Cell(c) => world.get_resource_mut::<ResourceDeposits>()?.0.remove(c),
    }
}

pub fn put(world: &mut World, linked: &mut Linked, d: Deposit) {
    match linked {
        Linked::Own(own) => *own = d,
        Linked::Cell(c) => {
            world.get_resource_or_insert_with(ResourceDeposits::default).0.insert(*c, d);
        }
    }
}
