//! PhysX 4.1's sphere-vs-triangle sweep (`Gu::sweepSphereVSTri`, GuSweepSphereTriangle.cpp) and
//! the closest-point and ray tests it calls, in PhysX's own operation order: bit-exact against
//! PhysX compiled with SSE2 and no FMA, as the game's build runs it.

use crate::math::Vec3;

/// `LOCAL_EPSILON` of rayTriSpecial.
const LOCAL_EPSILON: f32 = 0.00001;
/// `GU_RAY_SURFACE_OFFSET`.
const RAY_SURFACE_OFFSET: f32 = 10.0;

/// `PxVec3::normalize`: divides by the magnitude through its reciprocal; returns the magnitude.
pub(crate) fn normalize(v: &mut Vec3) -> f32 {
    let m = v.length();
    if m > 0.0 {
        *v = *v * (1.0 / m);
    }
    m
}

/// rayTriSpecial: 0 = parallel, 1 = plane hit outside the triangle (u, v still set), 2 = inside.
fn ray_tri_special(orig: Vec3, dir: Vec3, vert0: Vec3, edge1: Vec3, edge2: Vec3) -> (u32, f32, f32, f32) {
    let pvec = dir.cross(edge2);
    let det = edge1.dot(pvec);
    if det > -LOCAL_EPSILON && det < LOCAL_EPSILON {
        return (0, 0.0, 0.0, 0.0);
    }
    let one_over_det = 1.0 / det;
    let tvec = orig - vert0;
    let u = tvec.dot(pvec) * one_over_det;
    let qvec = tvec.cross(edge1);
    let v = dir.dot(qvec) * one_over_det;
    if u < 0.0 || u > 1.0 || v < 0.0 || u + v > 1.0 {
        return (1, 0.0, u, v);
    }
    (2, edge2.dot(qvec) * one_over_det, u, v)
}

/// edgeOrVertexTest: `None` when the vertex `candidate` is the test, else the edge's other end.
fn edge_or_vertex(point: Vec3, tri: &[Vec3; 3], candidate: usize, vert0: usize, vert1: usize) -> Option<usize> {
    for other in [vert0, vert1] {
        let edge = tri[candidate] - tri[other];
        if edge.dot(point - tri[other]) < edge.dot(edge) {
            return Some(other);
        }
    }
    None
}

/// `closestPtPointTriangle2` / `closestPtPointTriangle` (the same arithmetic).
pub(crate) fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac) = (b - a, c - a);
    let ap = p - a;
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// `Gu::intersectRaySphereBasic`.
fn ray_sphere_basic(origin: Vec3, dir: Vec3, length: f32, center: Vec3, radius: f32) -> Option<f32> {
    let offset = center - origin;
    let ray_dist = dir.dot(offset);
    let off2 = offset.dot(offset);
    let rad2 = radius * radius;
    if off2 <= rad2 {
        return Some(0.0);
    }
    if ray_dist <= 0.0 || (ray_dist - length) > radius {
        return None;
    }
    let d = rad2 - (off2 - ray_dist * ray_dist);
    if d < 0.0 {
        return None;
    }
    let dist = ray_dist - d.sqrt();
    (dist <= length).then_some(dist)
}

/// `Gu::intersectRaySphere`: the basic test from an origin moved up to the sphere.
pub(crate) fn ray_sphere(origin: Vec3, dir: Vec3, length: f32, center: Vec3, radius: f32) -> Option<f32> {
    let x = origin - center;
    let l = x.dot(x).sqrt() - radius - RAY_SURFACE_OFFSET;
    let l = if l > 0.0 { l } else { 0.0 };
    ray_sphere_basic(origin + dir * l, dir, length - l, center, radius).map(|d| d + l)
}

