//! A library prefab's colliders placed at a transform (`ColliderLibrary::instantiate*`).

use super::{ColliderLibrary, NO_MESH, Part, PartShape, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::shape::{Collider, Owner};

impl ColliderLibrary {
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
    pub(super) fn instantiate_parts(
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
            let (part, at) = rerooted.as_ref().map_or((part, &root), |(p, r)| (p, r));
            let placed = if form == place::Form::Entity {
                place::entity(&self.meshes, part, at, None)
            } else {
                place::place(&self.meshes, part, at, None, form).map(|g| (g, None))
            };
            if let Some((geom, px)) = placed {
                out.push(Collider { geom, layer: part.layer, owner, px });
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
