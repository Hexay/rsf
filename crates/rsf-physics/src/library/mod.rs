//! Prefab collider data: what every placed prefab contributes to physics, baked once per game
//! build from the install's bundles (`bake`), stored as `out/physics/<build>/` + `LIBRARY_FILE`
//! (`codec`), and instantiated at a placement's transform.

mod actors;
mod bake;
mod bake_io;
mod behaviours;
mod codec;
mod codec_sections;
mod codec_triggers;
mod components;
mod destroy;
pub mod diff;
mod door_groups;
mod door_poses;
mod files;
mod mesh_cache;
mod names;
mod part_bones;
mod place;
mod preprocess;
mod prevent;
mod reroot;
mod roots;
mod scene;
mod stages;
mod target_poses;
mod triggers;
mod walk;
mod walk_gibs;
mod walk_prefab;

pub use actors::{PhysMaterial, PlacedPart, WorldPart};
pub use bake::{BakeInput, BakeReport, bake};
pub use destroy::{DestroyKind, Destroyed, Destroyer, drop_indices, position_seed, seed_value};
pub use door_groups::DoorGroups;
pub use door_poses::{DoorPose, DoorState};
pub use names::read_stringpool;
pub use part_bones::{BUSY_ROOT, CLOSED_ROOT, PartBones};
pub use target_poses::TargetPoses;
pub use triggers::TriggerDestroyer;
pub use scene::{import_scene, map_key};
pub use walk::Skipped;

use std::collections::HashMap;
use std::sync::Arc;

use crate::layers::Layer;
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::mesh::TriMesh;
use crate::shape::{Collider, Owner};

/// The current format's file under `out/physics/<build>/` (format 03 was `colliders.bin`).
pub const LIBRARY_FILE: &str = "colliders5.bin";

/// A Transform's serialized local position, rotation and scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trs {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

/// A collider component's own parameters, in its GameObject's local space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartShape {
    Box {
        center: Vec3,
        size: Vec3,
    },
    Sphere {
        center: Vec3,
        radius: f32,
    },
    /// `direction` 0/1/2 = X/Y/Z, as `CapsuleCollider.direction`.
    Capsule {
        center: Vec3,
        radius: f32,
        height: f32,
        direction: u8,
    },
    /// Index into the library's meshes.
    Mesh {
        mesh: u32,
        convex: bool,
    },
}

/// One enabled, non-trigger collider of a prefab.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub layer: Layer,
    /// `Collider.excludeLayers` (`m_ExcludeLayers.m_Bits`); 0 in pre-03 libraries.
    pub exclude_layers: i32,
    /// Local TRS of each GameObject from the root's child down to the collider's own; empty when
    /// the collider sits on the root. The root's TRS is the placement's.
    pub chain: Vec<Trs>,
    pub shape: PartShape,
}

/// A stage collider with no mesh (`StageCollider.Mesh` null: the collider is disabled).
pub const NO_MESH: u32 = u32::MAX;

#[derive(Default)]
pub struct ColliderLibrary {
    pub build: String,
    prefabs: HashMap<u32, Vec<Part>>,
    meshes: Vec<Arc<TriMesh>>,
    /// Staged prefabs: per destruction stage, the mesh index of each stage collider (`NO_MESH`).
    stages: HashMap<u32, Vec<Vec<u32>>>,
    /// Per prefab, its `TerrainCollisionTrigger` volumes (triggers, not in `prefabs`).
    ignores: HashMap<u32, Vec<Part>>,
    /// Per prefab, its Prevent_Building colliders with their monument names (`prevent`).
    prevent: HashMap<u32, Vec<(Part, String)>>,
    /// Distinct PhysicMaterials; `part_materials` and `WorldPart::material` index it.
    materials: Vec<PhysMaterial>,
    /// Per prefab, each part's material (`actors::NO_MATERIAL`: the default one).
    part_materials: HashMap<u32, Vec<u16>>,
    /// Colliders made at world generation, not from a prefab (`scene::import_scene`).
    world: Vec<WorldPart>,
    /// Per prefab, its `RandomDestroy`/`DestroyIfInMonumentNoBuildZone` components (`destroy`).
    destroyers: HashMap<u32, Vec<destroy::Destroyer>>,
    /// `World.Seed` by `map_key`, for the maps the bake was given.
    seeds: HashMap<u64, u32>,
    /// Per prefab, each part's `reroot_level` (only prefabs with a nonzero one).
    reroots: HashMap<u32, Vec<u8>>,
    /// Trigger colliders, from the `.trig` sidecar (`triggers`).
    triggers: triggers::Triggers,
    /// Non-unit prefab root scales, from the `.root` sidecar (`roots`).
    root_scales: HashMap<u32, Vec3>,
    /// Door collider groups, from the `.door` sidecar (`door_groups`).
    doors: HashMap<u32, door_groups::DoorGroups>,
    /// Bone parts, from the `.bone` sidecar (`part_bones`).
    bones: HashMap<u32, part_bones::PartBones>,
    /// Reactive target poses, from the `.targ` sidecar (`target_poses`).
    targets: HashMap<u32, target_poses::TargetPoses>,
}

impl ColliderLibrary {
    pub fn new(
        build: String,
        prefabs: HashMap<u32, Vec<Part>>,
        meshes: Vec<Arc<TriMesh>>,
    ) -> ColliderLibrary {
        ColliderLibrary { build, prefabs, meshes, ..ColliderLibrary::default() }
    }

