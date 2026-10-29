//! Walks a prefab's GameObject -> Transform tree through the resolver into a [`PrefabDef`]:
//! nodes with Bevy local transforms, one draw per MeshFilter + MeshRenderer submesh, and the
//! LOD and nested-prefab components found on the way (resolved by `lods`).

use super::{Node, PrefabDef, Shadows, biome, lods};
use crate::convert;
use crate::load::state::LoadState;
use bevy::prelude::{Mat4, Transform};
use rsf_assets::lod::Lod;
use rsf_assets::serialized::{
    CLASS_LODGROUP, CLASS_MESHFILTER, CLASS_MESHRENDERER, CLASS_MONOBEHAVIOUR, CLASS_TRANSFORM,
};
use rsf_assets::typed::{GameObject, MeshFilter, MeshRenderer, Transform as UnityTransform};
use rsf_assets::{AssetRef, Located, SectionId};
use std::collections::{HashMap, HashSet};
use std::io;

pub struct WalkOptions {
    /// Draw every renderer: LOD components, inactive GameObjects and disabled renderers ignored.
    pub everything: bool,
}

/// An object's identity across the library.
pub(super) type Key = (SectionId, i64);

/// A node's MeshRenderer, kept so LOD components can add or control its draws.
pub(super) struct RendererInfo {
    pub section: SectionId,
    pub materials: Vec<AssetRef>,
    pub shadows: Shadows,
    pub enabled: bool,
    /// The MeshFilter's mesh; its draws are the node's first `base_draws`.
    pub mesh: Option<Key>,
    pub base_draws: usize,
}

/// A LOD component as found, before its references are resolved.
pub(super) struct FoundLod {
    pub key: Key,
    pub node: usize,
    pub section: SectionId,
    pub lod: Lod,
}

pub(super) struct Walker<'s> {
    pub st: &'s mut LoadState,
    pub def: PrefabDef,
    pub everything: bool,
    pub renderers: HashMap<Key, usize>,
    pub infos: HashMap<usize, RendererInfo>,
    pub gameobjects: HashMap<Key, usize>,
    pub found: Vec<FoundLod>,
    /// Per node: it or an ancestor is named `*LOD<n>` with n > 0.
    pub lod_suffix: Vec<bool>,
    /// `BiomeVisuals` variants: walked even when inactive (`biome`).
    pub variant_gos: HashSet<Key>,
    pub active_gos: HashSet<Key>,
    pub found_biomes: Vec<biome::FoundBiome>,
}

/// `foo_LOD2` / `LOD2` -> 2: the fallback when no LOD component claims a renderer.
pub fn lod_level(name: &str) -> Option<u32> {
    let at = name.to_ascii_lowercase().rfind("lod")?;
    name[at + 3..].parse().ok()
}

/// Reads the hierarchy under `root` (a GameObject), naming every mesh, material and texture it
/// draws in `st` (whose job queue grows accordingly).
pub fn build(
    st: &mut LoadState,
    path: &str,
    root: Located<'static>,
    opts: WalkOptions,
) -> PrefabDef {
    let mut w = Walker {
        st,
        def: PrefabDef {
            path: path.to_string(),
            ..PrefabDef::default()
        },
        everything: opts.everything,
        renderers: HashMap::new(),
        infos: HashMap::new(),
        gameobjects: HashMap::new(),
        found: Vec::new(),
        lod_suffix: Vec::new(),
        variant_gos: HashSet::new(),
        active_gos: HashSet::new(),
        found_biomes: Vec::new(),
    };
    let mut stack = vec![(
        root.section,
        root.object.path_id,
        None,
        0usize,
        Mat4::IDENTITY,
    )];
    while let Some((section, path_id, parent, depth, parent_world)) = stack.pop() {
        let go = match w.st.db.res.object(section, path_id) {
            Ok(Some(go)) => go,
            Ok(None) => continue,
            Err(e) => {
                w.def.warnings.push(format!("gameobject {path_id}: {e}"));
                continue;
            }
        };
        let at = Located {
            section,
            object: go,
        };
        match w.visit(at, parent, depth, parent_world) {
            Ok((children, world)) => {
                let index = w.def.nodes.len() - 1;
                for child in children.into_iter().rev() {
                    stack.push((section, child, Some(index), depth + 1, world));
                }
            }
            Err(e) => w.def.warnings.push(format!("gameobject {path_id}: {e}")),
        }
    }
    lods::resolve(&mut w);
    if !w.everything {
        biome::resolve(&mut w);
    }
    w.def
}

