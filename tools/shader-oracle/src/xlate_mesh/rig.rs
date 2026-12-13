//! A SkinnedMeshRenderer's bones in Unity world space, posed by the animation system: of every
//! AnimationClip in the install, the one whose transform bindings resolve most of the rig's
//! hierarchy (`rsf_assets::anim`; the avatar root picked as the game's `PathIndex` does: where
//! most bindings resolve), sampled part-way through. A rig no clip drives (humanoid clips hold
//! muscles, not transforms) gets every bone turned by a fixed angle instead.

use crate::assets::Res;
use bevy::math::{Mat4, Quat, Vec3};
use rayon::prelude::*;
use rsf_assets::anim::{Clip, Property, crc32, relative, value};
use rsf_assets::serialized::CLASS_ANIMATIONCLIP;
use rsf_assets::typed::{AnimationClip, GameObject, Transform};
use rsf_assets::{AssetRef, Located, Resolver, SectionId};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone)]
pub struct Rig {
    pub section: SectionId,
    pub bones: Vec<AssetRef>,
}

pub struct Posed {
    /// Per bone, local to world.
    pub worlds: Vec<Mat4>,
    /// The clip and how many transform channels it drove, or the stand-in pose.
    pub by: String,
}

struct Node {
    parent: Option<usize>,
    /// From the hierarchy's top; "" is the top itself.
    path: String,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
}

/// Fraction of the clip's length it is sampled at.
const SAMPLE_AT: f32 = 0.37;
/// Radians each bone turns in the stand-in pose.
const TWIST: f32 = 0.3;
/// A clip poses a rig when it drives at least one node in this many.
const DRIVEN_ONE_IN: usize = 3;
const UNITY_CLASS_TRANSFORM: i32 = 4;

/// A clip of the install and the transform paths it binds.
struct Candidate {
    at: (SectionId, i64),
    paths: Vec<u32>,
}

fn candidates(res: &Resolver<'_>) -> &'static [Candidate] {
    static POOL: OnceLock<Vec<Candidate>> = OnceLock::new();
    POOL.get_or_init(|| {
        let ids: Vec<SectionId> = res.ids().collect();
        let found = ids.into_par_iter().flat_map_iter(|id| {
            let mut out = Vec::new();
            let Ok(s) = res.section(id) else { return out };
            for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_ANIMATIONCLIP) {
                let Ok(clip) = s.typed::<AnimationClip>(o) else { continue };
                let mut paths: Vec<u32> = clip.bindings.iter().filter(|b| b.type_id == UNITY_CLASS_TRANSFORM).map(|b| b.path).collect();
                paths.sort_unstable();
                paths.dedup();
                if !paths.is_empty() {
                    out.push(Candidate {
                        at: (id, o.path_id),
                        paths,
                    });
                }
            }
            out
        });
        found.collect()
    })
}

struct Hierarchy {
    nodes: Vec<Node>,
    index: HashMap<(SectionId, i64), usize>,
}

impl Hierarchy {
    /// The node of the transform at `at`, adding it and its ancestors.
    fn node(&mut self, res: &Resolver<'_>, at: Located<'_>) -> Res<usize> {
        let key = (at.section, at.object.path_id);
        if let Some(i) = self.index.get(&key) {
            return Ok(*i);
        }
        let t: Transform = res.typed(at)?;
        let parent = match res.resolve(at.section, t.father)? {
            Some(father) => Some(self.node(res, father)?),
            None => None,
        };
        let name = match res.resolve(at.section, t.game_object)? {
            Some(go) => res.typed::<GameObject>(go)?.name.to_string(),
            None => String::new(),
        };
        let path = match parent {
            None => String::new(),
            Some(p) if self.nodes[p].parent.is_none() => name,
            Some(p) => format!("{}/{name}", self.nodes[p].path),
        };
        let [x, y, z, w] = t.local_rotation;
        self.nodes.push(Node {
            parent,
            path,
            position: t.local_position.into(),
            rotation: Quat::from_xyzw(x, y, z, w),
            scale: t.local_scale.into(),
        });
        self.index.insert(key, self.nodes.len() - 1);
        Ok(self.nodes.len() - 1)
    }

