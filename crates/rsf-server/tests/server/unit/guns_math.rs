use rsf_server::guns::math::*;
use rsf_physics::Vec3 as PVec3;

#[test]
fn ulp_steps_move_to_the_neighbouring_float() {
    assert_eq!(increment(1.0), f32::from_bits(1.0f32.to_bits() + 1));
    assert_eq!(decrement(1.0), f32::from_bits(1.0f32.to_bits() - 1));
    assert_eq!(increment(-1.0), f32::from_bits((-1.0f32).to_bits() - 1));
    assert!(decrement(0.0) < 0.0);
}

#[test]
fn an_eighth_of_a_second_is_four_whole_steps() {
    let (mut p, mut v, mut part) = (PVec3::ZERO, rsf_physics::v3(0.0, 0.0, 100.0), 0.0);
    simulate(&mut p, &mut v, &mut part, 0.125, GRAVITY, 0.0);
    assert!(
        (p.z - 12.5).abs() < 1e-4 && part.abs() < 1e-6,
        "{p:?} {part}"
    );
    assert!((v.y + 9.81 * 0.125).abs() < 1e-4);
}
