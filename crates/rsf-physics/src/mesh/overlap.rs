//! A sphere against a static `MeshCollider` as PhysX 4.1's `intersectSphereVsMesh_BV4` decides it for
//! `Physics.CheckSphere` / `OverlapSphere`: in mesh space, squared distances, touching counts. A sphere tangent to a
//! wall is decided by these roundings. Oracle: `rsf-physx`'s `mesh-sweep-check` with `OVERLAP=1`.

use super::TriMesh;
use super::box_cull::BoxCull;
use super::frame::MeshFrame;
use crate::math::physx::{quat_normalized_seq, rotate_inv};
use crate::math::{Aabb, Quat, Vec3, v3};
use crate::narrow::aos;

/// Whether the sphere touches the mesh; `scale` is the `PxMeshScale`.
pub fn overlap_sphere(mesh: &TriMesh, position: Vec3, rotation: Quat, scale: Vec3, center: Vec3, radius: f32) -> bool {
    let radius2 = radius * radius;
    if scale == Vec3::ONE {
        let c = MeshFrame::new(position, rotation).local_point(center);
        let touches = |tri| sphere_triangle(c, radius2, tri);
        return match mesh.bv4() {
            Some(tree) => tree.overlap(|c2, e2| sphere_meets_node(c, radius2, c2, e2), |i| touches(tree.triangle(i))),
            None => any_near(mesh, c, v3(radius, radius, radius), touches),
        };
    }
    // `IntersectSphereVsMeshCallback`: the triangles scaled, the sphere in pose space.
    let c = rotate_inv(quat_normalized_seq(rotation), center - position);
    let flip = scale.x * scale.y * scale.z < 0.0;
    let touches = |[a, b, c2]: [Vec3; 3]| {
        let [b, c2] = if flip { [c2, b] } else { [b, c2] };
        distance_squared_aos(c, a.mul_elem(scale), b.mul_elem(scale), c2.mul_elem(scale)) <= radius2
    };
    let cull = BoxCull::new(center, radius, position, rotation, scale);
    let reaches = |tri| cull.meets_triangle(tri) && touches(tri);
    if let Some(tree) = mesh.bv4() {
        return tree.overlap(|c2, e2| cull.meets_node(c2, e2), |i| reaches(tree.triangle(i)));
    }
    let inv = v3(1.0 / scale.x, 1.0 / scale.y, 1.0 / scale.z);
    any_near(mesh, c.mul_elem(inv), v3((radius * inv.x).abs(), (radius * inv.y).abs(), (radius * inv.z).abs()), reaches)
}

fn any_near(mesh: &TriMesh, center: Vec3, extents: Vec3, touches: impl Fn([Vec3; 3]) -> bool) -> bool {
    let pad = |c: f32, e: f32| e + 1e-5 * (1.0 + c.abs() + e);
    let e = v3(pad(center.x, extents.x), pad(center.y, extents.y), pad(center.z, extents.z));
    let mut hit = false;
    mesh.bvh().query(&Aabb { min: center - e, max: center + e }, |i| hit = hit || touches(mesh.triangle(i)));
    hit
}

/// `BV4_SphereAABBOverlap` over a node's doubled centre and extents (`OPC_SLABS_GET_CE2Q`).
fn sphere_meets_node(center: Vec3, radius2: f32, c2: [f32; 3], e2: [f32; 3]) -> bool {
    let c = [center.x * 2.0, center.y * 2.0, center.z * 2.0];
    let d: [f32; 3] = std::array::from_fn(|a| {
        let offset = c[a] - c2[a];
        offset - offset.min(e2[a]).max(-e2[a])
    });
    radius2 * 4.0 >= d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

/// `__SphereTriangle`.
fn sphere_triangle(center: Vec3, radius2: f32, [a, b, c]: [Vec3; 3]) -> bool {
    (a - center).length_squared() <= radius2 || (closest_point(center, a, b, c) - center).length_squared() <= radius2
}

/// `closestPtPointTriangle2`.
fn closest_point(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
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
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// `Gu::distancePointTriangleSquared` over `Ps::aos`: other region tests and another `V3Dot` than [`closest_point`].
fn distance_squared_aos(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let (ab, ac, bc) = (b - a, c - a, c - b);
    let (ap, bp, cp) = (p - a, p - b, p - c);
    let (d1, d2) = (aos::dot(ab, ap), aos::dot(ac, ap));
    let (d3, d4) = (aos::dot(ab, bp), aos::dot(ac, bp));
    let (d5, d6) = (aos::dot(ab, cp), aos::dot(ac, cp));
    let (unom, udenom) = (d4 - d3, d5 - d6);
    let closest = 'q: {
        if 0.0 > d1 && 0.0 > d2 {
            break 'q a;
        }
        if d3 >= 0.0 && d3 >= d4 {
            break 'q b;
        }
        if d6 >= 0.0 && d6 >= d5 {
            break 'q c;
        }
        let vc = d1 * d4 - d3 * d2;
        if 0.0 > vc && d1 >= 0.0 && 0.0 > d3 {
            break 'q a + ab * (d1 / (d1 - d3));
        }
        let va = d3 * d6 - d5 * d4;
        if 0.0 > va && d4 >= d3 && d5 >= d6 {
            break 'q b + bc * (unom / (unom + udenom));
        }
        let vb = d5 * d2 - d1 * d6;
        if 0.0 > vb && d2 >= 0.0 && 0.0 > d6 {
            break 'q a + ac * (d2 / (d2 - d6));
        }
        let denom = 1.0 / (va + (vb + vc));
        a + (ab * (vb * denom) + ac * (vc * denom))
    };
    let v = p - closest;
    aos::dot(v, v)
}

#[cfg(test)]
#[path = "overlap_tests.rs"]
mod tests;
