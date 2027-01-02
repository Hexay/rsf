//! A static bounding-volume hierarchy over item boxes: median split on the longest centroid axis,
//! flat node array, front-to-back ray traversal with a shrinking reach.

mod masks;

pub use masks::LayerMasks;

use crate::math::{Aabb, Vec3, inverse_dir};

const LEAF_SIZE: usize = 4;
const STACK: usize = 64;

#[derive(Clone, Copy, Debug)]
struct Node {
    bounds: Aabb,
    /// Leaf: first index into `items`. Interior: index of the left child; the right is `first + 1`.
    first: u32,
    /// Item count for a leaf, 0 for an interior node.
    count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    items: Vec<u32>,
}

impl Bvh {
    /// `pad` grows every node box, so a narrowphase that accepts slightly outside the exact
    /// geometry (PhysX's `geomEpsilon` widening) is never culled here first.
    pub fn build(boxes: &[Aabb], pad: f32) -> Bvh {
        let mut bvh = Bvh {
            nodes: Vec::with_capacity(boxes.len() * 2 / LEAF_SIZE + 1),
            items: (0..boxes.len() as u32).collect(),
        };
        if boxes.is_empty() {
            return bvh;
        }
        let centroids: Vec<Vec3> = boxes.iter().map(Aabb::center).collect();
        bvh.nodes.push(Node {
            bounds: Aabb::EMPTY,
            first: 0,
            count: 0,
        });
        bvh.split(0, 0, boxes.len(), boxes, &centroids, pad);
        bvh
    }

