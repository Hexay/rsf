//! A bake's input and report (`bake`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use super::walk::Skipped;

pub struct BakeInput {
    pub build: String,
    /// Opened in this order; a name found in several keeps the walk with the most colliders.
    pub bundles: Vec<PathBuf>,
    /// Prefab id → asset path (`read_stringpool`).
    pub paths: HashMap<u32, String>,
    pub ids: Vec<u32>,
    /// `ServerGib` prefabs baked as their gib source's pieces instead (`walk_gibs`).
    pub gib_sources: HashSet<u32>,
    /// The truth dump's `doorposes.json` text (`door_poses`); `None` bakes no poses.
    pub door_poses: Option<String>,
    /// The truth dump's `bones.json` text (`part_bones`); `None` bakes no bone parts.
    pub bones: Option<String>,
    /// The truth dump's `targetposes.json` text (`target_poses`); `None` bakes no target poses.
    pub target_poses: Option<String>,
    /// The truth dump's `doorsweeps.json` text (`door_sweeps`); `None` bakes no swing samples.
    pub door_sweeps: Option<String>,
    /// The truth dump's `craneposes.json` text (`crane_poses`); `None` bakes no crane poses.
    pub crane_poses: Option<String>,
    /// `unity default resources`' meshes (`rsf_assets::builtin`): mesh colliders on Unity's
    /// primitives (a reactive target's Cylinder) name them outside the bundles.
    pub builtin_meshes: Vec<rsf_assets::builtin::BuiltinMesh>,
}

#[derive(Default, Debug, Clone)]
pub struct BakeReport {
    pub wanted: usize,
    pub unnamed: usize,
    pub not_found: usize,
    pub without_colliders: usize,
    pub with_colliders: usize,
    pub parts: [usize; 4],
    pub meshes: usize,
    pub triangles: usize,
    pub broken_meshes: usize,
    /// Prefabs with destruction-stage collider meshes.
    pub staged: usize,
    /// `TerrainCollisionTrigger` volumes.
    pub terrain_ignores: usize,
    /// Prefabs with door collider groups (`door_groups`).
    pub doors: usize,
    /// Per dumped door prefab: (id, parts paired by key, parts unpaired) (`door_poses`).
    pub door_pairs: Vec<(u32, usize, usize)>,
    /// Prefabs with moving door parts.
    pub door_poses: usize,
    /// Prefabs with bone parts, and per dumped prefab with bone colliders (id, paired, unpaired).
    pub bones: usize,
    pub bone_pairs: Vec<(u32, usize, usize)>,
    /// Prefabs with reactive-target poses, and per dumped target (id, paired, unpaired).
    pub targets: usize,
    pub target_pairs: Vec<(u32, usize, usize)>,
    /// Prefabs with door swing samples, and per dumped door (id, colliders paired, unpaired).
    pub sweeps: usize,
    pub sweep_pairs: Vec<(u32, usize, usize)>,
    /// Prefabs with crane poses, and per dumped crane (id, colliders paired, unpaired).
    pub cranes: usize,
    pub crane_pairs: Vec<(u32, usize, usize)>,
    /// Prevent_Building colliders (triggers too), and those naming their monument.
    pub prevent_building: usize,
    pub prevent_named: usize,
    /// Those with `ColliderInfo` flags (the `.cinf` sidecar).
    pub prevent_flagged: usize,
    /// Those tagged `IgnoreWireCheck` (the `.iwck` sidecar).
    pub prevent_wires_ignored: usize,
    /// `RandomDestroy`/`DestroyIfInMonumentNoBuildZone` components holding colliders.
    pub destroyers: usize,
    /// Distinct PhysicMaterials, and material references that did not resolve (default kept).
    pub materials: usize,
    pub unresolved_materials: usize,
    /// Solid parts under a map-nested `BaseEntity` GameObject (`ColliderLibrary::reroot_level`).
    pub rerooted: usize,
    /// Trigger colliders (the `.trig` sidecar).
    pub triggers: usize,
    /// `WaterVisibilityTrigger` volumes (the `.wvis` sidecar).
    pub water_ignores: usize,
    /// `BiomeVisuals` switches kept (the `.biom` sidecar), their inactive variants' solids, those
    /// variants' other colliders left out, and switches with `EnvironmentVolumeOverrides`.
    pub biome_switches: usize,
    pub biome_parts: usize,
    pub biome_skipped: usize,
    pub biome_env_overrides: usize,
    pub skipped: Skipped,
    /// Per gib source prefab, its pieces' renderer names (part order), or why it was left out.
    pub gibs: Vec<(u32, Result<Vec<String>, String>)>,
    /// Layer → part count.
    pub layers: [usize; 32],
}
