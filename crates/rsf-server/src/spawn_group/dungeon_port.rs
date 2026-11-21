//! `ProceduralDynamicDungeon`'s grid accessors, save, exit portal and teardown helpers
//! (ProceduralDynamicDungeon.cs:50-70, 145-260, 419-470). Breadth pass: unwired; the live grid is
//! `dungeon_grid::generate`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::spawn::{SpawnRng, XorshiftRng};

/// A dungeon's `grid`, `gridResolution`, `seed`/`baseseed`, `mapOffset` and `exitPortal`.
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct Dungeon {
    pub grid: Vec<bool>,
    pub grid_resolution: i32,
    pub seed: u32,
    pub baseseed: u32,
    pub map_offset: rsf_physics::Vec3,
    pub exit_portal: Option<u64>,
}

/// port: ProceduralDynamicDungeon.GetGridIndex
#[crate::probe::hit]
pub fn get_grid_index(d: &Dungeon, x: i32, y: i32) -> i32 {
    y * d.grid_resolution + x
}

/// port: ProceduralDynamicDungeon.GetGridState
#[crate::probe::hit]
pub fn get_grid_state(d: &Dungeon, x: i32, y: i32) -> bool {
    let i = get_grid_index(d, x, y);
    if i >= d.grid.len() as i32 || !(0..d.grid_resolution).contains(&x) || !(0..d.grid_resolution).contains(&y) {
        return false;
    }
    d.grid[i as usize]
}

fn set(d: &mut Dungeon, x: i32, y: i32, on: bool) {
    // TODO(exact): vanilla throws IndexOutOfRange on a negative or past-end index; ours skips it.
    if let Some(c) = usize::try_from(get_grid_index(d, x, y)).ok().and_then(|i| d.grid.get_mut(i)) {
        *c = on;
    }
}

/// port: ProceduralDynamicDungeon.SetEntrance — four `SeedRandom.Range(ref seed, 0, 1)` draws
/// (never 1).
#[crate::probe::hit]
pub fn set_entrance(d: &mut Dungeon, x: i32, y: i32) {
    let mut rng = XorshiftRng(d.seed);
    for (dx, dy, on) in [(0, 0, true), (0, 1, true), (-1, 0, false), (1, 0, false), (0, 2, true)] {
        set(d, x + dx, y + dy, on);
    }
    for (dx, dy) in [(1, 2), (2, 2)] {
        let on = rng.range_i(0, 1) == 1;
        set(d, x + dx, y + dy, on);
    }
    set(d, x, y + 3, true);
    set(d, x, y + 4, true);
    for (dx, dy) in [(-1, 4), (-2, 4)] {
        let on = rng.range_i(0, 1) == 1;
        set(d, x + dx, y + dy, on);
    }
    d.seed = rng.0;
}

/// port: ProceduralDynamicDungeon.Save — `proceduralDungeon{seed: baseseed, exitPortalID, mapOffset}`.
#[crate::probe::hit]
pub fn save(d: &Dungeon, msg: &mut ProtoEntity) {
    let p = msg.procedural_dungeon.get_or_insert_with(Default::default);
    p.seed = d.baseseed;
    p.exit_portal_id = rsf_proto::generated::global::NetworkableId(d.exit_portal.unwrap_or(0));
    p.map_offset = rsf_proto::generated::unityengine::Vector3 { x: d.map_offset.x, y: d.map_offset.y, z: d.map_offset.z };
}

/// port: ProceduralDynamicDungeon.GetExitPortal() — `exitPortal.Get(serverside: true)`.
#[crate::probe::hit]
pub fn get_exit_portal(world: &World, d: &Dungeon) -> Option<Entity> {
    let id = d.exit_portal.filter(|&u| u != 0)?;
    world.get_resource::<crate::entity::NetIndex>()?.0.get(&crate::entity::NetId(id)).copied()
}

/// port: ProceduralDynamicDungeon.KillPlayers — each player inside takes 10000 Suicide,
/// unprotected (`hurt`).
#[crate::probe::hit]
pub fn kill_players(world: &mut World, inside: &[Entity], mut hurt: impl FnMut(&mut World, Entity, f32)) {
    for &p in inside {
        hurt(world, p, 10000.0);
    }
}

/// port: ProceduralDynamicDungeon.CleanupSpawnGroups — every cell's groups `Clear()`ed, in order.
#[crate::probe::hit]
pub fn cleanup_spawn_groups(world: &mut World, cell_groups: &[Entity], mut clear: impl FnMut(&mut World, Entity)) {
    for &g in cell_groups {
        clear(world, g);
    }
}

/// port: ProceduralDynamicDungeon.OnFlagsChanged — each cell's `EntityFlag_Toggle.DoUpdate`;
/// visual only, no server state here.
#[crate::probe::hit]
pub fn on_flags_changed(_world: &mut World, _e: Entity, _old: i32, _next: i32) {}
