//! spawngroups.json (truth `spawngroups` dumper) parsed: the world's scene groups and puzzle
//! resets in world space, the NPCDwelling prefabs' own groups in prefab space, the NPC prefabs.

use std::collections::HashMap;

use serde_json::Value;

use crate::math::Vec3;
use crate::spawn::quat::Quat;
use crate::truth::StringPool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointKind {
    Generic,
    Radial,
    SpaceChecking,
}

#[derive(Debug, Clone)]
pub struct Point {
    pub kind: PointKind,
    pub position: Vec3,
    pub rotation: Quat,
    pub drop_to_ground: bool,
    pub random_rot: bool,
    pub snap_degrees: f32,
    pub radius: f32,
    /// RadialSpawnPoint's enabled x/y/z rotation ranges.
    pub rot_ranges: [Option<(f32, f32)>; 3],
    pub y_offset: Option<(f32, f32)>,
    /// GenericSpawnPoint's `spawnEffect` path.
    pub effect: Option<String>,
    /// An anchored group's pose chain under the anchor (root's child first; see `anchored`).
    pub chain: Vec<crate::math::unity::transform::Local>,
    /// SpaceCheckingSpawnPoint's check when `customBoundsCheckScale` ≠ 0: its `customBoundsCheckMask`
    /// if `useCustomBoundsCheckMask`, else none (SpawnHandler's `BoundsCheckMask`), and the scale.
    pub bounds_check: Option<(Option<i32>, f32)>,
}

#[derive(Debug, Clone)]
pub struct Group {
    pub type_name: String,
    /// tools/tap InvokeOrder.Where: `/hierarchy/path@x,y,z` (position bits).
    pub place: String,
    pub prefabs: Vec<(Option<u32>, i32)>,
    pub num_min: i32,
    pub num_max: i32,
    pub max_population: i32,
    pub force_initial: bool,
    pub wants_initial: bool,
    pub active: bool,
    /// NPCSpawner.shouldFillOnSpawn (SpawnInitial sets `fillOnSpawn` from it).
    pub fill_on_spawn: bool,
    /// JunkpileNPCSpawner.UseSpawnChance.
    pub use_spawn_chance: bool,
    pub prevent_duplicates: bool,
    pub block_saving: bool,
    pub respawn_min: f32,
    pub respawn_max: f32,
    pub position: Vec3,
    pub rotation: Quat,
    pub points: Vec<Point>,
    /// In SpawnHandler.SpawnGroups (not `temporary`): SpawnGroupTick walks it.
    pub registered: bool,
    /// Truth `$handlerIndex`: its place in the truth boot's SpawnHandler.SpawnGroups (`tick::install`).
    pub handler_index: Option<i64>,
    /// `resetBehavior` (`Default`, `Exclude`, `Include`).
    pub reset_behavior: String,
    /// NPCSpawner / JunkPileWaterSpawner `attachToParent` (always its dwelling's root).
    pub attach_to_parent: bool,
    /// NPCSpawner.AdditionalLOSBlockingLayer (0: none).
    pub los_blocking_layer: i32,
    /// An anchored NPCSpawner's `VirtualInfoZone` and `AStarGraph`.
    pub nav: Option<std::sync::Arc<crate::npc::brain::spawner_nav::SpawnerNav>>,
    /// A map monument's NPCSpawner's `VirtualInfoZone` and `Path`.
    pub refs: Option<crate::npc::brain::spawner_nav::MapRefs>,
}

impl Group {
    /// This prefab-space group placed under an entity at `pos`, `rot`.
    pub fn placed(&self, pos: Vec3, rot: Quat) -> Self {
        let at = |p: Vec3| crate::spawn::quat::add(pos, rot * p);
        let mut g = self.clone();
        g.position = at(self.position);
        g.rotation = rot * self.rotation;
        for p in &mut g.points {
            p.position = at(p.position);
            p.rotation = rot * p.rotation;
        }
        g
    }
}

