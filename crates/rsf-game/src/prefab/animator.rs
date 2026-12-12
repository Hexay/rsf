//! Animators found by the walk: the controller compiled for the interpreter and every clip it
//! references, loaded when the prefab is (clips are decoded once per asset, `LoadState::clip`),
//! with their channels bound to nodes by path. docs/client/ANIMATION.md.

use super::Node;
use super::walk::Walker;
use rsf_assets::{Located, Value};
use rsf_assets::anim::{Clip, Graph, PathIndex, Property};
use rsf_assets::serialized::CLASS_ANIMATORCONTROLLER;
use rsf_assets::typed::{Animator, AnimatorController, Avatar};
use std::io;
use std::sync::Arc;

/// One controller clip with, per channel, the node it drives (None: this rig lacks the path).
pub struct BoundClip {
    pub clip: Arc<Clip>,
    pub targets: Vec<Option<usize>>,
}

pub struct AnimatorDef {
    pub node: usize,
    pub graph: Arc<Graph>,
    /// Per controller clip index; None when it did not decode.
    pub clips: Vec<Option<BoundClip>>,
    /// Every (node, property) some clip drives: what the pose writes each frame.
    pub driven: Vec<(usize, Property)>,
}

/// The prefab's `NPCAnimController` (Gen2 animals) settings the drivers use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NpcAnim {
    /// 0: `walkSpeed`/`prowlWeight` locomotion; 1: directional `forward`/`right` (not driven).
    pub animator_type: i64,
    /// `walkSpeed` = this x the root's speed (m/s).
    pub walk_speed_multiplier: f32,
}

impl NpcAnim {
    pub fn read(v: &Value<'_>) -> Self {
        let num = |k: &str| v.get(k).and_then(Value::as_f64);        Self {
            animator_type: num("animatorType").map_or(0, |n| n as i64),
            walk_speed_multiplier: num("walkSpeedMultiplier").map_or(1.0, |n| n as f32),
        }
    }
}

/// Node paths relative to `root`, for those under it ("" is `root` itself).
fn paths_under(nodes: &[Node], root: usize) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for i in 0..nodes.len() {
        let (mut names, mut at) = (Vec::new(), Some(i));
        while let Some(n) = at.filter(|&n| n != root) {
            names.push(nodes[n].name.as_str());
            at = nodes[n].parent;
        }
        if at == Some(root) {
            names.reverse();
            out.push((names.join("/"), i));
        }
    }
    out
}

fn resolve_animator(w: &mut Walker<'_>, node: usize, at: Located<'static>) -> io::Result<AnimatorDef> {
    let res = w.st.db.res;
    let a: Animator = res.typed(at).map_err(io::Error::other)?;
    let ctl_at = res
        .resolve(at.section, a.controller)?
        .filter(|c| c.object.class_id == CLASS_ANIMATORCONTROLLER)
        .ok_or_else(|| io::Error::other("no AnimatorController (override controllers: not read)"))?;
    let ctl: AnimatorController = res.typed(ctl_at).map_err(io::Error::other)?;
    let skeleton = match res.resolve(at.section, a.avatar)? {
        Some(av) => res.typed::<Avatar>(av).map_err(io::Error::other)?.skeleton.ids,
        None => Vec::new(),
    };
    let index = PathIndex::new(paths_under(&w.def.nodes, node), &skeleton);
    let mut clips = Vec::with_capacity(ctl.clips.len());
    for r in &ctl.clips {
        let clip = res.resolve(ctl_at.section, *r)?.and_then(|c| w.st.clip(c).ok());
        clips.push(clip.map(|clip| BoundClip {
            targets: clip.channels.iter().map(|c| index.get(c.path)).collect(),
            clip,
        }));
    }
    let lengths = clips.iter().map(|c| c.as_ref().map_or(0.0, |b| b.clip.duration())).collect();
    let mut driven: Vec<(usize, Property)> = clips
        .iter()
        .flatten()
        .flat_map(|b| b.clip.channels.iter().zip(&b.targets))
        .filter_map(|(ch, t)| Some((t.as_ref().copied()?, ch.property)))
        .collect();
    driven.sort_by_key(|&(n, p)| (n, p as u8));
    driven.dedup();
    Ok(AnimatorDef {
        node,
        graph: Arc::new(Graph::from_typed(&ctl, lengths)),
        clips,
        driven,
    })
}

pub(super) fn resolve(w: &mut Walker<'_>) {
    for (node, at) in std::mem::take(&mut w.found_animators) {
        match resolve_animator(w, node, at) {
            Ok(a) => {
                let all = || a.clips.iter().flatten().flat_map(|c| &c.targets);
                let (bound, total) = (all().flatten().count(), all().count());
                let failed = a.clips.iter().filter(|c| c.is_none()).count();
                w.def.nodes[node].note += &format!(
                    " [animator: {} ({} clips, {failed} failed; {bound}/{total} channels bound){}]",
                    a.graph.name,
                    a.clips.len(),
                    w.def.npc_anim.map_or(String::new(), |n| format!("; {n:?}")),
                );
                w.def.animators.push(Arc::new(a));
            }
            Err(e) => {
                let msg = format!("{}: animator: {e}", w.def.nodes[node].name);
                w.def.warnings.push(msg);
            }
        }
    }
}
