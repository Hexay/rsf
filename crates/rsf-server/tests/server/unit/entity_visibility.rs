use rsf_server::entity::visibility::{NetworkRange, VisibilityGrid};
use rsf_server::math::Vec3;

/// Layer.PositionToGrid evaluates in double: vanilla taps' GroupChanges at f32/f64-disagreeing
/// positions (hunt-13/s28 ent 38630, rtclocks2-contacts' s6 ent 31994).
#[test]
fn position_to_grid_is_double() {
    let g = VisibilityGrid::vanilla();
    let cell_x = |bits: u32, range| {
        let pos = Vec3::new(f32::from_bits(bits), 10.0, 0.0);
        g.deconstruct(g.group_id(pos, pos.y, range)).0
    };
    assert_eq!(cell_x(0xc418_0001, NetworkRange::Medium), 236); // -608.00006 on layer 1: f32 gives 237
    assert_eq!(cell_x(0x442f_fff9, NetworkRange::Large), 138); // 703.99957 on layer 2: f32 gives 139
}
