//! Prefab collider data: what every placed prefab contributes to physics, baked once per game
//! build from the install's bundles (`bake`), stored as `out/physics/<build>/colliders.bin`
//! (`codec`), and instantiated at a placement's transform.

mod bake;
mod codec;
mod components;
mod names;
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
    /// Local TRS of each GameObject from the root's child down to the collider's own; empty when
    /// the collider sits on the root. The root's TRS is the placement's.
    pub chain: Vec<Trs>,
    pub shape: PartShape,
}

#[derive(Default)]
pub struct ColliderLibrary {
    pub build: String,
    prefabs: HashMap<u32, Vec<Part>>,
    meshes: Vec<Arc<TriMesh>>,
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
        }
    }

    pub fn prefab(&self, id: u32) -> Option<&[Part]> {
        self.prefabs.get(&id).map(Vec::as_slice)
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
        let Some(parts) = self.prefabs.get(&id) else {
            return;
        };
        let root = Trs {
            position,
            rotation: normalize_on_store(rotation),
            scale,
        };
        for part in parts {
            if let Some(geom) = self.place(part, &root) {
                out.push(Collider {
                    geom,
                    layer: part.layer,
                    owner,
                });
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
