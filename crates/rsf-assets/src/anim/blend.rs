//! Blend tree weights: which clips a state plays at the current parameters, and how long its
//! synchronized cycle is.

use super::params::Params;
use crate::typed::BlendNode;

const BLEND_1D: u32 = 0;
const BLEND_DIRECT: u32 = 4;

/// One clip a state plays. Every leaf of a tree shares the state's normalized time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leaf {
    /// Index into the controller's clips.
    pub clip: u32,
    pub weight: f32,
    /// `m_Duration`: the leaf's cycle length as a multiple of its clip's (1 / child time scale).
    pub scale: f32,
}

/// Leaves with a non-zero weight, the tree's weights multiplied down from the root.
pub fn leaves(tree: &[BlendNode], params: &Params, out: &mut Vec<Leaf>) {
    out.clear();
    if !tree.is_empty() {
        walk(tree, 0, 1.0, params, out, tree.len());
    }
}

/// The state's cycle length in seconds: leaf cycle lengths weighted (Unity syncs the leaves).
pub fn cycle_length(leaves: &[Leaf], clip_lengths: &[f32]) -> f32 {
    leaves
        .iter()
        .map(|l| l.weight * l.scale * clip_lengths.get(l.clip as usize).copied().unwrap_or(0.0))
        .sum()
}

fn walk(tree: &[BlendNode], node: usize, w: f32, params: &Params, out: &mut Vec<Leaf>, budget: usize) {
    let Some(n) = tree.get(node).filter(|_| budget > 0) else { return };
    if n.children.is_empty() {
        out.push(Leaf {
            clip: n.clip,
            weight: w,
            scale: n.duration,
        });
        return;
    }
    let mut child = |i: usize, cw: f32| {
        if cw > 0.0
            && let Some(&c) = n.children.get(i)
        {
            walk(tree, c as usize, w * cw, params, out, budget - 1);
        }
    };
    match n.blend_type {
        BLEND_1D => {
            for (i, cw) in weights_1d(&n.thresholds, params.float(n.event)) {
                child(i, cw);
            }
        }
        BLEND_DIRECT => {
            let ws: Vec<f32> = n.direct_events.iter().map(|&e| params.float(e).max(0.0)).collect();
            let sum: f32 = ws.iter().sum();
            let norm = if n.direct_normalized && sum > 0.0 { sum } else { 1.0 };
            for (i, cw) in ws.into_iter().enumerate() {
                child(i, cw / norm);
            }
        }
        // TODO: 2D simple/freeform blending (players, stage D); no animal controller uses it.
        _ => child(0, 1.0),
    }
}

/// The (child, weight) pairs of a 1D node at `v`: the two thresholds around it, linearly,
/// clamped to the ends. Thresholds are ascending (Unity sorts them).
pub fn weights_1d(thresholds: &[f32], v: f32) -> impl Iterator<Item = (usize, f32)> {
    let n = thresholds.len();
    let hi = thresholds.partition_point(|&t| t <= v);
    let pair = match (hi, n) {
        (_, 0) => [(0, 0.0), (0, 0.0)],
        (0, _) => [(0, 1.0), (0, 0.0)],
        (h, n) if h >= n => [(n - 1, 1.0), (0, 0.0)],
        (h, _) => {
            let (a, b) = (thresholds[h - 1], thresholds[h]);
            let f = (v - a) / (b - a);
            [(h - 1, 1.0 - f), (h, f)]
        }
    };
    pair.into_iter().filter(|p| p.1 > 0.0)
}
