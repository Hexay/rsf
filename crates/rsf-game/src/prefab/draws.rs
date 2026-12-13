//! Draws for a renderer's mesh and material slots, and the prefab bounds they grow.

use super::walk::{RendererInfo, Walker};
use super::{Draw, DrawSource, Node, Shadows};
use crate::assets::MeshAt;
use crate::convert;
use bevy::prelude::{Mat4, Vec3};
use fidelity::drawlist::AssetKey;
use rsf_assets::typed::{Aabb, MeshRenderer};
use rsf_assets::{AssetRef, Located, SectionId};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::sync::Arc;

fn hash_of(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

impl Walker<'_> {
    /// The node's base draws for a renderer (MeshRenderer + MeshFilter, or a
    /// SkinnedMeshRenderer when `skinned`): one per material slot that has a submesh. Returns
    /// the mesh it resolved.
    pub(super) fn attach(
        &mut self,
        node: &mut Node,
        rloc: Located<'static>,
        mesh: AssetRef,
        renderer: &MeshRenderer,
        world: Mat4,
        skinned: bool,
    ) -> io::Result<Option<MeshAt>> {
        // `node` is pushed after its components attach.
        let index = self.def.nodes.len();
        let section = rloc.section;
        let shadows = Shadows::from_unity(renderer.cast_shadows);
        let mut info = RendererInfo {
            section,
            materials: renderer.materials.clone(),
            shadows,
            enabled: renderer.enabled,
            mesh: None,
            base_draws: 0,
        };
        self.renderers.insert((section, rloc.object.path_id), index);
        let mesh_at = self.st.db.mesh_at(section, mesh)?;
        if let Some(mesh_at) = mesh_at {
            info.mesh = Some(mesh_at);
            match self.draws_for(section, mesh_at, &renderer.materials, shadows, skinned) {
                Ok((draws, name, aabb)) => {
                    node.note = format!(
                        "{}mesh {name} ({} draws, renderer {})",
                        if skinned { "skinned " } else { "" },
                        draws.len(),
                        if renderer.enabled { "on" } else { "off" }
                    );
                    info.base_draws = draws.len();
                    node.draws = draws;
                    self.grow_bounds(aabb, world);
                }
                Err(e) => self.def.warnings.push(format!("{}: {e}", node.name)),
            }
        } else {
            node.note = format!("[unresolved mesh {mesh:?}]");
        }
        self.infos.insert(index, info);
        Ok(mesh_at)
    }

    /// Draws for a mesh under a renderer's material slots (one per slot that has a submesh);
    /// also the mesh's name and AABB.
    pub(super) fn draws_for(
        &mut self,
        section: SectionId,
        mesh_at: MeshAt,
        materials: &[AssetRef],
        shadows: Shadows,
        skinned: bool,
    ) -> io::Result<(Vec<Draw>, String, Aabb)> {
        let entry = self.st.mesh(mesh_at, skinned)?;
        let db = self.st.db;
        let res = db.res;
        let key = |at: Located<'_>| AssetKey {
            cab: res.name(at.section).to_string(),
            path_id: at.object.path_id,
        };
        let mut draws = Vec::new();
        for (slot, material) in materials.iter().enumerate() {
            let Some(mesh) = entry.submeshes.get(slot) else {
                continue;
            };
            let source = DrawSource {
                mesh: db.mesh_key(mesh_at),
                submesh: slot as u32,
                material: res.resolve(section, *material).ok().flatten().map(key),
            };
            let (mut handle, xlate) = self.st.material(section, *material, true).unzip();
            let mut xlate = xlate.flatten();
            let wants_skin = skinned && xlate.is_some();
            let xlate_skin = if wants_skin { self.st.xlate.skins.streams(db, mesh_at, slot) } else { None };
            if wants_skin && xlate_skin.is_none() {
                (handle, xlate) = (self.st.material(section, *material, false).map(|m| m.0), None);
            }
            // Gotcha: built-in meshes carry effect quads and volumes; the fallback mapping draws those as lit surfaces.
            let lit_effect = matches!(mesh_at, MeshAt::Builtin(_)) && xlate.is_none() && self.st.unported(section, *material);
            draws.push(Draw {
                source: Arc::new(source),
                mesh: mesh.clone(),
                material: handle,
                xlate,
                xlate_skin,
                tint_key: self.material_key(section, *material, slot),
                shadows,
                lod_controlled: false,
                skin: None,
                skipped: lit_effect.then_some("unported shader on a built-in mesh"),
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