/// An NPCDwelling prefab: its NPC spawner and `spawnGroups`, indices into `groups`.
#[derive(Debug, Clone)]
pub struct Dwelling {
    pub npc_spawn_chance: f32,
    pub npc_spawner: Option<usize>,
    pub spawn_groups: Vec<usize>,
    /// Prefab-space groups; they get the dwelling's pose when it spawns.
    pub groups: Vec<Group>,
}

/// A non-entity invoke sender's cadence: `(type, place, repeat, random)`. One on an entity has
/// no place yet: `on_entity` is the entity's position and `place` its path below the entity's root
/// (vanilla keys it by the entity's prefab plus that path, `InvokeOrder.Where`).
#[derive(Debug, Clone)]
pub struct Ticker {
    pub type_name: String,
    pub place: String,
    pub on_entity: Option<Vec3>,
    /// The class of the entity on the sender's own GameObject (truth `$entity`).
    pub class: Option<String>,
    pub repeat: f32,
    pub random: f32,
    /// A puzzle reset's `GetSpawnGroups` (the dump's overlap order; see `puzzle::det_group_order`).
    pub groups: Vec<super::puzzle_links::GroupRef>,
    /// Its `GetResetObjects` (places, in the dump's order).
    pub resets: Vec<String>,
    pub puzzle: Option<Box<super::puzzle_tick::Cfg>>,
}

/// A `ProceduralDynamicDungeon`: where it is, its `entranceHack` cell, and per spawned cell (in
/// `spawnedCells` order) its position and its groups' indices in [`Data::groups`].
#[derive(Debug, Clone)]
pub struct Dungeon {
    pub position: Vec3,
    pub entrance: Option<Vec3>,
    pub cells: Vec<(Vec3, Vec<usize>)>,
}

#[derive(Debug, Default)]
pub struct Data {
    pub seed: u32,
    pub size: u32,
    pub groups: Vec<Group>,
    pub dungeons: Vec<Dungeon>,
    pub dwellings: HashMap<u32, Dwelling>,
    pub tickers: Vec<Ticker>,
    pub boats: Vec<super::boat::Spawner>,
}

pub(super) fn f(v: &Value, k: &str) -> f32 {
    match v.get(k) {
        Some(Value::String(s)) if s == "Infinity" => f32::INFINITY,
        Some(x) => x.as_f64().unwrap_or(0.0) as f32,
        None => 0.0,
    }
}

pub(super) fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

pub(super) fn i(v: &Value, k: &str) -> i32 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

pub(super) fn vec(v: &Value, k: &str) -> Vec3 {
    let o = v.get(k).unwrap_or(&Value::Null);
    Vec3::new(f(o, "x"), f(o, "y"), f(o, "z"))
}

pub(super) fn quat(v: &Value, k: &str) -> Quat {
    let o = v.get(k).unwrap_or(&Value::Null);
    Quat { x: f(o, "x"), y: f(o, "y"), z: f(o, "z"), w: f(o, "w") }
}

pub(super) fn place(v: &Value) -> String {
    let p = vec(v, "$position");
    let bits = |x: f32| format!("{:08x}", x.to_bits());
    let path = v.get("$path").and_then(Value::as_str).unwrap_or("");
    format!("/{path}@{},{},{}", bits(p.x), bits(p.y), bits(p.z))
}

