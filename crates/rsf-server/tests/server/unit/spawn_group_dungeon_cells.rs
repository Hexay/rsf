use rsf_server::spawn_group::dungeon_cells::*;
use rsf_server::math::Vec3;

// vanilla's scene dump (out/physics/26139947/scene.1000.12345.txt): one boot's layout
#[test]
fn names_match_a_vanilla_layout() {
    let v = |x: f32, z: f32| Vec3::new(x, 1025.0, z);
    let cells = [v(-268.0, -280.0), v(-268.0, -292.0), v(-268.0, -268.0), v(-280.0, -268.0), v(-292.0, -268.0), v(-292.0, -280.0), v(-292.0, -292.0), v(-292.0, -304.0), v(-292.0, -316.0), v(-292.0, -328.0), v(-304.0, -304.0)];
    let want = ["straight_ns", "collapse_s", "dungeon_corner_sw", "straight_ew", "dungeon_corner_se", "straight_ns", "straight_ns", "t_junction_nws", "straight_ns", "exit_n", "collapse_w"];
    for (c, w) in cells.iter().zip(want) {
        assert_eq!(cell_path(&cells, *c, c.z == -328.0, 12.0), format!("{DIR}mine_tnl_{w}.prefab"));
    }
}