/// `distancePointSegmentSquaredInternal`.
pub(crate) fn point_segment_squared(p0: Vec3, dir: Vec3, point: Vec3) -> f32 {
    let mut diff = point - p0;
    let t = diff.dot(dir);
    if t > 0.0 {
        let sqr_len = dir.length_squared();
        if t >= sqr_len {
            diff = diff - dir;
        } else {
            diff = diff - dir * (t / sqr_len);
        }
    }
    diff.length_squared()
}

/// `Gu::intersectRayCapsule` (GuIntersectionRayCapsule.h): the origin moved up to the capsule first.
pub(crate) fn ray_capsule(origin: Vec3, dir: Vec3, p0: Vec3, p1: Vec3, radius: f32) -> Option<f32> {
    let mut l = point_segment_squared(p0, p1 - p0, origin).sqrt() - radius;
    if l <= 0.0 {
        return Some(0.0);
    }
    l = if l > RAY_SURFACE_OFFSET { l - RAY_SURFACE_OFFSET } else { 0.0 };
    let (s, n) = super::ray_capsule::intersect(origin + dir * l, dir, p0, p1, radius);
    let t = match n {
        0 => return None,
        1 => s[0],
        _ if s[0] < s[1] => s[0],
        _ => s[1],
    };
    Some(t + l)
}

/// `Gu::sweepSphereVSTri` with `testInitialOverlap`: the impact distance, 0 when the sphere
/// starts touching the triangle.
pub(crate) fn sweep_sphere_vs_tri(tri: &[Vec3; 3], normal: Vec3, center: Vec3, radius: f32, dir: Vec3) -> Option<f32> {
    let edge10 = tri[1] - tri[0];
    let edge20 = tri[2] - tri[0];
    let cp = closest_point_on_triangle(center, tri[0], tri[1], tri[2]);
    if (cp - center).length_squared() <= radius * radius {
        return Some(0.0);
    }
    let mut r = normal * radius;
    if dir.dot(r) >= 0.0 {
        r = -r;
    }
    let (code, t, u, v) = ray_tri_special(center - r, dir, tri[0], edge10, edge20);
    match code {
        0 => return None,
        2 => return (t >= 0.0).then_some(t),
        _ => {}
    }
    let at = || tri[1] * u + tri[2] * v + tri[0] * (1.0 - u - v);
    let (sphere, e0, e1) = if u < 0.0 {
        if v < 0.0 {
            vertex_or_edge(at(), tri, 0, 1, 2)
        } else if u + v > 1.0 {
            vertex_or_edge(at(), tri, 2, 0, 1)
        } else {
            (false, 0, 2)
        }
    } else if v < 0.0 {
        if u + v > 1.0 { vertex_or_edge(at(), tri, 1, 0, 2) } else { (false, 0, 1) }
    } else {
        (false, 1, 2)
    };
    if sphere {
        ray_sphere(center, dir, f32::MAX, tri[e0], radius)
    } else {
        ray_capsule(center, dir, tri[e0], tri[e1], radius).filter(|&t| t >= 0.0)
    }
}

fn vertex_or_edge(point: Vec3, tri: &[Vec3; 3], candidate: usize, a: usize, b: usize) -> (bool, usize, usize) {
    match edge_or_vertex(point, tri, candidate, a, b) {
        Some(other) => (false, candidate, other),
        None => (true, candidate, candidate),
    }
}

/// `PxTriangle::normal`.
pub(crate) fn triangle_normal(tri: &[Vec3; 3]) -> Vec3 {
    let mut n = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
    normalize(&mut n);
    n
}

/// `computeSphereTriImpactData`: the contact point and normal of a sphere stopped at `t`.
pub(crate) fn sphere_impact(center: Vec3, dir: Vec3, t: f32, tri: &[Vec3; 3]) -> (Vec3, Vec3) {
    let at = center + dir * t;
    let hit = closest_point_on_triangle(at, tri[0], tri[1], tri[2]);
    let mut normal = at - hit;
    if normalize(&mut normal) < 1e-3 {
        normal = triangle_normal(tri);
    }
    (hit, normal)
}
