//! A saved portal dungeon after a restart: its grid, its cells' groups and its navmesh from the saved seed.

use bevy_ecs::prelude::*;

use super::SpawnGroups;
use super::dungeon_cells::DungeonCells;
use super::dungeon_fresh::{def_of, do_generation, is};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;

/// A loaded dungeon's `baseseed` (what `ProceduralDynamicDungeon.Load` takes), from its restored
/// record (`Save` networks it, so it is not disk-only).
pub fn saved_seed(world: &World, e: Entity) -> Option<u32> {
    world.get::<crate::entity::saved::Restored>(e)?.0.procedural_dungeon.as_ref().map(|d| d.seed)
}

/// port: ProceduralDynamicDungeon.PostServerLoad → DoGeneration from each loaded dungeon's saved
/// seed (`dungeon_cells` keeps truth's cells for one without). Runs once the spawn groups load,
/// so its cells' groups awake into them.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    for (e, pos) in loaded(world) {
        let Some(seed) = saved_seed(world, e) else { continue };
        let Some(def) = def_of(world, e) else { continue };
        do_generation(world, e, pos, &def, seed);
        let cells = world.get::<DungeonCells>(e).map_or(0, |c| c.0.len());
        tracing::debug!(target: "rsf_server::spawn_group", "dungeon at {pos:?}: {cells} cells from saved seed {seed}");
    }
}

/// The world's dungeons: those this map's dump lists in its order, then the others by net id.
fn loaded(world: &mut World) -> Vec<(Entity, Vec3)> {
    let dumped: Vec<Vec3> = world.resource::<SpawnGroups>().dungeons.iter().map(|d| d.position).collect();
    let mut out: Vec<(Entity, Vec3)> = dumped.into_iter().filter_map(|p| Some((super::entity_at(world, p)?.0, p))).collect();
    let mut all = world.query::<(&Networkable, Entity, &Transform)>();
    let mut others: Vec<_> = all.iter(world).map(|(n, e, t)| (n.id.0, e, t.position)).collect();
    others.retain(|o| is(world, o.1, "ProceduralDynamicDungeon") && out.iter().all(|d| d.0 != o.1));
    others.sort_unstable_by_key(|o| o.0);
    out.extend(others.into_iter().map(|o| (o.1, o.2)));
    out
}

/// The dungeon `e`'s `gridResolution`.
pub fn resolution(world: &World, e: Entity) -> Option<i32> {
    def_of(world, e).map(|d| d.resolution)
}

/// The dungeon `e`'s `gridSpacing`.
pub fn spacing(world: &World, e: Entity) -> Option<f32> {
    def_of(world, e).map(|d| d.spacing)
}
