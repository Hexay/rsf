//! Rust's LOD components and nested-prefab references, read from MonoBehaviour fields (switch
//! formulas traced in docs/archive/il2cpp/lod-distance.md). Every `LODComponent`
//! measures the camera distance to its own transform per `DistanceMode`; states are sorted by
//! `distance`, state `i` covering `[distance_i, distance_i+1)`, and a null renderer/mesh in a
//! state means nothing draws there. `LODMasterMesh` is the monument HLOD: past its `Distance` it
//! draws `ReplacementMesh` and switches its `ChildComponents` off.

use crate::object::{AssetRef, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DistanceMode {
    #[default]
    Xyz,
    Xz,
    Y,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Lod {
    /// `RendererLOD`, `TreeLOD`: one renderer per state.
    Renderers {
        mode: DistanceMode,
        states: Vec<(f32, Option<AssetRef>)>,
        quality: RendererQuality,
    },
    /// `MeshLOD`: the GameObject's own renderer draws a different mesh per state
    /// (distance, mesh, shadows off).
    Meshes {
        mode: DistanceMode,
        states: Vec<(f32, Option<AssetRef>, bool)>,
    },
    /// `MeshCull`: the GameObject's own renderer draws until `distance`.
    Cull { mode: DistanceMode, distance: f32 },
    /// `GameObjectLOD`: `target` is active until `distance`.
    GameObject {
        mode: DistanceMode,
        distance: f32,
        target: AssetRef,
    },
    /// `LODMasterMesh` (HLOD).
    Master {
        mode: DistanceMode,
        distance: f32,
        replacement: AssetRef,
        children: Vec<AssetRef>,
        /// `MeshBounds.m_Center`, local to the component's transform.
        center: [f32; 3],
    },
    /// Unity `LODGroup`: per level the screen-relative height it holds down to, and renderers.
    Group {
        size: f32,
        reference: [f32; 3],
        levels: Vec<(f32, Vec<AssetRef>)>,
    },
}

/// Which quality convar scales a renderer LOD's distances (docs/archive/il2cpp/lod-distance.md).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RendererQuality {
    /// `RendererLOD`: `mesh.quality`, floored at `minDistanceMultiplier`.
    Mesh { min_multiplier: f32 },
    /// `TreeLOD`: `tree.quality`.
    Tree,
}

/// Scripts [`read`] understands.
pub const SCRIPTS: &[&str] = &[
    "RendererLOD",
    "TreeLOD",
    "MeshLOD",
    "MeshCull",
    "GameObjectLOD",
    "LODMasterMesh",
];

/// Client components that instantiate another prefab under their GameObject, by
/// (script, GameObjectRef field); the census behind it is `rsf-assets-scan --prefab-refs`.
pub const NESTED: &[(&str, &str)] = &[
    ("TreeEntity", "prefab"),
    ("BushEntity", "prefab"),
    ("PrefabInstantiate", "Prefab"),
];

/// The GameObjectRef guid a nested-prefab component instantiates.
pub fn nested_guid(script: &str, v: &Value<'_>) -> Option<String> {
    let (_, field) = NESTED.iter().find(|(s, _)| *s == script)?;
    let g = v.get(field)?.get("guid")?.as_str()?;
    (!g.is_empty()).then(|| g.to_string())
}

fn f32_of(v: &Value<'_>, key: &str) -> Option<f32> {
    v.get(key)?.as_f64().map(|f| f as f32)
}

fn vec3(v: Option<&Value<'_>>) -> [f32; 3] {
    let c = |k| v.and_then(|v| f32_of(v, k)).unwrap_or(0.0);
    [c("x"), c("y"), c("z")]
}

fn mode(v: &Value<'_>) -> DistanceMode {
    match v.get("DistanceMode").and_then(Value::as_i64) {
        Some(1) => DistanceMode::Xz,
        Some(2) => DistanceMode::Y,
        _ => DistanceMode::Xyz,
    }
}

fn states<'v, 'a>(v: &'v Value<'a>) -> &'v [Value<'a>] {
    v.get("States").and_then(Value::as_array).unwrap_or(&[])
}

fn sorted<T>(mut s: Vec<(f32, T)>) -> Vec<(f32, T)> {
    s.sort_by(|a, b| a.0.total_cmp(&b.0));
    s
}

/// A Rust LOD component from its script name and fields; `None` for any other script.
pub fn read(script: &str, v: &Value<'_>) -> Option<Lod> {
    let m = mode(v);
    let pptr = |s: &Value<'_>, k: &str| s.get(k).and_then(Value::as_asset_ref);
    Some(match script {
        "RendererLOD" | "TreeLOD" => Lod::Renderers {
            mode: m,
            states: sorted(
                states(v)
                    .iter()
                    .map(|s| (f32_of(s, "distance").unwrap_or(0.0), pptr(s, "renderer")))
                    .collect(),
            ),
            quality: if script == "TreeLOD" {
                RendererQuality::Tree
            } else {
                RendererQuality::Mesh {
                    min_multiplier: f32_of(v, "minDistanceMultiplier").unwrap_or(0.0),
                }
            },
        },
        "MeshLOD" => {
            let mut s: Vec<_> = states(v)
                .iter()
                .map(|s| {
                    let off = s.get("disableShadows").and_then(Value::as_i64) == Some(1);
                    (f32_of(s, "distance").unwrap_or(0.0), pptr(s, "mesh"), off)
                })
                .collect();
            s.sort_by(|a, b| a.0.total_cmp(&b.0));
            Lod::Meshes { mode: m, states: s }
        }
        "MeshCull" => Lod::Cull {
            mode: m,
            distance: f32_of(v, "Distance")?,
        },
        "GameObjectLOD" => Lod::GameObject {
            mode: m,
            distance: f32_of(v, "Distance")?,
            target: pptr(v, "TargetGameObject")?,
        },
        "LODMasterMesh" => Lod::Master {
            mode: m,
            distance: f32_of(v, "Distance")?,
            replacement: pptr(v, "ReplacementMesh")?,
            children: v
                .get("ChildComponents")
                .and_then(Value::as_array)
                .unwrap_or(&[])
                .iter()
                .filter_map(Value::as_asset_ref)
                .collect(),
            center: vec3(v.get("MeshBounds").and_then(|b| b.get("m_Center"))),
        },
        _ => return None,
    })
}

/// A Unity `LODGroup` (class 205) through the generic reader.
pub fn read_group(v: &Value<'_>) -> Option<Lod> {
    let levels = v
        .get("m_LODs")?
        .as_array()?
        .iter()
        .map(|l| {
            let renderers = l
                .get("renderers")
                .and_then(Value::as_array)
                .unwrap_or(&[])
                .iter()
                .filter_map(|r| r.get("renderer").and_then(Value::as_asset_ref))
                .collect();
            (f32_of(l, "screenRelativeHeight").unwrap_or(0.0), renderers)
        })
        .collect();
    Some(Lod::Group {
        size: f32_of(v, "m_Size")?,
        reference: vec3(v.get("m_LocalReferencePoint")),
        levels,
    })
}

#[cfg(test)]
#[path = "tests/lod.rs"]
mod tests;
