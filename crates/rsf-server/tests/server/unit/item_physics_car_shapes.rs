use rsf_physics::{Vec3, quat, v3};
use rsf_server::item_physics::physx::car_shapes::{ShapeChange, WheelRig, shape_change, vehicle_wheels};
use rsf_server::vehicle::conditionals::body_data::WheelFields;
use rsf_unity::unity::transform::Local;

/// A 1 m box: simulated and queried (0x0b), or a trigger (0x0e).
fn cube(trigger: bool, x: f32) -> Vec<u32> {
    let pose = [0.0, 0.0, 0.0, 1.0, x, 0.0, 0.0].map(f32::to_bits);
    [vec![3, if trigger { 0x0e } else { 0x0b }], pose.to_vec(), vec![0.5f32.to_bits(); 3]].concat()
}

#[test]
fn a_trigger_joining_or_leaving_is_a_mass_round_and_a_solid_a_rebuild() {
    let bare = vec![cube(false, 0.0), cube(false, 1.0)];
    let with = |c: Vec<u32>| [bare.clone(), vec![c]].concat();
    assert_eq!(shape_change(&bare, &bare), ShapeChange::None);
    assert_eq!(shape_change(&bare, &with(cube(true, 2.0))), ShapeChange::MassRound);
    assert_eq!(shape_change(&with(cube(true, 2.0)), &bare), ShapeChange::MassRound);
    assert_eq!(shape_change(&bare, &with(cube(false, 2.0))), ShapeChange::Rebuild);
    assert_eq!(shape_change(&with(cube(false, 2.0)), &bare), ShapeChange::Rebuild);
}

/// What a round recomputes: the shares follow the centre of mass, and each wheel keeps its place in the world.
#[test]
fn the_wheels_follow_the_centre_of_mass() {
    let fields = WheelFields {
        center: Vec3::ZERO,
        radius: 0.5,
        suspension_distance: 0.25,
        target_position: 0.25,
        force_app_point_distance: 0.0,
        mass: 25.0,
        damping_rate: 0.25,
        spring: 20000.0,
        damper: 2500.0,
        friction: [[0.0; 5]; 2],
    };
    let at = |x: f32, y: f32, z: f32| Local { position: v3(x, y, z), rotation: quat(0.0, 0.0, 0.0, 1.0), scale: Vec3::ONE };
    let rigs = [(-1.0, 2.0), (1.0, 2.0), (-1.0, -2.0), (1.0, -2.0)].map(|(x, z)| WheelRig { levels: vec![at(x, 0.0, z)], layer: 0, fields });
    let car = [at(0.0, 0.0, 0.0)];
    let wheels = |z: f32| vehicle_wheels(&car, &rigs, v3(0.0, 0.5, z), 1000.0, 0).unwrap();
    let (even, front) = (wheels(0.0), wheels(1.0));
    assert_eq!(even.iter().map(|w| w.sprung_mass).collect::<Vec<_>>(), [250.0; 4]);
    // PhysX's own shares, an ulp off the ideal 375 and 125
    let from_com = [[-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [-1.0, 0.0, -3.0], [1.0, 0.0, -3.0]];
    let shares = rsf_physx::vehicle::sprung_masses(&from_com, [0.0; 3], 1000.0, 1).unwrap();
    assert_eq!(front.iter().map(|w| w.sprung_mass).collect::<Vec<_>>(), shares);
    assert_eq!(shares.iter().map(|m| m.round()).collect::<Vec<_>>(), [375.0, 375.0, 125.0, 125.0]);
    assert!(even.iter().zip(&front).all(|(a, b)| b.centre == [a.centre[0], a.centre[1], a.centre[2] - 1.0]));
}
