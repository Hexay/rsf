//! Prefab collider data: what every placed prefab contributes to physics, baked once per game
//! build from the install's bundles (`bake`), stored as `out/physics/<build>/colliders.bin`
//! (`codec`), and instantiated at a placement's transform.

mod bake;
mod codec;
mod components;
mod names;
mod stages;
mod walk;

pub use bake::{BakeInput, BakeReport, bake};
pub use names::read_stringpool;
pub use walk::Skipped;

use std::collections::HashMap;
use std::sync::Arc;

use crate::layers::Layer;
use crate::math::unity::{normalize_on_store, transform_point_native};
use crate::math::{Quat, Vec3, v3};
use crate::mesh::TriMesh;
use crate::narrow::gjk::Obb;
use crate::shape::{Collider, Geom, Owner};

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
}

impl ColliderLibrary {
    pub fn new(
        build: String,
        prefabs: HashMap<u32, Vec<Part>>,
        meshes: Vec<Arc<TriMesh>>,
    ) -> ColliderLibrary {
        ColliderLibrary {
            build,
            prefabs,
            meshes,
            stages: HashMap::new(),
        }
    }

    /// Destruction stages of a staged prefab (empty for others).
    pub fn stages(&self, id: u32) -> &[Vec<u32>] {
        self.stages.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn prefab(&self, id: u32) -> Option<&[Part]> {
        self.prefabs.get(&id).map(Vec::as_slice)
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

    pub fn load(path: &std::path::Path) -> std::io::Result<ColliderLibrary> {
        codec::decode(&std::fs::read(path)?)
    }

    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, codec::encode(self))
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
        self.instantiate_parts(id, position, rotation, scale, owner, stage, out, None);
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
        self.instantiate_parts(id, position, rotation, scale, 0, 0, out, Some(excludes));
    }

    #[allow(clippy::too_many_arguments)]
    fn instantiate_parts(
        &self,
        id: u32,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        owner: Owner,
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
        for part in parts {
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
            if let Some(geom) = self.place(part, &root) {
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

    fn place(&self, part: &Part, root: &Trs) -> Option<Geom> {
        // Child-upward, as Transform.position / .rotation walk the hierarchy natively.
        let levels: Vec<&Trs> = std::iter::once(root).chain(part.chain.iter()).collect();
        let (mut p, mut q) = (Vec3::ZERO, Quat::IDENTITY);
        let mut lossy = Vec3::ONE;
        for (k, level) in levels.iter().enumerate().rev() {
            if k == levels.len() - 1 {
                (p, q) = (level.position, level.rotation);
            } else {
                p = transform_point_native(level.rotation, level.position, level.scale, p);
                q = level.rotation.mul_native(q);
            }
            // lossyScale ignores the shear a rotated child under a non-uniform parent has.
            lossy = lossy.mul_elem(level.scale);
        }
        let offset = |center: Vec3| p + q.rotate(center.mul_elem(lossy));
        let s = lossy.abs();
        Some(match part.shape {
            PartShape::Box { center, size } => Geom::Box(Obb {
                center: offset(center),
                rotation: q,
                half: size.mul_elem(s) * 0.5,
            }),
            PartShape::Sphere { center, radius } => Geom::Sphere {
                center: offset(center),
                radius: radius * s.max_element(),
            },
            PartShape::Capsule {
                center,
                radius,
                height,
                direction,
            } => {
                let (axis, along, across) = match direction {
                    0 => (v3(1.0, 0.0, 0.0), s.x, s.y.max(s.z)),
                    1 => (v3(0.0, 1.0, 0.0), s.y, s.x.max(s.z)),
                    _ => (v3(0.0, 0.0, 1.0), s.z, s.x.max(s.y)),
                };
                let r = radius * across;
                let half = (height * along * 0.5 - r).max(0.0);
                let (c, a) = (offset(center), q.rotate(axis) * half);
                Geom::Capsule {
                    a: c - a,
                    b: c + a,
                    radius: r,
                }
            }
            PartShape::Mesh { mesh, convex } => Geom::Mesh {
                mesh: self.meshes.get(mesh as usize)?.clone(),
                position: p,
                rotation: q,
                scale: lossy,
                convex,
            },
        })
    }
}
