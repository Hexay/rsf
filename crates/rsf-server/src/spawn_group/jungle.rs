//! `SpawnGroup.PostSpawnProcess`: a jungle HumanNPC's second loadout, `SpawnHandler.JungleLoadouts`.

use bevy_ecs::prelude::*;

use super::{group_port::post_spawn_wants_jungle_loadout, loadout};
use crate::math::Vec3;
use crate::populate::Spawner;
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

/// `EnvironmentType.TrainTunnels | UnderwaterLab | Submarine`
const INDOORS: u32 = 0x20 | 0x40 | 0x80;

/// `PostSpawnProcess` of `e` spawned at the point at `at`, after its `Spawn()` and before a subclass's own half.
pub fn post_spawn_process(world: &mut World, e: Entity, at: Vec3) {
    if !wants(world, e, at) {
        return;
    }
    let sets = loadouts(world);
    if !sets.is_empty() {
        super::npc::equip_loadout(world, e, &sets);
    }
}

/// The net ids the kit whose first item holds `tool` takes, from that item's own on: `tool` has the second.
pub fn kit_ids(world: &World, tool: u32) -> Option<u64> {
    let defs = world.resource::<ItemDefinitions>();
    let holds = |l: &loadout::Loadout| {
        let first = l.items[crate::item::moves::BELT].first().and_then(|i| defs.by_name(&i.shortname));
        first.is_some_and(|d| d.held_entity == Some(tool) && d.container.is_none())
    };
    loadouts(world).iter().find(|l| holds(l)).and_then(|l| loadout::given_ids(defs, l))
}

fn wants(world: &World, e: Entity, at: Vec3) -> bool {
    let human = crate::deployable::ctx::is(world, e, "HumanNPC");
    let Some(s) = world.get_resource::<Spawner>().filter(|_| human) else { return false };
    let l = s.layers();
    let (x, z) = (l.normalize(at.x), l.normalize(at.z));
    let indoors = crate::world::env_volumes::check(world, at.into(), INDOORS, 0.01);
    let off_limits = l.topology.topology(x, z) & 128 != 0;
    post_spawn_wants_jungle_loadout(human, l.biome.max_type(x, z, -1), indoors, off_limits, s.handler.settings.jungle_loadouts.len())
}

fn loadouts(world: &World) -> Vec<loadout::Loadout> {
    let Some(s) = world.get_resource::<Spawner>() else { return Vec::new() };
    let (objects, pool) = (&world.resource::<Prefabs>().scriptables, world.resource::<StringPool>());
    let found = s.handler.settings.jungle_loadouts.iter().filter_map(|name| {
        let o = objects.get(name);
        if o.is_none() {
            tracing::error!("scriptables.json: no {name}");
        }
        Some(loadout::from_scriptable(o?, pool))
    });
    found.collect()
}
