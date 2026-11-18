//! What live NPC brains read at startup: truth `npcs.json` (`tools/truth/src/NpcDump.cs`) → each
//! prefab's brain/navigator/agent config (`rsf_npc::prefab`), its decoded designs (the install's
//! `cfg/ai/<Filename>`), and the `AIInformationZone`s with their points and paths.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rsf_ai::math::V3;
use rsf_npc::design::Design;
use rsf_npc::prefab::NpcPrefab;
use serde_json::Value;

use crate::truth::spawns::{BIOME, TOPOLOGY, parse_flags};

/// `BaseNavigator`'s terrain/water tuning (`IsPositionABiomeRequirement` …).
#[derive(Debug, Clone, Copy, Default)]
pub struct PathParams {
    pub max_water_depth: f32,
    pub use_biome_preference: bool,
    pub biome_preference: i32,
    pub biome_requirement: i32,
    pub topology_preference: i32,
    pub topology_prevent: i32,
}

/// One NPC prefab with its design (`Designs[0]`, `loadedDesignIndex` 0).
#[derive(Debug, Clone)]
pub struct NpcClass {
    pub prefab: NpcPrefab,
    pub design: Design,
    pub path: PathParams,
}

#[derive(Debug, Clone, Default)]
pub struct MovePoint {
    pub pos: V3,
    pub radius: f32,
    pub wait_time: f32,
    pub look_at: Vec<V3>,
    /// `activeInHierarchy` (GetComponentsInChildren(includeInactive) keeps inactive ones).
    pub active: bool,
    /// Removed from its zone (a destroyed dwelling's): the slot stays so handles keep their point.
    pub gone: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CoverPoint {
    pub pos: V3,
    pub forward: V3,
    pub cover_dot: f32,
    pub gone: bool,
}

/// An NPCDwelling prefab's points in prefab space (`forward` local too).
#[derive(Debug, Clone, Default)]
pub struct DwellingPoints {
    pub moves: Vec<MovePoint>,
    pub covers: Vec<CoverPoint>,
}

/// An `AIMovePointPath`: indices into its zone's move points.
#[derive(Debug, Clone, Default)]
pub struct MovePath {
    /// `Mode.Loop` (else Reverse).
    pub looped: bool,
    pub points: Vec<usize>,
}

/// An `AIInformationZone`: its transform position, `areaBox` (OBB), points and paths.
#[derive(Debug, Clone, Default)]
pub struct Zone {
    pub position: V3,
    pub center: V3,
    pub extents: V3,
    pub rotation: [f32; 4],
    pub virtual_: bool,
    /// A dungeon base's merged `AIZ` (`ShouldSleepAI`, with SetupAI's `WakeTrigger`): see sleep.rs.
    pub dungeon_wake: bool,
    pub move_points: Vec<MovePoint>,
    pub cover_points: Vec<CoverPoint>,
    pub paths: Vec<MovePath>,
    /// `AIInformationGrid` over `move_points` / `cover_points` indices (grid.rs).
    pub grid: Option<rsf_npc::zone_grid::Grid>,
}

#[derive(Debug, Default)]
pub struct NpcData {
    pub classes: HashMap<u32, Arc<NpcClass>>,
    pub zones: Vec<Zone>,
    pub dwellings: HashMap<u32, DwellingPoints>,
    pub entity_zones: HashMap<u32, crate::npc::entity_zones::EntityZoneDef>,
}

fn v3(v: Option<&Value>) -> V3 {
    let c = |k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    [c("x"), c("y"), c("z")]
}

fn quat(v: Option<&Value>) -> [f32; 4] {
    let c = |k: &str, d: f64| v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(d) as f32;
    [c("x", 0.0), c("y", 0.0), c("z", 0.0), c("w", 1.0)]
}

fn active(v: &Value) -> bool {
    v.get("active").and_then(Value::as_bool).unwrap_or(true)
}

fn flag(v: &Value) -> bool {
    v.as_bool().or_else(|| v.as_str().map(|s| s.eq_ignore_ascii_case("true"))).unwrap_or(false)
}

fn move_point(p: &Value) -> MovePoint {
    MovePoint {
        pos: v3(p.get("position")),
        radius: p.get("radius").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        wait_time: p.get("waitTime").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        look_at: p.get("lookAtPoints").and_then(Value::as_array).into_iter().flatten().map(|l| v3(l.get("position").or(Some(l)))).collect(),
        active: active(p),
        gone: false,
    }
}

/// Active cover points only.
fn cover_points<'a>(list: impl Iterator<Item = &'a Value>) -> Vec<CoverPoint> {
    list.filter(|p| active(p))
        .map(|p| {
            let q = quat(p.get("rotation"));
            CoverPoint { pos: v3(p.get("position")), forward: rsf_ai::math::rotate(q, [0.0, 0.0, 1.0]), cover_dot: p.get("coverDot").and_then(Value::as_f64).unwrap_or(0.5) as f32, gone: false }
        })
        .collect()
}

fn dwelling(d: &Value) -> Option<(u32, DwellingPoints)> {
    let list = |k: &str| d.get(k).and_then(Value::as_array).into_iter().flatten().filter(|p| !p.is_null());
    Some((d.get("prefabID")?.as_u64()? as u32, DwellingPoints { moves: list("movePoints").map(move_point).collect(), covers: cover_points(list("coverPoints")) }))
}

