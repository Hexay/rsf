//! A prefab read into a Bevy-ready definition (`walk`): nodes shaped like its GameObject tree,
//! their draws, Rust's LOD components resolved to node/draw targets (`lods`), and the prefabs
//! it nests. Built once per path on the loader thread and shared by every instance; the meshes,
//! materials and images its handles name arrive separately as they finish loading.

pub mod animator;
pub mod biome;
mod components;
mod draws;
mod lods;
pub mod skin;
pub mod tree;
pub mod walk;

use crate::material::gpu::RustMaterial;
use bevy::asset::Handle;
use bevy::mesh::Mesh;
use bevy::prelude::{Transform, Vec3};
use fidelity::drawlist::AssetKey;
use rsf_assets::lod::DistanceMode;
use std::sync::Arc;

/// Unity `ShadowCastingMode`, reduced to what a draw needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shadows {
    On,
    Off,
    /// `ShadowsOnly`: casts, never drawn to the camera (Rust's `shadow_proxy` objects).
    Only,
}

impl Shadows {
    /// From `MeshRenderer.m_CastShadows`: 0 off, 1 on, 2 two-sided, 3 shadows only.
    pub fn from_unity(mode: u8) -> Self {
        match mode {
            0 => Shadows::Off,
            3 => Shadows::Only,
            _ => Shadows::On,
        }
    }
}

/// Where a draw comes from in the install (`--dump-passes` draw list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawSource {
    pub mesh: AssetKey,
    pub submesh: u32,
    pub material: Option<AssetKey>,
}

/// One submesh with its material.
pub struct Draw {
    pub source: Arc<DrawSource>,
    pub mesh: Handle<Mesh>,
    /// None when the slot's material didn't map; drawn with a placeholder tint then.
    pub material: Option<Handle<RustMaterial>>,
    /// Set when the draw goes through its shader's translated pass (`crate::mat_xlate`).
    pub xlate: Option<Arc<crate::mat_xlate::source::Source>>,
    /// A skinned translated draw's bind pose.
    pub xlate_skin: Option<Arc<crate::mat_xlate::skin::streams::SkinStreams>>,
    /// Stable hash of the Unity material (or slot), for `--placeholder` tints.
    pub tint_key: u64,
    pub shadows: Shadows,
    /// Shown and hidden by a LOD component; starts hidden.
    pub lod_controlled: bool,
    /// Index into `PrefabDef::skins` for a SkinnedMeshRenderer's draws.
    pub skin: Option<usize>,
    /// Why this draw is not spawned at all.
    pub skipped: Option<&'static str>,
}

pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub depth: usize,
    pub local: Transform,
    pub draws: Vec<Draw>,
    /// The GameObject's Unity layer (`m_Layer`).
    pub layer: u32,
    /// What `--tree` prints after the name.
    pub note: String,
}

/// What a LOD level shows: a whole node subtree or one draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Node(usize),
    Draw(usize, usize),
}

pub enum LodKind {
    /// Rust components: level `i` from its distance up to the next one's; empty = nothing drawn.
    Distance(Vec<(f32, Vec<Target>)>),
    /// Unity LODGroup: level `i` while the object's screen-relative height is at least `.0`;
    /// below the last, culled. `size` is the group's local size.
    ScreenHeight {
        size: f32,
        levels: Vec<(f32, Vec<Target>)>,
    },
    /// LODMasterMesh: past `distance`, `replacement` draws and `children` (indices into
    /// `PrefabDef::lods`) are switched off.
    Master {
        distance: f32,
        replacement: Vec<Target>,
        children: Vec<usize>,
    },
}

/// How a component's distances follow the quality convars; formulas in `lod::scale`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scaling {
    /// MeshLOD.
    Mesh,
    /// RendererLOD, floored at its `minDistanceMultiplier`.
    Renderer(f32),
    /// TreeLOD.
    Tree,
    /// MeshCull, LODMasterMesh: the distance only grows.
    Grow,
    /// GameObjectLOD.
    Fixed,
    /// Unity LODGroup: `graphics.lodbias` only.
    Bias,
}

pub struct LodSpec {
    /// The node holding the component; distances are measured from it, plus `offset`.
    pub node: usize,
    pub offset: Vec3,
    pub mode: DistanceMode,
    pub kind: LodKind,
    pub scaling: Scaling,
    /// Script or class, for `--tree`.
    pub source: &'static str,
}

/// A prefab a component instantiates under `node` at runtime (TreeEntity's model, ...).
pub struct Nested {
    pub node: usize,
    pub path: String,
}

#[derive(Default)]
pub struct PrefabDef {
    pub path: String,
    pub nodes: Vec<Node>,
    pub lods: Vec<LodSpec>,
    pub nested: Vec<Nested>,
    pub biomes: Vec<biome::BiomeSwitch>,
    pub skins: Vec<skin::SkinDef>,
    pub animators: Vec<Arc<animator::AnimatorDef>>,
    pub npc_anim: Option<animator::NpcAnim>,
    /// Prefab-space (Bevy) bounds of every spawned draw's mesh AABB.
    pub bounds: Option<(Vec3, Vec3)>,
    pub warnings: Vec<String>,
}

impl PrefabDef {
    pub fn draw_count(&self) -> usize {
        self.nodes
            .iter()
            .flat_map(|n| &n.draws)
            .filter(|d| d.skipped.is_none())
            .count()
    }
}
