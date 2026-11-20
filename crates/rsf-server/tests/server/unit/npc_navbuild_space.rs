use rsf_physics::v3;
use rsf_server::npc::navbuild::space::*;

fn f(b: u32) -> f32 {
    f32::from_bits(b)
}

/// Ghost ship 5768 in out/npc37/vxform: its `worldToLocalMatrix` and `buildTimeTransform.inverse`.
#[test]
fn ghost_ship_matrices_match_vanilla() {
    let p = v3(f(0xc58b9b50), 0.0, f(0xc40e0060));
    let rot = [-0.0, f(0x3eb0d853), -0.0, f(0x3f703e9d)];
    let s = at_build(p, rot).unwrap();
    let want = [0x3f42eaec, 0x0, 0xbf25f60f, 0x453d93f0, 0x0, 0x3f800000, 0x0, 0x0, 0x3f25f60f, 0x0, 0x3f42eaec, 0x45500a3a];
    for (k, &b) in want.iter().enumerate() {
        assert_eq!(s.world_to_local[k % 4][k / 4], f(b), "w2l m{}{}", k / 4, k % 4);
    }
    let want = [0x3f42eaeb, 0x0, 0xbf25f610, 0x453d93ee, 0x0, 0x3f800000, 0x0, 0x0, 0x3f25f60f, 0x0, 0x3f42eaec, 0x45500a3b];
    for (k, &b) in want.iter().enumerate() {
        assert_eq!(s.build_inv[k % 4][k / 4], f(b), "inverse m{}{}", k / 4, k % 4);
    }
}
