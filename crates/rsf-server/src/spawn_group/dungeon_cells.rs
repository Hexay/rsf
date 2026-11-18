//! A dungeon's spawned cells as its own colliders (docs/server/NPCS.md § Mine dungeon and group
//! spawns). TODO: the grid from the saved seed (SetEntrance, CanSeeEntrance), not the truth cells.

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::math::Vec3;

/// `minedungeon.prefab`'s `gridSpacing`.
const SPACING: f32 = 12.0;
const DIR: &str = "assets/prefabs/missions/portal/proceduraldungeon/minetunnels/";

/// The dungeon entity's cells: (prefab, world position); identity rotation and scale.
#[derive(Component, Debug, Clone, Default)]
pub struct DungeonCells(pub Vec<(u32, Vec3)>);

fn at(cells: &[Vec3], p: Vec3, dx: f32, dz: f32) -> bool {
    cells.iter().any(|c| (c.x - (p.x + dx)).abs() < 0.01 && (c.z - (p.z + dz)).abs() < 0.01 && (c.y - p.y).abs() < 0.01)
}

#[crate::probe::hit]
/// port: ProceduralDynamicDungeon.GenerateGrid — the first `cellPrefabReferences` cell whose
/// north/south/west/east/entrance flags equal the grid's (north = +z, east = +x).
pub fn cell_path(cells: &[Vec3], p: Vec3, entrance: bool) -> String {
    let open = [at(cells, p, 0.0, SPACING), at(cells, p, SPACING, 0.0), at(cells, p, 0.0, -SPACING), at(cells, p, -SPACING, 0.0)];
    let letters: String = "nesw".chars().zip(open).filter(|x| x.1).map(|x| x.0).collect();
    let name = match (entrance, letters.as_str()) {
        (true, l) => format!("mine_tnl_exit_{l}"),
        (_, "nesw") => "mine_tnl_junction_nsew".into(),
        (_, "nes") => "mine_tnl_t_junction_nes".into(),
        (_, "nsw") => "mine_tnl_t_junction_nws".into(),
        (_, "new") => "mine_tnl_t_junction_nwe".into(),
        (_, "esw") => "mine_tnl_t_junction_swe".into(),
        (_, "ns") => "mine_tnl_straight_ns".into(),
        (_, "ew") => "mine_tnl_straight_ew".into(),
        (_, "ne" | "nw") => format!("mine_tnl_dungeon_corner_{letters}"),
        (_, "es") => "mine_tnl_dungeon_corner_se".into(),
        (_, "sw") => "mine_tnl_dungeon_corner_sw".into(),
        // a dead end is named for its collapsed side
        (_, l) => format!("mine_tnl_collapse_{}", match l { "n" => "s", "e" => "w", "s" => "n", _ => "e" }),
    };
    format!("{DIR}{name}.prefab")
}

fn vec(v: &Value) -> Option<Vec3> {
    let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
    Some(Vec3::new(f("x")?, f("y")?, f("z")?))
}

/// spawngroups.json's dungeons: position, entrance cell, cell positions (`spawnedCells` order).
fn dungeons(json: &Value) -> Vec<(Vec3, Option<Vec3>, Vec<Vec3>)> {
    let list = json.get("dungeons").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let cells = |d: &Value| d.get("cells").and_then(Value::as_array).map(|c| c.iter().filter_map(|c| vec(c.get("$position")?)).collect::<Vec<_>>()).unwrap_or_default();
    list.iter().filter_map(|d| Some((vec(d.get("$position")?)?, d.get("entrance").and_then(vec), cells(d)))).filter(|d| !d.2.is_empty()).collect()
}

/// port: ProceduralDynamicDungeon.PostServerLoad → DoGeneration
/// Each restored dungeon's cells (truth spawngroups.json, this world's only), its colliders with them.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let Some(json) = super::read(world) else { return };
    let w = world.resource::<crate::world::WorldInfo>();
    let ours = |k: &str, v: u32| json.get(k).and_then(Value::as_u64) == Some(u64::from(v));
    if !(ours("seed", w.seed) && ours("size", w.size)) {
        return;
    }
    for (pos, entrance, cells) in dungeons(&json) {
        let Some((e, ..)) = super::entity_at(world, pos) else { continue };
        let is_entrance = |c: &Vec3| entrance.is_some_and(|x| (x.x - c.x).abs() < 0.01 && (x.z - c.z).abs() < 0.01);
        let pool = world.resource::<crate::truth::StringPool>();
        let placed: Vec<(u32, Vec3)> = cells.iter().map(|&c| (pool.get(&cell_path(&cells, c, is_entrance(&c))), c)).collect();
        world.entity_mut(e).insert(DungeonCells(placed));
        crate::entity::colliders::rebuild_colliders(world, e);
        let parts = world.get::<crate::entity::colliders::EntityColliders>(e).map_or(0, |c| c.0.len());
        tracing::debug!(target: "rsf_server::spawn_group", "dungeon at {pos:?}: {} cells, {parts} colliders", cells.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // vanilla's scene dump (out/physics/26139947/scene.1000.12345.txt): one boot's layout
    #[test]
    fn names_match_a_vanilla_layout() {
        let v = |x: f32, z: f32| Vec3::new(x, 1025.0, z);
        let cells = [v(-268.0, -280.0), v(-268.0, -292.0), v(-268.0, -268.0), v(-280.0, -268.0), v(-292.0, -268.0), v(-292.0, -280.0), v(-292.0, -292.0), v(-292.0, -304.0), v(-292.0, -316.0), v(-292.0, -328.0), v(-304.0, -304.0)];
        let want = ["straight_ns", "collapse_s", "dungeon_corner_sw", "straight_ew", "dungeon_corner_se", "straight_ns", "straight_ns", "t_junction_nws", "straight_ns", "exit_n", "collapse_w"];
        for (c, w) in cells.iter().zip(want) {
            assert_eq!(cell_path(&cells, *c, c.z == -328.0), format!("{DIR}mine_tnl_{w}.prefab"));
        }
    }
}
