use rsf_physics::Quat;
use rsf_physics::terrain::deep_sea::SIZE;
use rsf_server::deep_sea_rad::{SLAB, SLAB_FALLOFF, volume};

#[test]
fn a_slab_falls_off_only_along_its_thin_side() {
    let tf = rsf_server::entity::Transform::default();
    let z = volume(&tf, [2000.0, 0.0, 0.0], [SLAB, SIZE, SIZE]);
    assert_eq!(z.v.per_axis, Some([SLAB_FALLOFF, 0.0, 0.0]));
    assert_eq!(volume(&tf, [0.0; 3], [SIZE; 3]).v.per_axis, Some([0.0; 3]));
    assert_eq!(z.rotation, Quat::IDENTITY);
}
