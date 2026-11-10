//! components.json `BallistaNodes` (tools/truth `BallistaDump`): a BallistaGun prefab's named
//! transforms as one node list with local poses, its bounds `areaChecks`, and the toggled
//! `playerServerCollider`. World poses: `math::unity::transform` over [`BallistaNodes::chain`].

use serde_json::Value;

use crate::math::unity::transform::Local;
use rsf_physics::vanilla::Bounds;
use rsf_physics::{Quat, Vec3, quat, v3};

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Transform path from the prefab root ("" for the root).
    pub path: String,
    /// Index of the parent node; always before this one. `None` for the root.
    pub parent: Option<usize>,
    pub local: Local,
}

/// `BallistaGun.playerServerCollider`: a capsule, disabled in the prefab.
#[derive(Debug, Clone, PartialEq)]
pub struct GunCollider {
    /// The collider's own node.
    pub node: usize,
    /// `CapsuleCollider.center`, in its node's space.
    pub center: Vec3,
    pub radius: f32,
    pub height: f32,
    /// 0 = X, 1 = Y, 2 = Z.
    pub direction: u8,
    pub layer: u32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BallistaNodes {
    /// Root first, parents before children.
    pub nodes: Vec<Node>,
    pub yaw: Option<usize>,
    pub pitch: Option<usize>,
    pub muzzle: Option<usize>,
    /// `Cannon.FirePoint`.
    pub fire_point: Option<usize>,
    pub mount_anchor: Option<usize>,
    /// `BaseMountable.eyePositionOverride` (dumps before 2026-11-03 lack it).
    pub eye: Option<usize>,
    /// `BaseMountable.eyeCenterOverride` (older dumps lack it).
    pub eye_center: Option<usize>,
    pub left_ground_check: Option<usize>,
    pub right_ground_check: Option<usize>,
    /// `Cannon.middleGroundCheck`.
    pub middle_ground_check: Option<usize>,
    pub left_side_checks: Vec<usize>,
    pub right_side_checks: Vec<usize>,
    /// `BaseMountable.dismountPositions` (dumps before 2026-11-08 lack them).
    pub dismounts: Vec<usize>,
    /// `areaChecks`, in pitch-transform space.
    pub area_checks: Vec<Bounds>,
    pub player_collider: Option<GunCollider>,
}

impl BallistaNodes {
    pub fn find(&self, path: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.path == path)
    }

    /// Local poses root → `node`, for `math::unity::transform`.
    pub fn chain(&self, node: usize) -> Vec<Local> {
        let mut chain = vec![];
        let mut at = Some(node);
        while let Some(i) = at {
            chain.push(self.nodes[i].local);
            at = self.nodes[i].parent;
        }
        chain.reverse();
        chain
    }
}

fn num(v: &Value, key: &str) -> Option<f32> {
    v.get(key)?.as_f64().map(|x| x as f32)
}

fn vec3(v: Option<&Value>) -> Option<Vec3> {
    let v = v?;
    Some(v3(num(v, "x")?, num(v, "y")?, num(v, "z")?))
}

fn rotation(v: Option<&Value>) -> Option<Quat> {
    let v = v?;
    Some(quat(num(v, "x")?, num(v, "y")?, num(v, "z")?, num(v, "w")?))
}

fn node(v: &Value, index: &dyn Fn(&str) -> Option<usize>) -> Option<Node> {
    Some(Node {
        path: v.get("path")?.as_str()?.to_owned(),
        parent: match v.get("parent")? {
            Value::Null => None,
            p => Some(index(p.as_str()?)?),
        },
        local: Local {
            position: vec3(v.get("localPosition"))?,
            rotation: rotation(v.get("localRotation"))?,
            scale: vec3(v.get("localScale"))?,
        },
    })
}

/// `None` when a node or a referenced path is malformed.
pub fn parse(c: &Value) -> Option<BallistaNodes> {
    let mut nodes: Vec<Node> = vec![];
    for n in c.get("nodes")?.as_array()? {
        let parsed = node(n, &|p| nodes.iter().position(|n| n.path == p))?;
        nodes.push(parsed);
    }
    let find = |p: &str| nodes.iter().position(|n| n.path == p);
    let refs = c.get("transforms")?;
    let one = |key: &str| refs.get(key).and_then(Value::as_str).and_then(find);
    let many = |key: &str| -> Vec<usize> {
        refs.get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|p| find(p.as_str()?)).collect())
            .unwrap_or_default()
    };
    let area_checks = c
        .get("areaChecks")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|b| Some(Bounds { center: vec3(b.get("center"))?, extents: vec3(b.get("extents"))? }))
                .collect()
        })
        .unwrap_or_default();
    let player_collider = c.get("playerServerCollider").filter(|k| !k.is_null()).and_then(|k| {
        Some(GunCollider {
            node: find(k.get("$path")?.as_str()?)?,
            center: vec3(k.get("localCenter"))?,
            radius: num(k, "radius")?,
            height: num(k, "height")?,
            direction: k.get("direction")?.as_u64()? as u8,
            layer: k.get("layer")?.as_u64()? as u32,
            enabled: k.get("enabled")?.as_bool()?,
        })
    });
    Some(BallistaNodes {
        yaw: one("yawTransform"),
        pitch: one("pitchTransform"),
        muzzle: one("muzzle"),
        fire_point: one("FirePoint"),
        mount_anchor: one("mountAnchor"),
        eye: one("eyePositionOverride"),
        eye_center: one("eyeCenterOverride"),
        left_ground_check: one("leftGroundCheckTransform"),
        right_ground_check: one("rightGroundCheckTransform"),
        middle_ground_check: one("middleGroundCheck"),
        left_side_checks: many("leftSideCheckPositions"),
        right_side_checks: many("rightSideCheckPositions"),
        dismounts: many("dismountPositions"),
        area_checks,
        player_collider,
        nodes,
    })
}

#[cfg(test)]
#[path = "ballista_nodes_tests.rs"]
mod tests;
