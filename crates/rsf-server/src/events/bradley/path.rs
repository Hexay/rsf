//! `RuntimePath` (nodes linked prev↔next, interest nodes) and `Rust.Ai.AStarPath` over it. Nodes
//! are indices; a node's `Linked` HashSet enumerates in insertion order (no removals).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::math::dotnet_sort;
use crate::math::unity::{dot_v, magnitude, normalized_v};

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub pos: PVec3,
    pub linked: Vec<usize>,
    pub straightaway: bool,
}

/// A `PathSpeedZone`: its `WorldSpaceBounds` and `maxVelocityPerSec`.
#[derive(Debug, Clone)]
pub struct SpeedZone {
    pub bounds: rsf_physics::vanilla::Obb,
    pub max: f32,
}

/// `IAIPath`: a road's `RuntimePath`, or a monument's `BasePath` (`base`: speed zones, its own
/// rand site).
#[derive(Debug, Clone, Default)]
pub struct RuntimePath {
    pub nodes: Vec<Node>,
    pub interest: Vec<PVec3>,
    pub speed_zones: Vec<SpeedZone>,
    pub base: bool,
}

fn sqr_magnitude(v: PVec3) -> f32 {
    let (x, y, z) = (v.x as f64, v.y as f64, v.z as f64);
    (x * x + y * y + z * z) as f32
}

pub fn distance(a: PVec3, b: PVec3) -> f32 {
    magnitude(a - b)
}

impl RuntimePath {
    /// port: RuntimePathNode.AddLink
    #[crate::probe::hit]
    pub fn add_link(&mut self, from: usize, to: usize) {
        if !self.nodes[from].linked.contains(&to) {
            self.nodes[from].linked.push(to);
        }
    }

    /// port: RuntimePath.GetClosestToPoint
    #[crate::probe::hit]
    pub fn closest_to_point(&self, point: PVec3) -> usize {
        let (mut best, mut d) = (0, f32::INFINITY);
        for (i, n) in self.nodes.iter().enumerate() {
            let s = sqr_magnitude(point - n.pos);
            if s < d {
                d = s;
                best = i;
            }
        }
        best
    }

    /// port: RuntimePath.GetNodesNear — XZ distance.
    #[crate::probe::hit]
    pub fn nodes_near(&self, point: PVec3, dist: f32) -> Vec<usize> {
        let lim = (dist as f64 * dist as f64) as f32;
        let xz = |v: PVec3| rsf_physics::v3(v.x, 0.0, v.z);
        (0..self.nodes.len()).filter(|&i| sqr_magnitude(xz(point) - xz(self.nodes[i].pos)) <= lim).collect()
    }

    /// port: RuntimePath.GetRandomInterestNodeAwayFrom — up to 20 `Range(0, n)` draws rejecting
    /// nodes within 10 m, else the first (`BasePath.GetRandomInterestNodeAwayFrom` alike).
    #[crate::probe::hit]
    pub fn random_interest_node_away_from(&self, world: &mut World, from: PVec3) -> PVec3 {
        let site = if self.base { "BasePath.GetRandomInterestNodeAwayFrom" } else { "RuntimePath.GetRandomInterestNodeAwayFrom" };
        for _ in 0..20 {
            let i = crate::rand::range_int(world, site, 0, self.interest.len() as i32);
            let p = self.interest[i as usize];
            if sqr_magnitude(p - from) >= 100.0 {
                return p;
            }
        }
        self.interest[0]
    }
}

/// `parent`: index into `find_path`'s arena; `node`: into the path.
pub struct AStarNode {
    pub g: f32,
    pub h: f32,
    pub parent: Option<usize>,
    pub node: usize,
}

impl AStarNode {
    fn f(&self) -> f32 {
        get_f(self)
    }
}

/// port: Rust.Ai.AStarNode.get_F
#[crate::probe::hit]
fn get_f(n: &AStarNode) -> f32 {
    n.g + n.h
}

/// port: Rust.Ai.AStarNode.Update
#[crate::probe::hit]
fn update(n: &mut AStarNode, g: f32, h: f32, parent: Option<usize>, node: usize) {
    *n = AStarNode { g, h, parent, node };
}

/// port: Rust.Ai.AStarPath.Heuristic
#[crate::probe::hit]
fn heuristic(path: &RuntimePath, from: usize, to: usize) -> f32 {
    distance(path.nodes[from].pos, path.nodes[to].pos)
}

