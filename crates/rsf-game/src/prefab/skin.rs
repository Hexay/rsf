//! SkinnedMeshRenderers found by the walk: bones resolved to nodes with Bevy-space inverse bind
//! poses (Animators: `animator`). docs/client/ANIMATION.md.

use super::Node;
use super::walk::Walker;
use crate::convert;
use bevy::prelude::Mat4;
use rsf_assets::typed::{SkinnedMeshRenderer, Transform as UnityTransform};
use rsf_assets::{AssetRef, Located, SectionId};
use std::io;

/// Bevy's `MAX_JOINTS`: a skin with more bones than this can't be uploaded.
const MAX_JOINTS: usize = 256;

pub struct SkinDef {
    /// The SkinnedMeshRenderer's node.
    pub node: usize,
    /// Bone nodes in bind-pose order.
    pub joints: Vec<usize>,
    pub inverse_bindposes: Vec<Mat4>,
}

/// A SkinnedMeshRenderer as found: `PrefabDef::skins[i]` is resolved from `found_skins[i]`.
pub struct FoundSkin {
    node: usize,
    section: SectionId,
    bones: Vec<AssetRef>,
    bind_poses: Vec<[f32; 16]>,
}

impl Walker<'_> {
    /// Draws the SkinnedMeshRenderer like a MeshRenderer, with joint attributes, and records
    /// its bones for [`resolve`].
    pub(super) fn attach_skinned(
        &mut self,
        node: &mut Node,
        at: Located<'static>,
        smr: SkinnedMeshRenderer,
        world: Mat4,
    ) {
        let mesh_at = match self.attach(node, at, smr.mesh, &smr.renderer, world, true) {
            Ok(Some(m)) => m,
            Ok(None) => return,
            Err(e) => return self.def.warnings.push(format!("{}: {e}", node.name)),
        };
        let Ok(entry) = self.st.mesh(mesh_at, true) else {
            return;
        };
        let skin = self.found_skins.len();
        node.draws.iter_mut().for_each(|d| d.skin = Some(skin));
        self.found_skins.push(FoundSkin {
            node: self.def.nodes.len(),
            section: at.section,
            bones: smr.bones,
            bind_poses: entry.bind_poses.clone(),
        });
    }
}

fn bone_node(w: &Walker<'_>, section: SectionId, bone: AssetRef) -> io::Result<Option<usize>> {
    let res = w.st.db.res;
    let Some(t_at) = res.resolve(section, bone)? else {
        return Ok(None);
    };
    let t: UnityTransform = res.typed(t_at).map_err(io::Error::other)?;
    let go = res.resolve(t_at.section, t.game_object)?;
    Ok(go.and_then(|g| w.gameobjects.get(&(g.section, g.object.path_id)).copied()))
}

fn resolve_skin(w: &Walker<'_>, f: &FoundSkin) -> Result<SkinDef, String> {
    if f.bones.len() > MAX_JOINTS || f.bones.len() != f.bind_poses.len() {
        return Err(format!(
            "{} bones, {} bind poses (max {MAX_JOINTS})",
            f.bones.len(),
            f.bind_poses.len()
        ));
    }
    let joints = f
        .bones
        .iter()
        .map(|b| match bone_node(w, f.section, *b) {
            Ok(Some(n)) => Ok(n),
            Ok(None) => Err(format!("bone {} is not in the prefab", b.path_id)),
            Err(e) => Err(e.to_string()),
        })
        .collect::<Result<_, _>>()?;
    Ok(SkinDef {
        node: f.node,
        joints,
        inverse_bindposes: f.bind_poses.iter().map(|m| convert::matrix(*m)).collect(),
    })
}

pub(super) fn resolve(w: &mut Walker<'_>) {
    let found = std::mem::take(&mut w.found_skins);
    for f in &found {
        let skin = resolve_skin(w, f).unwrap_or_else(|e| {
            w.def.warnings.push(format!("{}: skin not bound: {e}", w.def.nodes[f.node].name));
            for d in &mut w.def.nodes[f.node].draws {
                d.skipped = Some("skin not bound");
            }
            SkinDef {
                node: f.node,
                joints: Vec::new(),
                inverse_bindposes: Vec::new(),
            }
        });
        w.def.skins.push(skin);
    }
    super::animator::resolve(w);
}
