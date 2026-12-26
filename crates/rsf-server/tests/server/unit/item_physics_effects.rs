use rsf_server::item_physics::effects::*;
use rsf_physics::Vec3 as PVec3;

#[test]
fn a_landing_signals_once_then_waits_out_its_spacing() {
    let mut fx = PhysicsEffects::new(0.0);
    let down = rsf_physics::v3(0.0, -6.2, 0.0);
    assert_eq!(on_contact(&mut fx, 0.05, true, down, PVec3::ZERO), None, "enableDelay");
    fx.touching = false;
    let first = on_contact(&mut fx, 0.35, true, down, PVec3::ZERO);
    let m: f32 = first.expect("a landing").parse().unwrap();
    assert!((m - 0.341).abs() < 1e-5, "{m}");
    assert_eq!(on_contact(&mut fx, 0.4, true, down, PVec3::ZERO), None, "still touching");
    fx.touching = false;
    let far = rsf_physics::v3(1.0, 0.0, 0.0);
    assert_eq!(on_contact(&mut fx, 0.44, true, down, far), None, "minTimeBetweenEffects");
    fx.touching = false;
    assert!(on_contact(&mut fx, 0.46, true, down, far).is_some(), "generic_world.prefab's 0.1 s");
}