fn point(v: &Value) -> Point {
    let kind = match v.get("$type").and_then(Value::as_str) {
        Some("RadialSpawnPoint") => PointKind::Radial,
        Some("SpaceCheckingSpawnPoint") => PointKind::SpaceChecking,
        _ => PointKind::Generic,
    };
    let range = |axis: &str| b(v, &format!("{axis}RotationEnabled")).then(|| (f(v, &format!("{axis}RotationMin")), f(v, &format!("{axis}RotationMax"))));
    Point {
        kind,
        position: vec(v, "$position"),
        rotation: quat(v, "$rotation"),
        drop_to_ground: b(v, "dropToGround"),
        random_rot: b(v, "randomRot"),
        snap_degrees: f(v, "randomRotSnapDegrees"),
        radius: f(v, "radius"),
        rot_ranges: [range("x"), range("y"), range("z")],
        y_offset: b(v, "randomYAxisOffsetEnabled").then(|| (f(v, "yAxisOffsetMin"), f(v, "yAxisOffsetMax"))),
        effect: v.get("spawnEffect").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
        chain: Vec::new(),
        bounds_check: (kind == PointKind::SpaceChecking && f(v, "customBoundsCheckScale") != 0.0)
            .then(|| (b(v, "useCustomBoundsCheckMask").then(|| i(v, "customBoundsCheckMask")), f(v, "customBoundsCheckScale"))),
    }
}

/// Truth `$handlerIndex` when registered (≥ 0).
pub(crate) fn handler_index(v: &Value) -> Option<i64> {
    v.get("$handlerIndex").and_then(Value::as_i64).filter(|&i| i >= 0)
}

pub fn group(v: &Value, pool: &StringPool) -> Group {
    let prefabs = arr(v, "prefabs").map(|e| (e.get("prefab").and_then(Value::as_str).map(|p| pool.get(p)), i(e, "weight"))).collect();
    Group {
        type_name: v.get("$type").and_then(Value::as_str).unwrap_or("SpawnGroup").to_owned(),
        place: place(v),
        prefabs,
        num_min: i(v, "numToSpawnPerTickMin"),
        num_max: i(v, "numToSpawnPerTickMax"),
        max_population: i(v, "maxPopulation"),
        force_initial: b(v, "forceInitialSpawn"),
        wants_initial: b(v, "wantsInitialSpawn"),
        active: b(v, "isSpawnerActive"),
        fill_on_spawn: b(v, "shouldFillOnSpawn"),
        use_spawn_chance: b(v, "UseSpawnChance"),
        prevent_duplicates: b(v, "preventDuplicates"),
        block_saving: b(v, "shouldBlockSpawnedEntitySaving"),
        respawn_min: f(v, "respawnDelayMin"),
        respawn_max: f(v, "respawnDelayMax"),
        position: vec(v, "$position"),
        rotation: quat(v, "$rotation"),
        points: arr(v, "$points").map(point).collect(),
        registered: !b(v, "temporary"),
        handler_index: handler_index(v),
        reset_behavior: v.get("resetBehavior").and_then(Value::as_str).unwrap_or("Default").to_owned(),
        attach_to_parent: v.get("attachToParent").and_then(Value::as_str).is_some_and(|a| !a.is_empty()),
        los_blocking_layer: i(v, "AdditionalLOSBlockingLayer"),
        nav: None,
        refs: crate::npc::brain::spawner_nav::map_refs(v),
    }
}

fn arr<'a>(json: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    json.get(k).and_then(Value::as_array).into_iter().flatten()
}

fn dwelling(v: &Value, pool: &StringPool) -> Dwelling {
    let list: Vec<&Value> = arr(v, "groups").collect();
    let index = |path: &str| list.iter().position(|g| g.get("$path").and_then(Value::as_str) == Some(path));
    // a pile's NPCSpawn, which the dump lacks: its one JunkpileNPCSpawner (entities.json)
    let npc_spawn = || list.iter().position(|g| g.get("$type").and_then(Value::as_str) == Some("JunkpileNPCSpawner"));
    Dwelling {
        npc_spawn_chance: f(v, "NPCSpawnChance"),
        npc_spawner: v.get("npcSpawner").and_then(Value::as_str).and_then(index).or_else(npc_spawn),
        spawn_groups: arr(v, "spawnGroups").filter_map(Value::as_str).filter_map(index).collect(),
        groups: list.iter().map(|g| group(g, pool)).collect(),
    }
}

