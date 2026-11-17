//! `GamePhysics.OverlapBounds`' narrow phase for tile sources: a collider counts only when its
//! geometry meets the tile's expanded box, not merely its AABB (an AABB-only hit adds no
//! triangles but still widens the tile's y extent). Separating-axis tests over the posed
//! vertices; convex meshes test their triangles (a tile box never fits inside one).

use rsf_nav::build::tile::mul_point;
use rsf_physics::library::ColliderLibrary;

use super::statics::{Aabb, Item, Kind, Round};

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn range(pts: &[V], ax: V) -> (f64, f64) {
    pts.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        let d = dot(*p, ax);
        (lo.min(d), hi.max(d))
    })
}

/// Whether the convex hull of `pts` (edge directions `edges`, face normals `normals`) meets `b`.
fn sat(pts: &[V], edges: &[V], normals: &[V], b: &Aabb) -> bool {
    let (lo, hi) = (b.0.map(f64::from), b.1.map(f64::from));
    for k in 0..3 {
        let (a0, a1) = range(pts, std::array::from_fn(|i| f64::from(u8::from(i == k))));
        if a1 < lo[k] || a0 > hi[k] {
            return false;
        }
    }
    let corners: Vec<V> = (0..8).map(|c| [if c & 1 == 0 { lo[0] } else { hi[0] }, if c & 2 == 0 { lo[1] } else { hi[1] }, if c & 4 == 0 { lo[2] } else { hi[2] }]).collect();
    let world = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let crossed = edges.iter().flat_map(|e| world.iter().map(move |w| cross(*e, *w)));
    for ax in normals.iter().copied().chain(crossed) {
        if dot(ax, ax) < 1e-18 {
            continue;
        }
        let ((a0, a1), (c0, c1)) = (range(pts, ax), range(&corners, ax));
        if a1 < c0 || a0 > c1 {
            return false;
        }
    }
    true
}

fn point(m: &rsf_nav::build::tile::Mat4, p: [f32; 3]) -> V {
    let w = mul_point(m, p);
    [f64::from(w.x), f64::from(w.y), f64::from(w.z)]
}

fn box_dist2(p: V, b: &Aabb) -> f64 {
    (0..3).map(|k| (f64::from(b.0[k]) - p[k]).max(p[k] - f64::from(b.1[k])).max(0.0).powi(2)).sum()
}

/// Whether the segment `a`–`c` swept by `r` meets `b` (the box distance is convex along it).
fn swept(a: [f32; 3], c: [f32; 3], r: f32, b: &Aabb) -> bool {
    let (a, d) = (a.map(f64::from), sub(c.map(f64::from), a.map(f64::from)));
    let at = |t: f64| box_dist2([a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t], b);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..100 {
        let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if at(m1) <= at(m2) {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    at(0.5 * (lo + hi)).min(at(0.0)).min(at(1.0)) <= f64::from(r).powi(2)
}

/// Whether `item`'s collider geometry meets `b` (its AABB already does).
pub fn touches(lib: &ColliderLibrary, item: &Item, b: &Aabb) -> bool {
    if let Round::Swept(a, c, r) = item.round {
        return swept(a, c, r, b);
    }
    match item.kind {
        Kind::Box(size) => {
            let h = size.map(|s| 0.5 * s);
            let pts: Vec<V> = (0..8).map(|c| point(&item.m, [if c & 1 == 0 { -h[0] } else { h[0] }, if c & 2 == 0 { -h[1] } else { h[1] }, if c & 4 == 0 { -h[2] } else { h[2] }])).collect();
            let o = pts[0];
            let axes = [sub(pts[1], o), sub(pts[2], o), sub(pts[4], o)];
            let normals = [cross(axes[1], axes[2]), cross(axes[2], axes[0]), cross(axes[0], axes[1])];
            sat(&pts, &axes, &normals, b)
        }
        Kind::Mesh(i) => {
            let Some(mesh) = lib.meshes().get(i as usize) else { return true };
            let verts: Vec<V> = mesh.vertices().iter().map(|v| point(&item.m, [v.x, v.y, v.z])).collect();
            (0..mesh.triangle_count()).any(|t| {
                let [a, c, d] = mesh.triangle_indices(t as u32).map(|k| verts[k as usize]);
                let edges = [sub(c, a), sub(d, c), sub(a, d)];
                sat(&[a, c, d], &edges, &[cross(edges[0], edges[1])], b)
            })
        }
    }
}
