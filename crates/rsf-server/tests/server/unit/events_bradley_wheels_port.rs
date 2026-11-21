use rsf_server::events::bradley::wheels_port::*;

fn side(grounded: &[bool]) -> Vec<Wheel> {
    grounded.iter().map(|&g| Wheel { grounded: g, ..Default::default() }).collect()
}

#[test]
fn motor_torque_scales_grounded_wheels_by_integer_share() {
    let mut w = Wheels { left: side(&[true, true, false, false, false]), right: side(&[false; 3]) };
    set_motor_torque(&mut w, 2.0, false, 100.0);
    // throttle clamps to 1; 5 wheels / 2 grounded = 2 (integer division), not 2.5
    assert_eq!(w.left.iter().map(|x| x.motor_torque).collect::<Vec<_>>(), [200.0, 200.0, 100.0, 100.0, 100.0]);
    set_motor_torque(&mut w, -0.5, true, 100.0);
    assert!(w.right.iter().all(|x| x.motor_torque == -50.0));
}

#[test]
fn brakes_and_friction_hit_both_sides() {
    let mut w = Wheels { left: side(&[true; 2]), right: side(&[true; 2]) };
    apply_brakes(&mut w, 1000.0, 1.0);
    scale_sideways_friction(&mut w, 0.5);
    assert!(w.left.iter().chain(&w.right).all(|x| x.brake_torque == 1000.0 && x.sideways_stiffness == 1.125));
    apply_brake_torque(&mut w, 1000.0, 0.0, true);
    assert!(w.right.iter().all(|x| x.brake_torque == 0.0) && w.left.iter().all(|x| x.brake_torque == 1000.0));
}
