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
    assert_eq!(t.leaves[0], Leaf::Terrain);
    assert_eq!(order(&t, [0.0, -1.0, 0.0]), [1, 0]);
    assert_eq!(order(&t, [0.0, 1.0, 0.0]), [0, 1]);
}

fn ball(y: f32) -> crate::shape::Collider {
    crate::shape::Collider { geom: crate::shape::Geom::Sphere { center: crate::math::v3(0.0, y, 0.0), radius: 1.0 }, layer: 16, owner: 7, px: None }
}

/// Leaf 1 is a capture's entity sphere at y 6.
fn entity_tree() -> StaticTree {
    let dump = format!(
        "pruner root 2 count 3\nn 2 0 1 -1 1 1 {}\nn 0 7 0 2 0 5 {}\nn 1 8 0 2 0 5 {}\nleaf 0 0 0 TerrainCollider 23 0 - Terrain\nleaf 1 0 0 SphereCollider 16 0 a.prefab,0 a\n",
        hex([-10.0, -10.0, -10.0, 10.0, 10.0, 10.0]),
        hex([-10.0, -10.0, -10.0, 10.0, 0.0, 10.0]),
        hex([-1.01, 4.99, -1.01, 1.01, 7.01, 1.01]),
    );
    let (t, stats) = StaticTree::parse(&dump, &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(stats.entity_leaves, 1);
    t
}

#[test]
fn a_sync_moves_each_entity_collider_once_in_creation_order() {
    let mut set = crate::world::dynamic::DynamicSet::default();
    set.set_static_tree(Some(entity_tree()));
    let (a, b) = (set.insert(ball(20.0), false), set.insert(ball(20.0), false));
    for (h, y) in [(b, 21.0), (a, 21.0), (b, 22.0), (a, 22.0)] {
        set.set_geom(h, ball(y).geom, None);
    }
    assert!(set.static_moves_pending());
    set.flush_static_moves();
    assert!(!set.static_moves_pending());
    let t = set.static_tree().unwrap_or_else(|| panic!("tree"));
    // An empty set's first two inserts take slots 0 (a) and 1 (b).
    let node = |slot: u32| t.leaves.iter().position(|l| *l == Leaf::Entity(slot)).unwrap_or_else(|| panic!("leaf")) as i32;
    let parent = t.tree.nodes[node(0) as usize].parent;
    assert_eq!((t.tree.nodes[parent as usize].c1, t.tree.nodes[parent as usize].c2), (node(0), node(1)));
}

#[test]
fn a_sphere_past_a_boxs_corner_misses_the_node_its_aabb_meets() {
    let mut t = tree();
    t.tree.set_layers(1, 1 << 16);
    let reached = |test: &super::NodeTest| {
        let mut out = Vec::new();
        t.walk_overlap(1 << 16, test, |l| {
            out.push(l);
            false
        });
        out
    };
    let ball = crate::shape::Volume::Sphere { center: crate::math::v3(1.9, 7.9, 0.0), radius: 1.0 };
    assert_eq!(reached(&super::NodeTest::bounds(&ball)), [t.leaves[1]]);
    assert!(reached(&super::NodeTest::query(&ball)).is_empty());
    let touching = crate::shape::Volume::Sphere { center: crate::math::v3(2.0, 6.0, 0.0), radius: 1.0 };
    assert_eq!(reached(&super::NodeTest::query(&touching)), [t.leaves[1]]);
}

#[test]
fn a_capsule_and_a_box_reach_one_percent_past_their_size_and_a_sphere_does_not() {
    use crate::math::{Aabb, Quat, quat, v3};
    use crate::shape::Volume;
    let node = Aabb::new(v3(-1.0, -1.0, -1.0), v3(1.0, 1.0, 1.0));
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let quarter = quat(0.0, 0.0, half, half);
    let sphere = |gap: f32| Volume::Sphere { center: v3(2.0 + gap, 0.0, 0.0), radius: 1.0 };
    let upright = |gap: f32| Volume::Capsule { a: v3(2.0 + gap, -3.0, 0.0), b: v3(2.0 + gap, 3.0, 0.0), radius: 1.0 };
    let cube = |gap: f32, rotation: Quat| Volume::Box(crate::narrow::gjk::Obb { center: v3(2.0 + gap, 0.0, 0.0), rotation, half: v3(1.0, 1.0, 1.0) });
    let meets = |v: Volume| super::NodeTest::query(&v).meets(&node);
    assert!(meets(sphere(0.0)) && !meets(sphere(0.005)));
    assert!(meets(upright(0.005)) && !meets(upright(0.015)));
    assert!(meets(cube(0.005, Quat::IDENTITY)) && !meets(cube(0.015, Quat::IDENTITY)));
    assert!(meets(cube(0.005, quarter)) && !meets(cube(0.015, quarter)));
}

#[test]
fn a_turned_box_past_a_nodes_corner_or_edge_misses_it() {
    use crate::math::{Aabb, Quat, v3};
    let node = Aabb::new(v3(-1.0, -1.0, -1.0), v3(1.0, 1.0, 1.0));
    let turned = |axis: crate::math::Vec3, angle: f32, center| {
        let (s, c) = (angle * 0.5).sin_cos();
        let rotation = Quat { x: axis.x * s, y: axis.y * s, z: axis.z * s, w: c };
        crate::shape::Volume::Box(crate::narrow::gjk::Obb { center, rotation, half: v3(0.1, 0.1, 3.0) })
    };
    // A rod leaning sideways across the node's vertical edge: only a cross of two edges separates them.
    let lean = v3(std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2, 0.0);
    for (out, hit) in [(1.05, true), (1.3, false)] {
        let rod = turned(lean, 0.8, v3(out, out, 0.0));
        assert_eq!(super::NodeTest::query(&rod).meets(&node), hit, "{out}");
        assert!(super::NodeTest::bounds(&rod).meets(&node));
    }
}

#[test]
fn an_entity_collider_far_off_the_map_gets_a_new_proxy() {
    let mut t = entity_tree();
    let far = ball(1e30);
    t.add_entity(4, &far, &far.geom.aabb());
    assert_eq!(t.entities.created, 1);
}

#[test]
fn an_entity_collider_takes_the_captures_leaf_else_a_new_proxy() {
    let mut t = entity_tree();
    let (a, b) = (ball(6.0), ball(-30.0));
    assert_eq!(t.add_entity(4, &a, &a.geom.aabb()), 1);
    assert_eq!(t.leaves[1], Leaf::Entity(4));
    let p = t.add_entity(5, &b, &b.geom.aabb());
    assert!(p > 2 && t.tree.nodes[p as usize].is_leaf());
    let mut seen = Vec::new();
    t.walk_ray([0.0, -40.0, 0.0], [0.0, 1.0, 0.0], 100.0, |_, l| {
        seen.push(l);
        None
    });
    // The new leaf pairs with the slim entity box (a smaller union than the terrain's), whose
    // centre is below the terrain's.
    assert_eq!(seen, [Leaf::Entity(5), Leaf::Entity(4), Leaf::Terrain]);
    let mut preorder = Vec::new();
    let mut stack = vec![t.tree.root];
    while let Some(i) = stack.pop() {
        let n = t.tree.nodes[i as usize];
        if n.is_leaf() {
            preorder.push(i);
        } else {
            stack.extend([n.c2, n.c1]);
        }
    }
    let mut by_key: Vec<i32> = preorder.iter().rev().copied().collect();
    by_key.sort_by_key(|&i| t.overlap_key(i));
    assert_eq!(by_key, preorder);
    let mut walked = Vec::new();
    let all = crate::math::Aabb::new(crate::math::v3(-50.0, -50.0, -50.0), crate::math::v3(50.0, 50.0, 50.0));
    t.walk_overlap(-1, &super::NodeTest::Bounds(all), |l| {
        walked.push(l);
        false
    });
    assert_eq!(walked, preorder.iter().map(|&i| t.leaves[i as usize]).collect::<Vec<_>>());
    walked.clear();
    t.walk_overlap(1 << 16, &super::NodeTest::Bounds(all), |l| {
        walked.push(l);
        false
    });
    let on_mask: Vec<_> = preorder.iter().map(|&i| t.leaves[i as usize]).filter(|&l| l != Leaf::Terrain).collect();
    assert_eq!((walked.len(), &walked), (2, &on_mask), "the terrain is not on the mask");
    t.remove_entity(1);
    t.move_entity(p, &ball(20.0), &ball(20.0).geom.aabb());
    seen.clear();
    t.walk_ray([0.0, -40.0, 0.0], [0.0, 1.0, 0.0], 100.0, |_, l| {
        seen.push(l);
        None
    });
    assert_eq!(seen, [Leaf::Terrain, Leaf::Entity(5)]);
}

/// A slope over a slab buried 0.3 deep; `top` places the terrain's node centre above or below the slab's.
fn slope_over_slab(top: f32) -> crate::world::PhysicsWorld {
    use crate::math::{Quat, v3};
    let data: Vec<i16> = (0..65 * 65i16).map(|i| 16383 + 30 * (i % 65 - 32) + 20 * (i / 65 - 32)).collect();
    let slab = crate::narrow::gjk::Obb { center: v3(0.0, -1.3, 0.0), rotation: Quat::IDENTITY, half: v3(5.0, 1.0, 5.0) };
    let slab = crate::shape::Collider { geom: crate::shape::Geom::Box(slab), layer: crate::layers::layer::WORLD, owner: 0, px: None };
    let mut w = crate::world::PhysicsWorld::new(crate::terrain::Terrain::new(256, data.clone(), &data), vec![slab]);
    let dump = format!(
        "pruner root 2 count 3\nn 2 0 1 -1 1 1 {}\nn 0 7 0 2 0 5 {}\nn 1 8 0 2 0 5 {}\nleaf 0 0 0 TerrainCollider 23 0 - Terrain\nleaf 1 0 0 BoxCollider 16 0 - a\n",
        hex([-128.0, -900.0, -128.0, 128.0, 900.0, 128.0]),
        hex([-128.0, -900.0, -128.0, 128.0, top, 128.0]),
        hex([-5.05, -2.31, -5.05, 5.05, -0.29, 5.05]),
    );
    let stats = w.set_static_tree(&dump).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(stats.matched, 2);
    w
}

#[test]
fn a_collider_tested_before_the_terrain_shortens_its_ray() {
    use crate::math::v3;
    let (slab_first, terrain_first) = (slope_over_slab(100.0), slope_over_slab(1000.0));
    let all = crate::world::QueryFilter::default();
    let slab_only = crate::world::QueryFilter::mask(crate::layers::bit(crate::layers::layer::WORLD));
    let field = slab_first.terrain.as_ref().unwrap_or_else(|| panic!("terrain")).heightfield();
    let mut moved = 0;
    for i in 0..400u16 {
        let (x, z) = (f32::from(i % 20) * 0.031, f32::from(i / 20) * 0.029);
        let (from, dir) = (v3(x, 1.0, z), v3(x * 0.3 - 0.1, -1.0, z * 0.5 - 0.1).normalize_or_zero());
        let past = slab_first.raycast(from, dir, 1.7, &slab_only).unwrap_or_else(|| panic!("slab")).distance;
        let alone = |reach: f32| field.cast(0.0, from, dir, reach).map(|h| (h.t, h.point));
        let taken = |w: &crate::world::PhysicsWorld| w.raycast_terrain_in_order(from, dir, 1.7, &all).map(|h| (h.distance, h.point));
        assert!(alone(past).is_some());
        assert_eq!(taken(&slab_first), alone(past));
        assert_eq!(taken(&terrain_first), alone(1.7));
        moved += u32::from(alone(past) != alone(1.7));
    }
    assert!(moved > 0);
    assert!(slab_first.raycast_terrain_in_order(v3(0.0, -0.2, 0.0), v3(0.0, -1.0, 0.0), 2.0, &all).is_none());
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