/// port: Rust.Ai.AStarNodeList.GetAStarNodeOf — the open list's first node over `n`.
#[crate::probe::hit]
fn get_astar_node_of(open: &[usize], arena: &[AStarNode], n: usize) -> Option<usize> {
    open.iter().copied().find(|&o| arena[o].node == n)
}

/// port: Rust.Ai.AStarNodeList.AStarNodeSort — by F, Mono's unstable sort.
#[crate::probe::hit]
fn astar_node_sort(open: &mut [usize], arena: &[AStarNode]) {
    dotnet_sort::sort_by(open, |&a, &b| arena[a].f().partial_cmp(&arena[b].f()).unwrap_or(std::cmp::Ordering::Equal));
}

/// port: AStarPath.FindPath — the path start→goal (start first) and its cost (Σ F of the nodes
/// after the start); `None` when start == goal or unreachable. The open list is re-sorted after
/// each insert/update with Mono's unstable sort.
#[crate::probe::hit]
pub fn find_path(path: &RuntimePath, start: usize, goal: usize) -> Option<(Vec<usize>, f32)> {
    if start == goal {
        return None;
    }
    let h = |a: usize, b: usize| heuristic(path, a, b);
    let mut arena = vec![AStarNode { g: 0.0, h: h(start, goal), parent: None, node: start }];
    let mut open: Vec<usize> = vec![0];
    let mut closed: Vec<usize> = Vec::new();
    let sort = |open: &mut Vec<usize>, arena: &Vec<AStarNode>| astar_node_sort(open, arena);
    while !open.is_empty() {
        let cur = open.remove(0);
        let cur_node = arena[cur].node;
        if !closed.contains(&cur_node) {
            closed.push(cur_node);
        }
        if cur_node == goal {
            let (mut nodes, mut cost, mut at) = (Vec::new(), 0.0f32, cur);
            while let Some(p) = arena[at].parent {
                cost += arena[at].f();
                nodes.push(arena[at].node);
                at = p;
            }
            nodes.push(arena[at].node);
            nodes.reverse();
            return Some((nodes, cost));
        }
        for &next in &path.nodes[cur_node].linked {
            if closed.contains(&next) {
                continue;
            }
            let g = arena[cur].g + h(cur_node, next);
            match get_astar_node_of(&open, &arena, next) {
                None => {
                    arena.push(AStarNode { g, h: h(next, goal), parent: Some(cur), node: next });
                    open.push(arena.len() - 1);
                    sort(&mut open, &arena);
                }
                Some(o) if g < arena[o].g => {
                    let h = arena[o].h;
                    update(&mut arena[o], g, h, Some(cur), next);
                    sort(&mut open, &arena);
                }
                Some(_) => {}
            }
        }
    }
    None
}

/// port: BradleyAPC.GetPathToClosestTurnableNode — `RuntimePathNode`s are never straightaways, so
/// one step: the linked node most along `forward`.
#[crate::probe::hit]
pub fn path_to_closest_turnable_node(path: &RuntimePath, start: usize, forward: PVec3, nodes: &mut Vec<usize>) -> bool {
    let mut best = (f32::NEG_INFINITY, None);
    for &l in &path.nodes[start].linked {
        let d = dot_v(forward, normalized_v(path.nodes[l].pos - path.nodes[start].pos));
        if d > best.0 {
            best = (d, Some(l));
        }
    }
    let Some(n) = best.1 else { return false };
    nodes.push(n);
    if !path.nodes[n].straightaway {
        return true;
    }
    let fwd = normalized_v(path.nodes[n].pos - path.nodes[start].pos);
    path_to_closest_turnable_node(path, n, fwd, nodes)
}

/// port: BradleyAPC.GetEngagementPath
#[crate::probe::hit]
pub fn engagement_path(path: &RuntimePath, pos: PVec3, forward: PVec3, nodes: &mut Vec<usize>) -> bool {
    let closest = path.closest_to_point(pos);
    let dir = normalized_v(path.nodes[closest].pos - pos);
    if dot_v(forward, dir) > 0.0 {
        nodes.push(closest);
        if !path.nodes[closest].straightaway {
            return true;
        }
    }
    path_to_closest_turnable_node(path, closest, forward, nodes)
}