impl Walker<'_> {
    /// Adds one GameObject as a node; returns its child GameObject path ids and world matrix.
    fn visit(
        &mut self,
        at: Located<'static>,
        parent: Option<usize>,
        depth: usize,
        parent_world: Mat4,
    ) -> io::Result<(Vec<i64>, Mat4)> {
        let res = self.st.db.res;
        let go: GameObject = res.typed(at).map_err(io::Error::other)?;
        let index = self.def.nodes.len();
        self.gameobjects
            .insert((at.section, at.object.path_id), index);
        let mut node = Node {
            name: go.name.to_string(),
            parent,
            depth,
            local: Transform::IDENTITY,
            draws: Vec::new(),
            layer: go.layer,
            note: String::new(),
        };
        let inherited = parent.is_some_and(|p| self.lod_suffix[p]);
        self.lod_suffix
            .push(inherited || lod_level(&node.name).is_some_and(|l| l > 0));
        let (mut transform, mut filter, mut renderer) = (None, None, None);
        let mut others = Vec::new();
        // From here on errors are warnings: the node index is already handed out.
        for c in &go.components {
            let loc = match res.resolve(at.section, *c) {
                Ok(Some(loc)) => loc,
                Ok(None) => continue,
                Err(e) => {
                    self.def.warnings.push(format!("{}: {e}", node.name));
                    continue;
                }
            };
            match loc.object.class_id {
                CLASS_TRANSFORM => transform = Some(res.typed::<UnityTransform>(loc)),
                CLASS_MESHFILTER => filter = Some(res.typed::<MeshFilter>(loc)),
                CLASS_MESHRENDERER => renderer = Some((loc, res.typed::<MeshRenderer>(loc))),
                CLASS_MONOBEHAVIOUR | CLASS_LODGROUP => others.push(loc),
                _ => {}
            }
        }
        let transform = transform.and_then(|t| {
            t.map_err(|e| self.def.warnings.push(format!("{}: {e}", node.name)))
                .ok()
        });
        if let Some(t) = &transform {
            node.local = convert::transform(t.local_position, t.local_rotation, t.local_scale);
        }
        let world = parent_world * node.local.to_matrix();
        let key = (at.section, at.object.path_id);
        if go.is_active {
            self.active_gos.insert(key);
        }
        // AssetScene prefab roots are stored inactive; the game activates them on spawn.
        if !go.is_active && depth > 0 && !self.everything && !self.variant_gos.contains(&key) {
            node.note = "[skipped: inactive]".into();
            self.def.nodes.push(node);
            return Ok((Vec::new(), world));
        }
        for loc in others {
            if loc.object.class_id == CLASS_LODGROUP {
                self.record_lod_group(loc, index);
            } else {
                self.record_behaviour(loc, index);
            }
        }
        if let (Some(f), Some((rloc, r))) = (filter, renderer) {
            match (f, r) {
                (Ok(f), Ok(r)) => {
                    if let Err(e) = self.attach(&mut node, index, rloc, &f, &r, world) {
                        self.def.warnings.push(format!("{}: {e}", node.name));
                    }
                }
                (Err(e), _) | (_, Err(e)) => self.def.warnings.push(format!("{}: {e}", node.name)),
            }
        }
        self.def.nodes.push(node);

        let mut children = Vec::new();
        for c in transform.iter().flat_map(|t| &t.children) {
            let Some(child) = res.resolve(at.section, *c)? else {
                continue;
            };
            let child: UnityTransform = res.typed(child).map_err(io::Error::other)?;
            if child.game_object.file_id == 0 {
                children.push(child.game_object.path_id);
            }
        }
        Ok((children, world))
    }

    /// The node's base draws: one per material slot that has a submesh.
    fn attach(
        &mut self,
        node: &mut Node,
        index: usize,
        rloc: Located<'static>,
        filter: &MeshFilter,
        renderer: &MeshRenderer,
        world: Mat4,
    ) -> io::Result<()> {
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
        if let Some(mesh_at) = self.st.db.res.resolve(section, filter.mesh)? {
            info.mesh = Some((mesh_at.section, mesh_at.object.path_id));
            match self.draws_for(section, mesh_at, &renderer.materials, shadows) {
                Ok((draws, name, aabb)) => {
                    node.note = format!(
                        "mesh {name} ({} draws, renderer {})",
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
            node.note = format!("[unresolved mesh {:?}]", filter.mesh);
        }
        self.infos.insert(index, info);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::lod_level;

    #[test]
    fn lod_suffixes() {
        assert_eq!(lod_level("LOD0"), Some(0));
        assert_eq!(lod_level("box_LOD2"), Some(2));
        assert_eq!(lod_level("Wall_lod1"), Some(1));
        assert_eq!(lod_level("lodge"), None);
        assert_eq!(lod_level("door"), None);
    }
}
