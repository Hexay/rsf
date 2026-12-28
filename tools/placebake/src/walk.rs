//! One prefab's GameObject hierarchy in pre-order (`GetComponentsInChildren` order), each node with
//! its root-space pose — `PrefabAttribute.worldPosition/worldRotation` are `transform.position/
//! rotation` of the preprocessed prefab — and its MonoBehaviours by script name.

use std::io;

use rsf_assets::behaviour;
use rsf_assets::serialized::{CLASS_MONOBEHAVIOUR, CLASS_TRANSFORM};
use rsf_assets::typed::{GameObject, Transform};
use rsf_assets::{Located, Resolver};

#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub pos: [f32; 3],
    /// x, y, z, w.
    pub rot: [f32; 4],
    pub scale: [f32; 3],
}

pub struct Node<'r> {
    pub depth: usize,
    pub parent: Option<usize>,
    pub layer: u32,
    pub pose: Pose,
    /// `transform.localPosition` / `localRotation`.
    pub local: Pose,
    pub behaviours: Vec<(String, Located<'r>)>,
    pub transform: Option<Located<'r>>,
}

fn mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by + ay * bw + az * bx - ax * bz,
        aw * bz + az * bw + ax * by - ay * bx,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

impl Pose {
    fn child(&self, t: &Transform) -> Pose {
        let s = self.scale;
        let lp = t.local_position;
        let off = rotate(self.rot, [s[0] * lp[0], s[1] * lp[1], s[2] * lp[2]]);
        Pose {
            pos: [
                self.pos[0] + off[0],
                self.pos[1] + off[1],
                self.pos[2] + off[2],
            ],
            rot: mul(self.rot, t.local_rotation),
            scale: [
                s[0] * t.local_scale[0],
                s[1] * t.local_scale[1],
                s[2] * t.local_scale[2],
            ],
        }
    }
}

const IDENTITY: Pose = Pose {
    pos: [0.0; 3],
    rot: [0.0, 0.0, 0.0, 1.0],
    scale: [1.0; 3],
};

/// Every GameObject under `root` (inactive ones included, as `includeInactive: true`).
pub fn walk<'r>(res: &'r Resolver<'_>, root: Located<'r>) -> io::Result<Vec<Node<'r>>> {
    let mut out = Vec::new();
    let mut stack = vec![(root, 0usize, None::<usize>, IDENTITY)];
    while let Some((at, depth, parent, parent_pose)) = stack.pop() {
        let go: GameObject = res.typed(at).map_err(io::Error::other)?;
        let mut pose = parent_pose;
        let mut local = IDENTITY;
        let mut kids = Vec::new();
        let mut behaviours = Vec::new();
        let mut transform = None;
        for c in &go.components {
            let Some(comp) = res.resolve(at.section, *c)? else {
                continue;
            };
            match comp.object.class_id {
                CLASS_TRANSFORM => {
                    transform = Some(comp);
                    let t: Transform = res.typed(comp).map_err(io::Error::other)?;
                    pose = parent_pose.child(&t);
                    local = IDENTITY.child(&t);
                    for k in &t.children {
                        let Some(kt) = res.resolve(comp.section, *k)? else {
                            continue;
                        };
                        let kt: Transform = res.typed(kt).map_err(io::Error::other)?;
                        if let Some(g) = res.resolve(comp.section, kt.game_object)? {
                            kids.push(g);
                        }
                    }
                }
                CLASS_MONOBEHAVIOUR => {
                    if let Some(b) = behaviour::behaviour(res, comp)? {
                        behaviours.push((b.script, comp));
                    }
                }
                _ => {}
            }
        }
        let index = out.len();
        out.push(Node {
            depth,
            parent,
            layer: go.layer,
            pose,
            local,
            transform,
            behaviours,
        });
        for k in kids.into_iter().rev() {
            stack.push((k, depth + 1, Some(index), pose));
        }
    }
    Ok(out)
}

/// The root-space positions of `transforms`; `None` when one is not in the prefab.
pub fn positions(nodes: &[Node<'_>], transforms: &[Option<Located<'_>>]) -> Option<Vec<[f32; 3]>> {
    let node = |p: &Located<'_>| nodes.iter().find(|n| n.transform.is_some_and(|t| std::ptr::eq(t.object, p.object)));
    transforms.iter().map(|p| Some(node(p.as_ref()?)?.pose.pos)).collect()
}

/// The pre-order range of `i`'s subtree (itself included).
pub fn subtree(nodes: &[Node<'_>], i: usize) -> std::ops::Range<usize> {
    let end = nodes[i + 1..]
        .iter()
        .position(|n| n.depth <= nodes[i].depth)
        .map_or(nodes.len(), |p| i + 1 + p);
    i..end
}