    fn split(
        &mut self,
        node: usize,
        start: usize,
        end: usize,
        boxes: &[Aabb],
        centroids: &[Vec3],
        pad: f32,
    ) {
        let items = &mut self.items[start..end];
        let bounds = items
            .iter()
            .fold(Aabb::EMPTY, |b, &i| b.union(boxes[i as usize]))
            .expand(pad);
        if items.len() <= LEAF_SIZE {
            self.nodes[node] = Node {
                bounds,
                first: start as u32,
                count: items.len() as u32,
            };
            return;
        }
        let spread = items
            .iter()
            .fold(Aabb::EMPTY, |b, &i| b.grow(centroids[i as usize]))
            .extent();
        let axis = if spread.x >= spread.y && spread.x >= spread.z {
            0
        } else if spread.y >= spread.z {
            1
        } else {
            2
        };
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |&a, &b| {
            centroids[a as usize]
                .axis(axis)
                .total_cmp(&centroids[b as usize].axis(axis))
        });
        let left = self.nodes.len();
        self.nodes.push(Node {
            bounds: Aabb::EMPTY,
            first: 0,
            count: 0,
        });
        self.nodes.push(Node {
            bounds: Aabb::EMPTY,
            first: 0,
            count: 0,
        });
        self.nodes[node] = Node {
            bounds,
            first: left as u32,
            count: 0,
        };
        self.split(left, start, start + mid, boxes, centroids, pad);
        self.split(left + 1, start + mid, end, boxes, centroids, pad);
    }

    pub fn memory_bytes(&self) -> usize {
        self.nodes.capacity() * size_of::<Node>() + self.items.capacity() * 4
    }

    /// Visits every item whose box the ray (inflated by `inflate`) reaches within the current reach,
    /// nearest node first. `visit` returns a shorter reach to prune what is left, or `None`.
    pub fn ray(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_max: f32,
        inflate: f32,
        visit: impl FnMut(u32, f32) -> Option<f32>,
    ) {
        self.ray_in(|_| true, origin, dir, t_max, inflate, visit);
    }

    /// [`Self::ray`] past the nodes `open` refuses.
    fn ray_in(
        &self,
        open: impl Fn(u32) -> bool,
        origin: Vec3,
        dir: Vec3,
        t_max: f32,
        inflate: f32,
        mut visit: impl FnMut(u32, f32) -> Option<f32>,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let inv = inverse_dir(dir);
        let mut reach = t_max;
        let entry = |i: u32, reach: f32| {
            let at = self.nodes[i as usize].bounds.expand(inflate).ray_entry(origin, inv, reach)?;
            open(i).then_some(at)
        };
        if entry(0, reach).is_none() {
            return;
        }
        let mut stack = [(0u32, 0.0f32); STACK];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (index, t_enter) = stack[top];
            if t_enter > reach {
                continue;
            }
            let node = self.nodes[index as usize];
            if node.count > 0 {
                for &item in &self.items[node.first as usize..(node.first + node.count) as usize] {
                    if let Some(shorter) = visit(item, reach) {
                        reach = reach.min(shorter);
                    }
                }
                continue;
            }
            let (l, r) = (node.first, node.first + 1);
            let (tl, tr) = (entry(l, reach), entry(r, reach));
            // Push the farther child first so the nearer one is popped next.
            let mut push = |i: u32, t: f32| {
                if top < STACK {
                    stack[top] = (i, t);
                    top += 1;
                }
            };
            match (tl, tr) {
                (Some(a), Some(b)) if a <= b => {
                    push(r, b);
                    push(l, a);
                }
                (Some(a), Some(b)) => {
                    push(l, a);
                    push(r, b);
                }
                (Some(a), None) => push(l, a),
                (None, Some(b)) => push(r, b),
                (None, None) => {}
            }
        }
    }

    /// Visits every item of every leaf whose box intersects `query` (a superset of the items that do).
    pub fn query(&self, query: &Aabb, visit: impl FnMut(u32)) {
        self.query_in(|_| true, query, visit);
    }

    /// [`Self::query`] past the nodes `open` refuses.
    fn query_in(&self, open: impl Fn(u32) -> bool, query: &Aabb, mut visit: impl FnMut(u32)) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [0u32; STACK];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let node = self.nodes[stack[top] as usize];
            if !node.bounds.intersects(query) || !open(stack[top]) {
                continue;
            }
            if node.count > 0 {
                for &item in &self.items[node.first as usize..(node.first + node.count) as usize] {
                    visit(item);
                }
            } else if top + 2 <= STACK {
                stack[top] = node.first;
                stack[top + 1] = node.first + 1;
                top += 2;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    fn unit_boxes(n: usize) -> Vec<Aabb> {
        (0..n)
            .map(|i| Aabb::from_center_half(v3(i as f32 * 3.0, 0.0, 0.0), v3(1.0, 1.0, 1.0)))
            .collect()
    }

    #[test]
    fn a_ray_visits_boxes_it_crosses_nearest_first() {
        let bvh = Bvh::build(&unit_boxes(100), 0.0);
        let mut seen = Vec::new();
        bvh.ray(
            v3(-5.0, 0.0, 0.0),
            v3(1.0, 0.0, 0.0),
            1000.0,
            0.0,
            |i, _| {
                seen.push(i);
                None
            },
        );
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..100).collect::<Vec<_>>());
        assert_eq!(seen[0], 0);
    }

    #[test]
    fn a_shrinking_reach_prunes_the_rest() {
        let bvh = Bvh::build(&unit_boxes(100), 0.0);
        let mut seen = 0;
        bvh.ray(
            v3(-5.0, 0.0, 0.0),
            v3(1.0, 0.0, 0.0),
            1000.0,
            0.0,
            |_, _| {
                seen += 1;
                Some(5.0)
            },
        );
        assert!(seen < 10, "{seen}");
    }

    #[test]
    fn a_miss_visits_nothing_and_a_query_finds_overlaps() {
        let bvh = Bvh::build(&unit_boxes(50), 0.0);
        let mut seen = 0;
        bvh.ray(v3(0.0, 5.0, 0.0), v3(1.0, 0.0, 0.0), 1000.0, 0.0, |_, _| {
            seen += 1;
            None
        });
        assert_eq!(seen, 0);
        let mut found = Vec::new();
        bvh.query(
            &Aabb::from_center_half(v3(6.0, 0.0, 0.0), v3(0.5, 0.5, 0.5)),
            |i| found.push(i),
        );
        // Leaves are visited whole; the caller's narrowphase rejects the neighbours.
        assert!(found.contains(&2) && found.len() <= LEAF_SIZE, "{found:?}");
    }
}
