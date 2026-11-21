//! The horse prefab's Transform tree (truth `nodes`): node 0 is the prefab root (the entity), whose
//! local pose is its world pose. Every read and write composes through rsf-unity's Transform math.

use rsf_unity::unity::transform::{self, Local};

use super::{Quat, Vec3, v3};

/// A node index into [`Skeleton::nodes`].
pub type Bone = usize;

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub path: String,
    pub parent: Option<Bone>,
    pub local: Local,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skeleton {
    pub nodes: Vec<Node>,
}

impl Skeleton {
    /// The node at a truth path (`""` is the root).
    pub fn find(&self, path: &str) -> Option<Bone> {
        self.nodes.iter().position(|n| n.path == path)
    }

    pub fn parent(&self, b: Bone) -> Option<Bone> {
        self.nodes[b].parent
    }

    /// Root-first local poses up to `b`.
    pub fn chain(&self, b: Bone) -> Vec<Local> {
        let mut chain = vec![self.nodes[b].local];
        let mut at = self.nodes[b].parent;
        while let Some(p) = at {
            chain.push(self.nodes[p].local);
            at = self.nodes[p].parent;
        }
        chain.reverse();
        chain
    }

    fn parent_chain(&self, b: Bone) -> Vec<Local> {
        self.nodes[b].parent.map_or_else(Vec::new, |p| self.chain(p))
    }

    /// `Transform.position`
    pub fn position(&self, b: Bone) -> Vec3 {
        transform::world_position(&self.chain(b))
    }

    /// `Transform.rotation`
    pub fn rotation(&self, b: Bone) -> Quat {
        transform::world_rotation(&self.chain(b))
    }

    /// `Transform.localPosition`
    pub fn local_position(&self, b: Bone) -> Vec3 {
        self.nodes[b].local.position
    }

    /// `Transform.localRotation`
    pub fn local_rotation(&self, b: Bone) -> Quat {
        self.nodes[b].local.rotation
    }

    /// `Transform.localPosition = p`
    pub fn set_local_position(&mut self, b: Bone, p: Vec3) {
        self.nodes[b].local.position = p;
    }

    /// `Transform.localRotation = q`
    pub fn set_local_rotation(&mut self, b: Bone, q: Quat) {
        self.nodes[b].local.rotation = transform::store(q);
    }

    /// `Transform.rotation = q`
    pub fn set_rotation(&mut self, b: Bone, q: Quat) {
        self.nodes[b].local.rotation = transform::local_for_world(&self.chain(b), q);
    }

    /// `Transform.position = p`
    // TODO(exact): Transform.set_position's native inverse (parent worldToLocal) is not in rsf-unity;
    // this unwinds the parent chain with `inverse_transform_point`.
    pub fn set_position(&mut self, b: Bone, p: Vec3) {
        let parents = self.parent_chain(b);
        self.nodes[b].local.position = if parents.is_empty() { p } else { transform::inverse_transform_point(&parents, p) };
    }

    /// `Transform.TransformPoint`
    pub fn transform_point(&self, b: Bone, p: Vec3) -> Vec3 {
        transform::transform_point(&self.chain(b), p)
    }

    /// `Transform.InverseTransformPoint`
    pub fn inverse_transform_point(&self, b: Bone, p: Vec3) -> Vec3 {
        transform::inverse_transform_point(&self.chain(b), p)
    }

    /// `Transform.TransformDirection`
    pub fn transform_direction(&self, b: Bone, v: Vec3) -> Vec3 {
        transform::transform_direction(&self.chain(b), v)
    }

    /// `Transform.InverseTransformDirection`
    pub fn inverse_transform_direction(&self, b: Bone, v: Vec3) -> Vec3 {
        transform::inverse_transform_direction(&self.chain(b), v)
    }

    /// `Transform.TransformVector`
    // TODO(exact): no rsf-unity TransformVector; the chain's point transform less its translation.
    pub fn transform_vector(&self, b: Bone, v: Vec3) -> Vec3 {
        let chain = self.chain(b);
        transform::transform_point(&chain, v) - transform::transform_point(&chain, Vec3::ZERO)
    }

    /// `Transform.InverseTransformVector`
    // TODO(exact): no rsf-unity InverseTransformVector; the inverse point transform less the origin's.
    pub fn inverse_transform_vector(&self, b: Bone, v: Vec3) -> Vec3 {
        let chain = self.chain(b);
        let origin = transform::world_position(&chain);
        transform::inverse_transform_point(&chain, origin + v)
    }

    /// `Transform.lossyScale`
    // TODO(exact): Unity's lossyScale is the world matrix's scale; this multiplies local scales.
    pub fn lossy_scale(&self, b: Bone) -> Vec3 {
        self.chain(b).iter().fold(v3(1.0, 1.0, 1.0), |s, n| super::scale_v(s, n.scale))
    }

    /// `Transform.up` / `.forward` / `.right`
    pub fn up(&self, b: Bone) -> Vec3 {
        rsf_unity::unity::rotate(self.rotation(b), Vec3::UP)
    }

    pub fn forward(&self, b: Bone) -> Vec3 {
        rsf_unity::unity::rotate(self.rotation(b), v3(0.0, 0.0, 1.0))
    }

    pub fn right(&self, b: Bone) -> Vec3 {
        rsf_unity::unity::rotate(self.rotation(b), v3(1.0, 0.0, 0.0))
    }
}