/// A scene object: those under a spawned entity (junkpiles, dive sites) come with it.
/// The GameObject's path under its entity's root (`/AI/DwellersReset` in a dwelling, "" on the root).
fn below_root(v: &Value) -> String {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    s("$path").strip_prefix(s("$root")).unwrap_or("").to_owned()
}

fn scene(v: &Value) -> bool {
    v.get("$root").and_then(Value::as_str).is_some_and(|r| r.starts_with("assets/bundled/prefabs/autospawn/"))
}

fn same(a: Vec3, b: Vec3) -> bool {
    [a.x, a.y, a.z].map(f32::to_bits) == [b.x, b.y, b.z].map(f32::to_bits)
}

/// The dungeons, their cells' groups appended to `groups` (found by world position).
fn dungeons(json: &Value, pool: &StringPool, groups: &mut Vec<Group>) -> Vec<Dungeon> {
    let all: Vec<&Value> = arr(json, "groups").collect();
    let mut out = Vec::new();
    for d in arr(json, "dungeons").filter(|d| arr(d, "cells").next().is_some()) {
        let mut cells = Vec::new();
        for c in arr(d, "cells") {
            let mut idx = Vec::new();
            for at in arr(c, "groups").map(|p| Vec3::new(f(p, "x"), f(p, "y"), f(p, "z"))) {
                if let Some(g) = all.iter().find(|g| same(vec(g, "$position"), at)) {
                    // InitSpawnGroups spawns them: no SpawnInitial of theirs in the start list
                    groups.push(Group { force_initial: false, registered: false, ..group(g, pool) });
                    idx.push(groups.len() - 1);
                }
            }
            cells.push((vec(c, "$position"), idx));
        }
        let entrance = d.get("entrance").filter(|e| !e.is_null()).map(|_| vec(d, "entrance"));
        out.push(Dungeon { position: vec(d, "$position"), entrance, cells });
    }
    out
}

pub fn parse(json: &Value, pool: &StringPool) -> Data {
    let mut groups: Vec<Group> = arr(json, "groups").filter(|g| scene(g) && b(g, "$registered")).map(|g| group(g, pool)).collect();
    let dungeons = dungeons(json, pool, &mut groups);
    let dwellings = arr(json, "prefabs")
        .filter(|p| matches!(p.get("$type").and_then(Value::as_str), Some("NPCDwelling" | "JunkPile" | "JunkPileWater" | "DiveSite" | "GhostShip" | "ProceduralDungeonCell")))
        .filter_map(|p| Some((pool.get(p.get("path")?.as_str()?), dwelling(p, pool))))
        .collect();
    // PuzzleReset.Start: InvokeRandomized(ResetTick, …, resetTickTime (private, 10), 0.5) when it ever resets
    let puzzles = arr(json, "puzzles").filter(|p| b(p, "$active") && f(p, "timeBetweenResets").is_finite());
    let puzzles = puzzles.map(|p| {
        let (place, on_entity) = if scene(p) { (place(p), None) } else { (below_root(p), Some(vec(p, "$position"))) };
        let groups = super::puzzle_links::parse(p);
        let resets = arr(p, "$resetObjects").filter_map(Value::as_str).map(str::to_owned).collect();
        let puzzle = Some(Box::new(super::puzzle_tick::Cfg::parse(p)));
        let class = p.get("$entity").and_then(Value::as_str).map(str::to_owned);
        Ticker { type_name: "PuzzleReset".into(), place, on_entity, class, repeat: 10.0, random: 0.5, groups, resets, puzzle }
    });
    Data {
        seed: json.get("seed").and_then(Value::as_u64).unwrap_or(0) as u32,
        size: json.get("size").and_then(Value::as_u64).unwrap_or(0) as u32,
        groups,
        dungeons,
        dwellings,
        tickers: puzzles.collect(),
        boats: arr(json, "boats").filter(|s| b(s, "$active")).map(super::boat::Spawner::parse).collect(),
    }
}
