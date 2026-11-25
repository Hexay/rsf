//! port: b2FindBestSibling (0x1f934a0), box2d v3.0's greedy descent: the cheapest of "new parent here"
//! over the path, lower bounds to stop, and centre distance when both children's bounds tie.

use super::{B2Tree, Bounds, area, minss, union};

fn centre((lo, hi): Bounds) -> [f32; 3] {
    std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5)
}

fn distance2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d: [f32; 3] = std::array::from_fn(|i| a[i] - b[i]);
    (d[0] * d[0] + d[1] * d[1]) + d[2] * d[2]
}

impl B2Tree {
    pub(super) fn find_best_sibling(&self, d: Bounds) -> i32 {
        let centre_d = centre(d);
        let area_d = area(d);
        let root = self.node(self.root).bounds();
        let mut area_base = area(root);
        let mut direct = area(union(root, d));
        let mut inherited = 0.0f32;
        let mut best = self.root;
        let mut best_cost = direct;
        let mut index = self.root;
        while !self.node(index).is_leaf() {
            let n = self.node(index);
            let (c1, c2) = (self.node(n.c1), self.node(n.c2));
            let cost = inherited + direct;
            if cost < best_cost {
                best = index;
                best_cost = cost;
            }
            inherited += direct - area_base;
            let mut child = |c: &super::B2Node, id: i32| {
                let direct_c = area(union(c.bounds(), d));
                if c.is_leaf() {
                    let cost = inherited + direct_c;
                    if cost < best_cost {
                        best = id;
                        best_cost = cost;
                    }
                    (direct_c, 0.0, f32::MAX)
                } else {
                    let a = area(c.bounds());
                    (direct_c, a, minss(area_d - a, 0.0) + (inherited + direct_c))
                }
            };
            let (direct1, area1, mut lower1) = child(c1, n.c1);
            let (direct2, area2, mut lower2) = child(c2, n.c2);
            if c1.is_leaf() && c2.is_leaf() {
                break;
            }
            if best_cost <= lower1 && best_cost <= lower2 {
                break;
            }
            if lower1 == lower2 && !c1.is_leaf() {
                lower1 = distance2(centre(c1.bounds()), centre_d);
                lower2 = distance2(centre(c2.bounds()), centre_d);
            }
            (index, area_base, direct) = if lower1 < lower2 && !c1.is_leaf() { (n.c1, area1, direct1) } else { (n.c2, area2, direct2) };
        }
        best
    }
}
