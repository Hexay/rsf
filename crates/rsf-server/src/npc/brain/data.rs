//! What live NPC brains read at startup: truth `npcs.json` (`tools/truth/src/NpcDump.cs`) → each
//! prefab's brain/navigator/agent config (`rsf_npc::prefab`), its decoded designs (the install's
//! `cfg/ai/<Filename>`), and the `AIInformationZone`s with their points.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rsf_ai::math::V3;
use rsf_npc::design::Design;
use rsf_npc::prefab::NpcPrefab;
use serde_json::Value;

/// One NPC prefab with its design (`Designs[0]`, `loadedDesignIndex` 0).
#[derive(Debug, Clone)]
pub struct NpcClass {
    pub prefab: NpcPrefab,
    pub design: Design,
}

#[derive(Debug, Clone, Default)]
pub struct MovePoint {
    pub pos: V3,
    pub radius: f32,
    pub wait_time: f32,
    pub look_at: Vec<V3>,
}

#[derive(Debug, Clone, Default)]
pub struct CoverPoint {
    pub pos: V3,
    pub forward: V3,
    pub cover_dot: f32,
}

/// An `AIInformationZone`: its `areaBox` (OBB) and active points.
#[derive(Debug, Clone, Default)]
pub struct Zone {
    pub center: V3,
    pub extents: V3,
    pub rotation: [f32; 4],
    pub virtual_: bool,
    pub move_points: Vec<MovePoint>,
    pub cover_points: Vec<CoverPoint>,
}

#[derive(Debug, Default)]
pub struct NpcData {
    pub classes: HashMap<u32, Arc<NpcClass>>,
    pub zones: Vec<Zone>,
}

fn v3(v: Option<&Value>) -> V3 {
    let c = |k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    [c("x"), c("y"), c("z")]
}

fn quat(v: Option<&Value>) -> [f32; 4] {
    let c = |k: &str, d: f64| v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(d) as f32;
    [c("x", 0.0), c("y", 0.0), c("z", 0.0), c("w", 1.0)]
}

fn active(v: &&Value) -> bool {
    v.get("active").and_then(Value::as_bool).unwrap_or(true)
}

fn zone(z: &Value) -> Zone {
    let b = z.get("areaBox");
    let list = |k: &str| z.get(k).and_then(Value::as_array).into_iter().flatten().filter(active);
    Zone {
        center: v3(b.and_then(|b| b.get("position"))),
        extents: v3(b.and_then(|b| b.get("extents"))),
        rotation: quat(b.and_then(|b| b.get("rotation"))),
        virtual_: z.get("Virtual").and_then(Value::as_bool).unwrap_or(false),
        move_points: list("movePoints")
            .map(|p| MovePoint {
                pos: v3(p.get("position")),
                radius: p.get("radius").and_then(Value::as_f64).unwrap_or(1.0) as f32,
                wait_time: p.get("waitTime").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                look_at: p.get("lookAtPoints").and_then(Value::as_array).into_iter().flatten().map(|l| v3(l.get("position").or(Some(l)))).collect(),
            })
            .collect(),
        cover_points: list("coverPoints")
            .map(|p| {
                let q = quat(p.get("rotation"));
                CoverPoint { pos: v3(p.get("position")), forward: rsf_ai::math::rotate(q, [0.0, 0.0, 1.0]), cover_dot: p.get("coverDot").and_then(Value::as_f64).unwrap_or(0.5) as f32 }
            })
            .collect(),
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
        classes.insert(p.prefab_id, Arc::new(NpcClass { prefab: p, design }));
    }
    let zones = v.get("zones").and_then(Value::as_array).into_iter().flatten().map(zone).collect();
    Ok(NpcData { classes, zones })
}

impl Zone {
    /// `OBB.Contains`.
    pub fn contains(&self, p: V3) -> bool {
        let [x, y, z, w] = self.rotation;
        let local = rsf_ai::math::rotate([-x, -y, -z, w], rsf_ai::math::sub(p, self.center));
        (0..3).all(|i| local[i].abs() <= self.extents[i])
    }
}
