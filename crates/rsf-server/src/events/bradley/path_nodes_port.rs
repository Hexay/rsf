//! `RuntimePath`/`RuntimePathNode`/`BasePathNode` accessors and `Rust.Ai.AStarNode` ordering over
//! path.rs's structs. Breadth pass: unwired.

use std::cmp::Ordering;

use rsf_physics::Vec3 as PVec3;

use super::path::{AStarNode, Node, RuntimePath, SpeedZone};

/// port: RuntimePath.get_Nodes
#[crate::probe::hit]
pub fn nodes(p: &RuntimePath) -> &[Node] {
    &p.nodes
}

/// port: RuntimePath.get_SpeedZones
#[crate::probe::hit]
pub fn speed_zones(p: &RuntimePath) -> &[SpeedZone] {
    &p.speed_zones
}

/// port: RuntimePath.get_InterestNodes
#[crate::probe::hit]
pub fn interest_nodes(p: &RuntimePath) -> &[PVec3] {
    &p.interest
}

/// port: RuntimePath.AddInterestNode — once per node. TODO(exact): vanilla compares node identity, not position.
#[crate::probe::hit]
pub fn add_interest_node(p: &mut RuntimePath, node: PVec3) {
    if !p.interest.contains(&node) {
        p.interest.push(node);
    }
}

/// port: RuntimePath.AddSpeedZone — TODO(exact): vanilla compares zone identity; bounds and max here.
#[crate::probe::hit]
pub fn add_speed_zone(p: &mut RuntimePath, zone: SpeedZone) {
    if !p.speed_zones.iter().any(|z| z.max == zone.max && z.bounds == zone.bounds) {
        p.speed_zones.push(zone);
    }
}

/// port: RuntimePathNode.get_Position
#[crate::probe::hit]
pub fn node_position(n: &Node) -> PVec3 {
    n.pos
}

/// port: RuntimePathNode.set_Position
#[crate::probe::hit]
pub fn set_node_position(n: &mut Node, pos: PVec3) {
    n.pos = pos;
}

/// port: RuntimePathNode.get_Straightaway
#[crate::probe::hit]
pub fn node_straightaway(n: &Node) -> bool {
    n.straightaway
}

/// port: RuntimePathNode.set_Straightaway
#[crate::probe::hit]
pub fn set_node_straightaway(n: &mut Node, v: bool) {
    n.straightaway = v;
}

/// port: RuntimePathNode.get_Linked — insertion order.
#[crate::probe::hit]
pub fn node_linked(n: &Node) -> &[usize] {
    &n.linked
}

/// port: RuntimePathNode.IsValid — always.
#[crate::probe::hit]
pub fn runtime_node_is_valid() -> bool {
    true
}

/// port: BasePathNode.IsValid — `transform != null`: the node object still exists.
#[crate::probe::hit]
pub fn base_node_is_valid(exists: bool) -> bool {
    exists
}

/// port: BasePathNode.get_Linked — the authored `linked` list.
#[crate::probe::hit]
pub fn base_node_linked(n: &Node) -> &[usize] {
    &n.linked
}

fn f(n: &AStarNode) -> f32 {
    n.g + n.h
}

/// port: Rust.Ai.AStarNode.op_LessThan
#[crate::probe::hit]
pub fn astar_less_than(lhs: &AStarNode, rhs: &AStarNode) -> bool {
    f(lhs) < f(rhs)
}

/// port: Rust.Ai.AStarNode.op_GreaterThan
#[crate::probe::hit]
pub fn astar_greater_than(lhs: &AStarNode, rhs: &AStarNode) -> bool {
    f(lhs) > f(rhs)
}

/// port: Rust.Ai.AStarNode.Satisfies — the same path node.
#[crate::probe::hit]
pub fn astar_satisfies(n: &AStarNode, node: usize) -> bool {
    n.node == node
}

/// Ports `Rust.Ai.AStarNodeList.AStarNodeComparer`'s explicit `IComparer<AStarNode>.Compare`
/// (no tag: porttags can't spell a generic interface): -1 / 1 by F; NaN and ties 0.
pub fn astar_compare(lhs: &AStarNode, rhs: &AStarNode) -> Ordering {
    if astar_less_than(lhs, rhs) {
        Ordering::Less
    } else if astar_greater_than(lhs, rhs) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}
