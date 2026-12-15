//! The NetworkVisibilityGrid port, against vanilla group ids from out/tap/25675327.

use crate::entity::visibility::{
    GLOBAL_GROUP, MAIN_ISLAND_GROUP, NetworkRange, VisibilityGrid, tile_offsets,
};
use crate::math::Vec3;

#[test]
fn tunnel_npc_lands_in_its_vanilla_group() {
    // Two Tunnel Dwellers of the vanilla capture (entities 4639, 4649) both report group
    // 1077871875 = layer 4, cell (252, 259).
    let g = VisibilityGrid::vanilla();
    for p in [
        Vec3::new(-107.867, -40.177_28, 108.754),
        Vec3::new(-108.06, -40.491_42, 100.55),
    ] {
        assert_eq!(g.group_id(p, 0.0, NetworkRange::Medium), 1_077_871_875);
    }
    assert_eq!(g.deconstruct(1_077_871_875), (252, 259, 4));
}

#[test]
fn surface_layers_follow_the_range() {
    let g = VisibilityGrid::vanilla();
    let p = Vec3::new(0.0, 10.0, 0.0);
    // Medium: 32 m cells, (0,0) is cell 256; Small: 16 m, cell 512; Large: 64 m, cell 128.
    assert_eq!(
        g.deconstruct(g.group_id(p, 10.0, NetworkRange::Medium)),
        (256, 256, 1)
    );
    assert_eq!(
        g.deconstruct(g.group_id(p, 10.0, NetworkRange::Small)),
        (512, 512, 0)
    );
    assert_eq!(
        g.deconstruct(g.group_id(p, 10.0, NetworkRange::Large)),
        (128, 128, 2)
    );
    // Two metres under the terrain is a cave.
    assert_eq!(g.position_to_layer(p, 12.0, NetworkRange::Medium), 3);
    // At 1000 m and up the dungeon layers start.
    assert_eq!(
        g.position_to_layer(Vec3::new(0.0, 1150.0, 0.0), 0.0, NetworkRange::Medium),
        11
    );
    // Past i32/usize range: the top dungeon layer, not an overflow (tools/fuzz).
    for y in [1e30, f32::MAX] {
        assert_eq!(g.position_to_layer(Vec3::new(0.0, y, 0.0), 0.0, NetworkRange::Medium), 14);
    }
    // Where vanilla's `10 + FloorToInt(..)` wraps negative and GetID throws.
    let throws = |y: f32| g.get_id_throws(Vec3::new(0.0, y, 0.0));
    assert!(throws(1e30) && throws(f32::INFINITY) && throws(2.2e11));
    assert!(!throws(1e10) && !throws(1150.0) && !throws(-1e30) && !throws(f32::NAN));
}

#[test]
fn tile_offsets_are_a_disc_nearest_first() {
    assert_eq!(tile_offsets(0), vec![(0, 0)]);
    assert_eq!(tile_offsets(1), vec![(0, 0)]);
    let r2 = tile_offsets(2);
    assert_eq!(r2.len(), 21, "5x5 minus the corners");
    assert_eq!(r2[0], (0, 0));
    let d: Vec<i32> = r2.iter().map(|(x, y)| x * x + y * y).collect();
    assert!(d.windows(2).all(|w| w[0] <= w[1]));
    assert!(!r2.contains(&(2, 2)));
}

#[test]
fn far_visibility_spans_surface_layers_and_caves() {
    let g = VisibilityGrid::vanilla();
    let own = g.group_id(Vec3::new(0.0, 10.0, 0.0), 10.0, NetworkRange::Medium);
    let v = g.visible_from_far(own);
    assert_eq!(&v[..2], &[GLOBAL_GROUP, MAIN_ISLAND_GROUP]);
    // ConvertLayerCoords maps layer-1 cell 256 through its centre (+16 m): layer-0 cell 513.
    assert_eq!(g.deconstruct(v[2]), (513, 513, 0));
    let per_layer = |l| {
        v.iter()
            .filter(|&&id| id >= 1024 && g.deconstruct(id).2 == l)
            .count()
    };
    // Radius 8 on layers 0..2, 4 on the cave layer: vanilla's 230 + 564 GroupEnters per join.
    assert_eq!(
        (per_layer(0), per_layer(1), per_layer(2), per_layer(3)),
        (241, 241, 241, 69)
    );
    let near = g.visible_from_near(own);
    assert_eq!(
        near.len(),
        2 + 3 * 69 + 21,
        "vanilla's 230 high-priority groups"
    );
    assert_eq!(v.len(), 2 + 3 * 241 + 69, "and 794 in all");
    assert!(v.contains(&own));
    let mut dedup = v.clone();
    dedup.sort_unstable();
    dedup.dedup();
    assert_eq!(dedup.len(), v.len());
}

#[test]
fn is_inside_has_switch_tolerance() {
    let g = VisibilityGrid::vanilla();
    let p = Vec3::new(0.0, 10.0, 0.0);
    let id = g.group_id(p, 10.0, NetworkRange::Medium);
    // Cell 256 spans [0, 32) (26139947; 25675327's bounds were shifted by half a cell): 3 m past
    // the edge is within the scene's switchTolerance (sqr < 16), 4 m is not.
    assert!(g.is_inside(id, Vec3::new(35.0, 10.0, 0.0), 10.0, NetworkRange::Medium));
    assert!(!g.is_inside(id, Vec3::new(36.0, 10.0, 0.0), 10.0, NetworkRange::Medium));
    assert!(!g.is_inside(id, Vec3::new(-5.0, 10.0, 0.0), 10.0, NetworkRange::Medium));
}
