//! Spawn-time half of skinning: `SkinnedMesh` on each skinned draw (joints = the prefab's bone
//! node entities) and an [`AnimatorPlayer`] (plus its drivers) on each Animator node.

use super::{AnimatorPlayer, locomotion};
use crate::prefab::PrefabDef;
use rsf_assets::anim::Animator;
use bevy::ecs::system::SystemParam;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use std::collections::HashMap;

/// Inverse bind poses per (prefab path, skin index), shared by every instance.
#[derive(Resource, Default)]
pub struct SkinCache(HashMap<(String, usize), Handle<SkinnedMeshInverseBindposes>>);

#[derive(SystemParam)]
pub struct SkinSpawner<'w> {
    cache: ResMut<'w, SkinCache>,
    bindposes: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
}

impl SkinSpawner<'_> {
    /// `root`: the instance root; `nodes`/`draws`: the instance's entities per def node and
    /// node draw; `animate` adds the Animator players.
    pub fn attach(
        &mut self,
        c: &mut Commands,
        def: &PrefabDef,
        root: Entity,
        nodes: &[Entity],
        draws: &[Vec<Option<Entity>>],
        animate: bool,
    ) {
        for (i, skin) in def.skins.iter().enumerate() {
            if skin.joints.is_empty() {
                continue;
            }
            let handle = self
                .cache
                .0
                .entry((def.path.clone(), i))
                .or_insert_with(|| self.bindposes.add(skin.inverse_bindposes.clone()))
                .clone();
            let joints: Vec<Entity> = skin.joints.iter().map(|&j| nodes[j]).collect();
            let node = &def.nodes[skin.node];
            for (d, e) in node.draws.iter().zip(&draws[skin.node]) {
                if let (Some(e), Some(_)) = (e, d.skin.filter(|&s| s == i)) {
                    c.entity(*e).insert(SkinnedMesh {
                        inverse_bindposes: handle.clone(),
                        joints: joints.clone(),
                    });
                }
            }
        }
        for a in def.animators.iter().filter(|_| animate) {
            let mut bones = vec![None; def.nodes.len()];
            for &(n, _) in &a.driven {
                bones[n] = Some((nodes[n], def.nodes[n].local));
            }
            let mut e = c.entity(nodes[a.node]);
            e.insert(AnimatorPlayer {
                def: a.clone(),
                anim: Animator::new(a.graph.clone()),
                bones,
                root,
            });
            let walks = a.graph.params.iter().any(|p| p.0 == locomotion::WALK_SPEED);
            if let Some(npc) = def.npc_anim.filter(|n| n.animator_type == 0 && walks) {
                e.insert(locomotion::Locomotion::new(npc.walk_speed_multiplier));
            }
        }
    }
}
