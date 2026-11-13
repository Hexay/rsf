use super::{Leaf, StaticTree};

fn hex(v: [f32; 6]) -> String {
    v.map(|f| format!("{:08x}", f.to_bits())).join(" ")
}

/// Root 2 holds leaf 0 (the terrain, low) and leaf 1 (a box above it).
fn tree() -> StaticTree {
    let dump = format!(
        "pruner root 2 count 3\nn 2 0 1 -1 1 1 {}\nn 0 7 0 2 0 5 {}\nn 1 8 0 2 0 5 {}\nleaf 0 0 0 TerrainCollider 23 0 - Terrain\nleaf 1 0 0 BoxCollider 16 0 - a\n",
        hex([-10.0, -10.0, -10.0, 10.0, 10.0, 10.0]),
        hex([-10.0, -10.0, -10.0, 10.0, 0.0, 10.0]),
        hex([-1.0, 5.0, -1.0, 1.0, 7.0, 1.0]),
    );
    StaticTree::parse(&dump, &[]).unwrap_or_else(|e| panic!("{e}")).0
}

fn order(t: &StaticTree, dir: [f32; 3]) -> Vec<u32> {
    let mut out = Vec::new();
    t.walk_ray([0.0, 8.0 * -dir[1].signum(), 0.0], dir, 100.0, |n, _| {
        out.push(n);
        None
    });
    out
}

#[test]
fn the_child_nearer_along_the_ray_goes_first() {
    let t = tree();
    assert_eq!(t.nodes[0].leaf, Leaf::Terrain);
    assert_eq!(order(&t, [0.0, -1.0, 0.0]), [1, 0]);
    assert_eq!(order(&t, [0.0, 1.0, 0.0]), [0, 1]);
}

#[test]
fn a_shrunk_distance_prunes_popped_nodes() {
    let t = tree();
    let mut seen = Vec::new();
    t.walk_ray([0.0, 8.0, 0.0], [0.0, -1.0, 0.0], 100.0, |n, _| {
        seen.push(n);
        Some(1.0)
    });
    assert_eq!(seen, [1]);
}