    /// Destruction stages of a staged prefab (empty for others).
    pub fn stages(&self, id: u32) -> &[Vec<u32>] {
        self.stages.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn prefab(&self, id: u32) -> Option<&[Part]> {
        self.prefabs.get(&id).map(Vec::as_slice)
    }

    /// Replaces prefab `id`'s parts (fixtures).
    pub fn insert_prefab(&mut self, id: u32, parts: Vec<Part>) {
        self.prefabs.insert(id, parts);
    }

    /// Whether any collider of prefab `id` has an `excludeLayers` bit.
    pub fn has_excludes(&self, id: u32) -> bool {
        self.prefab(id).into_iter().flatten().any(|p| p.exclude_layers != 0)
    }

    /// Whether every collider of prefab `id` on `layer` excludes all of `layers`
    /// (`Collider.excludeLayers`); false when it has none there.
    pub fn excludes(&self, id: u32, layer: Layer, layers: i32) -> bool {
        let mut on_layer = self.prefab(id).into_iter().flatten().filter(|p| p.layer == layer).peekable();
        on_layer.peek().is_some() && on_layer.all(|p| p.exclude_layers & layers == layers)
    }

    pub fn prefab_count(&self) -> usize {
        self.prefabs.len()
    }

    pub fn meshes(&self) -> &[Arc<TriMesh>] {
        &self.meshes
    }

    /// Prefab `id`'s colliders as `GameManager.CreatePrefab(path, position, rotation, scale)` would
    /// place them: the stored rotation goes through the Transform's store-normalise, `scale`
    /// replaces the root's `localScale`. `rotation` is the `Quaternion.Euler` of a `.map` placement
    /// (`math::unity::euler`) or an entity's rotation.
    pub fn instantiate(
        &self,
        id: u32,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        owner: Owner,
        out: &mut Vec<Collider>,
    ) {
        self.instantiate_stage(id, position, rotation, scale, owner, 0, out);
    }

    /// `instantiate` at destruction `stage`: port of StagedResourceEntity.UpdateStage — each
    /// MeshCollider holding stage 0's collider `i` mesh takes stage `stage`'s collider `i`
    /// (disabled when that has none or there are fewer).
    #[allow(clippy::too_many_arguments)]
    pub fn instantiate_stage(
        &self,
        id: u32,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        owner: Owner,
        stage: usize,
        out: &mut Vec<Collider>,
    ) {
        self.instantiate_parts(id, position, rotation, scale, (owner, None), stage, out, None);
    }

    /// `instantiate` that also pushes each placed collider's `excludeLayers` to `excludes`, in
    /// step with `out` (map statics, which have no entity to look them up by).
    pub fn instantiate_static(
        &self,
        id: u32,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        out: &mut Vec<Collider>,
        excludes: &mut Vec<i32>,
    ) {
        self.instantiate_parts(id, position, rotation, scale, (0, None), 0, out, Some(excludes));
    }

    #[allow(clippy::too_many_arguments)]
    fn instantiate_parts(
        &self,
        id: u32,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        (owner, body): (Owner, Option<place::Form>),
        stage: usize,
        out: &mut Vec<Collider>,
        mut excludes: Option<&mut Vec<i32>>,
    ) {
        let Some(parts) = self.prefabs.get(&id) else {
            return;
        };
        let root = Trs {
            position,
            rotation: normalize_on_store(rotation),
            scale,
        };
        let form = match (body, owner) {
            (Some(form), _) => form,
            (None, 0) => place::Form::Static,
            _ => place::Form::Entity,
        };
        let stages = self.stages(id);
        let swap = |mesh: u32| -> Option<u32> {
            let (Some(first), Some(now)) = (stages.first(), stages.get(stage)) else {
                return Some(mesh);
            };
            match first.iter().position(|&m| m == mesh && m != NO_MESH) {
                Some(i) => now.get(i).copied().filter(|&m| m != NO_MESH),
                None => Some(mesh),
            }
        };
        for (i, part) in parts.iter().enumerate() {
            let swapped;
            let part = match part.shape {
                PartShape::Mesh { mesh, convex } if stage > 0 => {
                    let Some(mesh) = swap(mesh) else { continue };
                    swapped = Part {
                        shape: PartShape::Mesh { mesh, convex },
                        ..part.clone()
                    };
                    &swapped
                }
                _ => part,
            };
            let rerooted = if form == place::Form::Static { self.rerooted(id, i, part, &root) } else { None };
            let (part, at) = rerooted.as_ref().map_or((part, &root), |(p, r)| (p, r));            if let Some(geom) = place::place(&self.meshes, part, at, None, form) {
                out.push(Collider {
                    geom,
                    layer: part.layer,
                    owner,
                });
                if let Some(x) = excludes.as_deref_mut() {
                    x.push(part.exclude_layers);
                }
            }
        }
    }

    /// One part under `root` (a caller that poses the part's chain itself); `primitive` overrides
    /// a primitive's scale. `None` for a mesh index outside the library.
    pub fn place_part(&self, part: &Part, root: &Trs, primitive: Option<Vec3>) -> Option<crate::shape::Geom> {
        place::place(&self.meshes, part, root, primitive, place::Form::Entity)
    }

    /// `Transform.lossyScale` of one part under `root`.
    pub fn part_scale(&self, part: &Part, root: &Trs) -> Vec3 {
        place::engine_scale(part, root)
    }
}