fn zone(z: &Value) -> Zone {
    let b = z.get("areaBox");
    let list = |k: &str| z.get(k).and_then(Value::as_array).into_iter().flatten();
    let cover_index = super::grid::compact(list("coverPoints").map(active));
    Zone {
        grid: super::grid::parse(z, list("movePoints").count(), &cover_index),
        position: v3(z.get("position")),
        center: v3(b.and_then(|b| b.get("position"))),
        extents: v3(b.and_then(|b| b.get("extents"))),
        rotation: quat(b.and_then(|b| b.get("rotation"))),
        virtual_: z.get("virtual").is_some_and(flag),
        dungeon_wake: z.get("shouldSleepAI").is_some_and(flag) && z.get("$path").and_then(Value::as_str).is_some_and(|p| p.ends_with("/AIZ")),
        move_points: list("movePoints").map(move_point).collect(),
        cover_points: cover_points(list("coverPoints")),
        paths: list("paths")
            .map(|p| MovePath {
                looped: p.get("loopMode").and_then(Value::as_str) != Some("Reverse"),
                points: p.get("points").and_then(Value::as_array).into_iter().flatten().filter_map(|i| i.as_u64().map(|i| i as usize)).collect(),
            })
            .collect(),
    }
}

fn path_params(p: &Value) -> PathParams {
    let n = p.get("navigator");
    let get = |k: &str| n.and_then(|n| n.get(k)).cloned().unwrap_or(Value::from(0));
    let mask = |k: &str, names: &[&str]| parse_flags(&get(k), names, k).unwrap_or(0);
    PathParams {
        max_water_depth: get("MaxWaterDepth").as_f64().unwrap_or(0.75) as f32,
        use_biome_preference: flag(&get("UseBiomePreference")),
        biome_preference: mask("biomePreference", &BIOME),
        biome_requirement: mask("biomeRequirement", &BIOME),
        topology_preference: mask("topologyPreference", &TOPOLOGY),
        topology_prevent: mask("topologyPrevent", &TOPOLOGY),
    }
}

/// The install's `cfg/ai` beside `libRustNative.so` (an ancestor directory holding it).
pub fn designs_dir(rustnative: Option<&Path>) -> Option<PathBuf> {
    rustnative?.ancestors().map(|a| a.join("cfg/ai")).find(|d| d.is_dir())
}

/// `npcs.json` → every brain prefab whose design decodes.
pub fn load(npcs: &Path, designs: &Path) -> Result<NpcData, String> {
    let text = std::fs::read_to_string(npcs).map_err(|e| format!("{}: {e}", npcs.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", npcs.display()))?;
    let raw: HashMap<u32, &Value> = v.get("prefabs").and_then(Value::as_array).into_iter().flatten().filter_map(|p| Some((p.get("prefabID")?.as_u64()? as u32, p))).collect();
    let mut classes = HashMap::new();
    for p in rsf_npc::prefab::parse_all(&v) {
        let Some(name) = p.designs.first() else { continue };
        let design = match std::fs::read(designs.join(name)).map_err(|e| e.to_string()).and_then(|b| Design::decode(&b)) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!("npc design {name} ({}): {e}", p.path);
                continue;
            }
        };
        let path = raw.get(&p.prefab_id).map_or_else(PathParams::default, |r| path_params(r));
        classes.insert(p.prefab_id, Arc::new(NpcClass { prefab: p, design, path }));
    }
    let zones = v.get("zones").and_then(Value::as_array).into_iter().flatten().map(zone).collect();
    let dwellings = v.get("dwellings").and_then(Value::as_array).into_iter().flatten().filter_map(dwelling).collect();
    Ok(NpcData { classes, zones, dwellings, entity_zones: crate::npc::entity_zones::parse(&v) })
}

/// Point handles: `(zone + 1) << 16 | cover << 15 | index` (0 is never one).
pub const COVER: u64 = 1 << 15;

pub fn handle(zone: usize, cover: bool, index: usize) -> u64 {
    ((zone as u64 + 1) << 16) | if cover { COVER } else { 0 } | index as u64
}

pub fn split(h: u64) -> (usize, bool, usize) {
    (((h >> 16).max(1) - 1) as usize, h & COVER != 0, (h & 0x7fff) as usize)
}

impl Zone {
    /// `OBB.Contains`.
    pub fn contains(&self, p: V3) -> bool {
        let [x, y, z, w] = self.rotation;
        let local = rsf_ai::math::rotate([-x, -y, -z, w], rsf_ai::math::sub(p, self.center));
        (0..3).all(|i| local[i].abs() <= self.extents[i])
    }

    /// The pickers' view (`movePointArray` / `coverPointArray`, registration order, and the grid).
    pub fn picker(&self, zi: usize) -> rsf_npc::zone::Zone {
        use rsf_npc::zone as z;
        let moves = super::grid::compact(self.move_points.iter().map(|m| !m.gone));
        let covers = super::grid::compact(self.cover_points.iter().map(|c| !c.gone));
        z::Zone {
            moves: self.move_points.iter().enumerate().filter(|(_, m)| !m.gone).map(|(i, m)| z::MovePoint { id: handle(zi, false, i), pos: m.pos, active: m.active }).collect(),
            covers: self.cover_points.iter().enumerate().filter(|(_, c)| !c.gone).map(|(i, c)| z::CoverPoint { id: handle(zi, true, i), pos: c.pos, forward: c.forward, cover_dot: c.cover_dot }).collect(),
            grid: self.grid.as_ref().map(|g| super::grid::for_picker(g, &moves, &covers)),
        }
    }
}
