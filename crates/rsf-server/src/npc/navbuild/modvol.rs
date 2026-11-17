//! `RustNavmeshModifierVolume` (area 62, `ThreadSafeNavMeshBuildSource.forceUnwalkable`): the
//! colliders with one on themselves or an ancestor, from truth modvol.json (tools/truth
//! `ModVolDump`). A collider is keyed by its shape-bounds centre: map statics in world space (the
//! dump's live volumes without an entity), entity prefabs in root space.

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

/// Centre match tolerance (m): the dump's matrices and ours' chain products differ by ulps.
const TOL: f32 = 2e-3;

#[derive(Default)]
pub struct ModVols {
    /// Sorted by x.
    statics: Vec<[f32; 3]>,
    prefabs: HashMap<u32, Vec<[f32; 3]>>,
}

fn f(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32)
}

fn v3(v: &Value) -> Option<[f32; 3]> {
    Some([f(&v[0])?, f(&v[1])?, f(&v[2])?])
}

/// A dumped collider's shape centre through its row-major `localToWorld`.
fn world_centre(c: &Value) -> Option<[f32; 3]> {
    let p = v3(&c["shape"][0])?;
    let m: Vec<f32> = c["localToWorld"].as_array()?.iter().filter_map(f).collect();
    (m.len() == 16).then(|| std::array::from_fn(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3]))
}

fn solid(c: &Value) -> bool {
    c["enabled"] == true && c["trigger"] == false
}

fn near(list: &[[f32; 3]], c: [f32; 3]) -> bool {
    let start = list.partition_point(|p| p[0] < c[0] - TOL);
    list[start..].iter().take_while(|p| p[0] <= c[0] + TOL).any(|p| (1..3).all(|i| (p[i] - c[i]).abs() <= TOL))
}

impl ModVols {
    pub fn load(path: &Path) -> Option<Self> {
        let d: Value = serde_json::from_slice(&std::fs::read(path).ok()?).map_err(|e| tracing::warn!("modvol.json: {e}")).ok()?;
        let mut out = Self::default();
        if d["hasAny"] != true {
            return Some(out);
        }
        for v in d["volumes"].as_array()?.iter().filter(|v| v["entity"].is_null() && v["active"] == true) {
            out.statics.extend(v["colliders"].as_array()?.iter().filter(|c| solid(c)).filter_map(world_centre));
        }
        out.statics.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for p in d["prefabs"].as_array()? {
            let Some(id) = p["prefabID"].as_u64() else { continue };
            // prefab assets report activeInHierarchy false: `enabled` is always false here
            let cs = p["colliders"].as_array()?.iter().filter(|c| c["trigger"] == false).filter_map(|c| v3(&c["rootLocal"][0]));
            out.prefabs.entry(id as u32).or_default().extend(cs);
        }
        tracing::info!("navbuild: {} static and {} prefab modifier-volume colliders", out.statics.len(), out.prefabs.values().map(Vec::len).sum::<usize>());
        Some(out)
    }

    pub fn is_empty(&self) -> bool {
        self.statics.is_empty() && self.prefabs.is_empty()
    }

    /// A map static whose shape centre is `c` (world).
    pub fn static_hit(&self, c: [f32; 3]) -> bool {
        near(&self.statics, c)
    }

    /// An entity collider of `prefab` whose shape centre is `c` (root space).
    pub fn prefab_hit(&self, prefab: u32, c: [f32; 3]) -> bool {
        self.prefabs.get(&prefab).is_some_and(|l| l.iter().any(|p| (0..3).all(|i| (p[i] - c[i]).abs() <= TOL)))
    }
}
