//! What the engine holds per collider, for a rigid-body simulation of the static scene
//! (crates/rsf-physx): each collider GameObject's world transform and `lossyScale`, its part and
//! its PhysicMaterial; plus the world-generation colliders that no prefab holds.

use super::{ColliderLibrary, Part, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::shape::Geom;

/// A part's material when it has none of its own (the project default: "Generic").
pub const NO_MATERIAL: u16 = u16::MAX;

/// `PhysicMaterial` values; combine modes as `PhysicsMaterialCombine` (0 Average, 1 Minimum,
/// 2 Multiply, 3 Maximum).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysMaterial {
    pub static_friction: f32,
    pub dynamic_friction: f32,
    pub bounciness: f32,
    pub friction_combine: u8,
    pub bounce_combine: u8,
}

impl PhysMaterial {
    pub(super) fn key(&self) -> [u32; 5] {
        [
            self.static_friction.to_bits(),
            self.dynamic_friction.to_bits(),
            self.bounciness.to_bits(),
            u32::from(self.friction_combine),
            u32::from(self.bounce_combine),
        ]
    }
}

/// A collider made at world generation (`GenerateRoadMeshes`, `GenerateRailMeshes`,
/// `GenerateRiverMeshes`): `root` is its GameObject's world transform, `part.chain` is empty.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldPart {
    /// The world it was dumped from (`scene::map_key`).
    pub map: u64,
    /// The GameObject's hierarchy path (`Road_0/Road_Mesh`).
    pub name: String,
    pub root: Trs,
    pub part: Part,
    pub material: u16,
}

/// One placed collider as the engine holds it.
pub struct PlacedPart<'a> {
    pub position: Vec3,
    pub rotation: Quat,
    /// `Transform.lossyScale`.
    pub lossy: Vec3,
    pub part: &'a Part,
    pub material: Option<PhysMaterial>,
    /// The same collider as the query world places it (bounds, mesh).
    pub geom: Geom,
}

impl ColliderLibrary {
    pub fn materials(&self) -> &[PhysMaterial] {
        &self.materials
    }

    fn material_at(&self, index: u16) -> Option<PhysMaterial> {
        self.materials.get(usize::from(index)).copied()
    }

    /// The PhysicMaterial of prefab `id`'s part `part`; `None` = the default material.
    pub fn part_material(&self, id: u32, part: usize) -> Option<PhysMaterial> {
        self.material_at(*self.part_materials.get(&id)?.get(part)?)
    }

    pub fn world_parts(&self) -> &[WorldPart] {
        &self.world
    }

    /// Prefab `id`'s colliders at a placement, as `instantiate` places them (stage 0).
    pub fn placed_parts(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3) -> Vec<PlacedPart<'_>> {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        let parts = self.prefab(id).unwrap_or_default();
        (0..parts.len())
            .filter_map(|i| {
                let rerooted = self.rerooted(id, i, &parts[i], &root);
                let (part, at) = rerooted.as_ref().map_or((&parts[i], &root), |(p, r)| (p, r));
                self.placed(&parts[i], part, at, self.part_material(id, i))
            })
            .collect()
    }

    /// World `map`'s generated colliders as map statics (owner 0, no `excludeLayers`).
    pub fn instantiate_world(&self, map: u64, out: &mut Vec<crate::shape::Collider>, excludes: &mut Vec<i32>) -> Vec<&str> {
        let mut names = Vec::new();
        for w in self.world.iter().filter(|w| w.map == map) {
            if let Some(geom) = place::place(&self.meshes, &w.part, &w.root, None, place::Form::Static) {
                out.push(crate::shape::Collider { geom, layer: w.part.layer, owner: 0, px: None });
                excludes.push(0);
                names.push(w.name.as_str());
            }
        }
        names
    }

    /// World `map`'s generated colliders, placed.
    pub fn placed_world(&self, map: u64) -> Vec<PlacedPart<'_>> {
        self.world.iter().filter(|w| w.map == map).filter_map(|w| self.placed(&w.part, &w.part, &w.root, self.material_at(w.material))).collect()
    }

    /// Prefab `id`'s trigger colliders at a placement (`triggers` order), as `placed_parts`.
    pub fn placed_triggers(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3) -> Vec<PlacedPart<'_>> {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        self.triggers(id).iter().filter_map(|p| self.placed_in(&self.triggers.meshes, p, p, &root, None)).collect()
    }

    /// `stored` placed as `part` (itself, or re-rooted: `reroot`) under `root`.
    fn placed<'a>(&'a self, stored: &'a Part, part: &Part, root: &Trs, material: Option<PhysMaterial>) -> Option<PlacedPart<'a>> {
        self.placed_in(&self.meshes, stored, part, root, material)
    }

    /// `placed` as if its part were `posed` (a GameObject on its chain has turned since the prefab), under `root`.
    pub fn placed_as<'a>(&'a self, placed: &PlacedPart<'a>, posed: &Part, root: &Trs, trigger: bool) -> Option<PlacedPart<'a>> {
        let meshes = if trigger { &self.triggers.meshes } else { &self.meshes };
        self.placed_in(meshes, placed.part, posed, root, placed.material)
    }

    pub(super) fn placed_in<'a>(&'a self, meshes: &[std::sync::Arc<crate::mesh::TriMesh>], stored: &'a Part, part: &Part, root: &Trs, material: Option<PhysMaterial>) -> Option<PlacedPart<'a>> {
        let geom = place::place(meshes, part, root, None, place::Form::Static)?;
        let (position, rotation, lossy) = place::transform(part, root);
        Some(PlacedPart { position, rotation, lossy, part: stored, material, geom })
    }
}