    fn world(&self, i: usize) -> Mat4 {
        let n = &self.nodes[i];
        let local = Mat4::from_scale_rotation_translation(n.scale, n.rotation, n.position);
        n.parent.map_or(local, |p| self.world(p) * local)
    }

    /// Path hash -> (root, node) for every node under every possible avatar root.
    fn hashes(&self) -> HashMap<u32, Vec<(usize, usize)>> {
        let mut out: HashMap<u32, Vec<(usize, usize)>> = HashMap::new();
        for (r, root) in self.nodes.iter().enumerate() {
            for (i, n) in self.nodes.iter().enumerate() {
                if let Some(path) = relative(&root.path, &n.path) {
                    out.entry(crc32(path)).or_default().push((r, i));
                }
            }
        }
        out
    }

    /// The clip driving most nodes, with the root it does so under and that count.
    fn driver(&self, pool: &'static [Candidate], hashes: &HashMap<u32, Vec<(usize, usize)>>) -> Option<(&'static Candidate, usize, usize)> {
        let mut best = None;
        let mut hits = vec![0usize; self.nodes.len()];
        for c in pool {
            hits.fill(0);
            for (root, _) in c.paths.iter().filter_map(|p| hashes.get(p)).flatten() {
                hits[*root] += 1;
            }
            let (root, count) = hits.iter().copied().enumerate().max_by_key(|&(r, n)| (n, std::cmp::Reverse(r)))?;
            if best.is_none_or(|(_, _, n)| count > n) {
                best = Some((c, root, count));
            }
        }
        best.filter(|(_, _, n)| n * DRIVEN_ONE_IN >= self.nodes.len())
    }

    /// Samples `clip` onto the nodes its channels name under `root`; the channels applied.
    fn apply(&mut self, clip: &Clip, root: usize, hashes: &HashMap<u32, Vec<(usize, usize)>>) -> usize {
        let mut values = Vec::new();
        clip.sample(clip.start + SAMPLE_AT * clip.duration(), &mut values);
        let mut applied = 0;
        for ch in &clip.channels {
            let Some(&(_, node)) = hashes.get(&ch.path).and_then(|at| at.iter().find(|(r, _)| *r == root)) else { continue };
            let [x, y, z, w] = value(&values, ch);
            let n = &mut self.nodes[node];
            match ch.property {
                Property::Position => n.position = Vec3::new(x, y, z),
                Property::Rotation => n.rotation = Quat::from_xyzw(x, y, z, w).normalize(),
                Property::Scale => n.scale = Vec3::new(x, y, z),
                Property::Euler => {
                    n.rotation = Quat::from_rotation_y(y.to_radians()) * Quat::from_rotation_x(x.to_radians()) * Quat::from_rotation_z(z.to_radians());
                }
            }
            applied += 1;
        }
        applied
    }

    fn twist(&mut self) {
        for (i, n) in self.nodes.iter_mut().enumerate() {
            let axis = [Vec3::X, Vec3::Y, Vec3::Z][i % 3];
            n.rotation = (n.rotation * Quat::from_axis_angle(axis, if i % 2 == 0 { TWIST } else { -TWIST })).normalize();
        }
    }
}

fn clip(res: &Resolver<'_>, at: (SectionId, i64)) -> Res<Clip> {
    let located = res.object(at.0, at.1)?.ok_or("clip vanished")?;
    let typed: AnimationClip = res.typed(Located {
        section: at.0,
        object: located,
    })?;
    Ok(Clip::from_typed(&typed)?)
}

pub fn pose(res: &Resolver<'_>, rig: &Rig) -> Res<Posed> {
    let mut h = Hierarchy {
        nodes: Vec::new(),
        index: HashMap::new(),
    };
    let mut bones = Vec::new();
    for bone in &rig.bones {
        let at = res.resolve(rig.section, *bone)?.ok_or("a bone is missing")?;
        bones.push(h.node(res, at)?);
    }
    let hashes = h.hashes();
    let by = match h.driver(candidates(res), &hashes) {
        Some((c, root, _)) => {
            let clip = clip(res, c.at)?;
            format!("{} ({} channels)", clip.name, h.apply(&clip, root, &hashes))
        }
        None => {
            h.twist();
            "every bone turned (no clip drives the rig)".into()
        }
    };
    Ok(Posed {
        worlds: bones.iter().map(|&b| h.world(b)).collect(),
        by,
    })
}
