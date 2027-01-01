//! The lines tools/truth ConvexOracle.cs writes: words in hex, `h` a cooked hull, `c` a placed collider.

use rsf_physics::{Quat, Vec3, quat, v3};

use crate::convex::Hull;

pub fn hex(w: &str) -> u32 {
    u32::from_str_radix(w, 16).expect("hex word")
}

pub fn vec3(w: &[&str]) -> Vec3 {
    let f = |i: usize| f32::from_bits(hex(w[i]));
    v3(f(0), f(1), f(2))
}

/// An `h` line's fields after its id; the mass words and the hill-climbing tables are not in it.
pub fn hull_line(w: &[&str]) -> Hull {
    let words = |from: usize, n: usize| w[from..from + n].iter().map(|x| hex(x)).collect::<Vec<u32>>();
    let np: usize = w[15].parse().expect("polygons");
    let nv: usize = w[16 + 5 * np].parse().expect("vertices");
    let index = w[17 + 5 * np + 3 * nv].as_bytes().chunks(2).map(|b| hex(std::str::from_utf8(b).expect("index")) as u8).collect();
    Hull {
        nb_edges: hex(w[1]) & 0xffff,
        aabb: words(2, 6),
        com: words(8, 3),
        internal: words(11, 4),
        polygons: words(16, 5 * np).chunks(5).map(<[u32]>::to_vec).collect(),
        vertices: words(17 + 5 * np, 3 * nv),
        index,
        mass_info: Vec::new(),
        tables: None,
    }
}

/// A `c` line's position, rotation and `PxMeshScale`.
pub fn pose_line(w: &[&str]) -> (Vec3, Quat, Vec3) {
    let q = vec3(&w[7..]);
    (vec3(&w[4..]), quat(q.x, q.y, q.z, f32::from_bits(hex(w[10]))), vec3(&w[11..]))
}
