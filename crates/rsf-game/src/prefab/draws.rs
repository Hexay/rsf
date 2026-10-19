//! Draws for a renderer's mesh and material slots, and the prefab bounds they grow.

use super::walk::Walker;
use super::{Draw, Shadows};
use crate::convert;
use bevy::prelude::{Mat4, Vec3};
use rsf_assets::typed::Aabb;
use rsf_assets::{AssetRef, Located, SectionId};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;

fn hash_of(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

impl Walker<'_> {
    /// Draws for a mesh under a renderer's material slots (one per slot that has a submesh);
    /// also the mesh's name and AABB.
    pub(super) fn draws_for(
        &mut self,
        section: SectionId,
        mesh_at: Located<'static>,
        materials: &[AssetRef],
        shadows: Shadows,
    ) -> io::Result<(Vec<Draw>, String, Aabb)> {
        let entry = self.st.mesh(mesh_at)?;
        let mut draws = Vec::new();
        for (slot, material) in materials.iter().enumerate() {
            let Some(mesh) = entry.submeshes.get(slot) else {
                continue;
            };
            draws.push(Draw {
                mesh: mesh.clone(),
                material: self.st.material(section, *material),
                tint_key: self.material_key(section, *material, slot),
                shadows,
                lod_controlled: false,
                skipped: None,
            });
        }
        Ok((draws, entry.name.clone(), entry.aabb))
    }

    /// Adds the 8 corners of a Unity-space AABB, mirrored and placed by `world`.
    pub(super) fn grow_bounds(&mut self, aabb: Aabb, world: Mat4) {
        let c = Vec3::from_array(convert::position(aabb.center));
        let e = Vec3::from_array(aabb.extent);
        for i in 0..8 {
            let s = Vec3::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            );
            let p = world.transform_point3(c + e * s);
            let b = self.def.bounds.get_or_insert((p, p));
            *b = (b.0.min(p), b.1.max(p));
        }
    }

    fn material_key(&self, section: SectionId, material: AssetRef, slot: usize) -> u64 {
        let res = self.st.db.res;
        match res.resolve(section, material) {
            Ok(Some(m)) => hash_of((res.name(m.section), m.object.path_id)),
            _ => hash_of(slot),
        }
    }
}
