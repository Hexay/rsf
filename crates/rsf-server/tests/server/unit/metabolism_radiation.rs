use bevy_ecs::prelude::*;
use rsf_physics::{Quat, v3};

use rsf_server::metabolism::radiation::*;
use rsf_server::truth::radiation::{RadiationVolume, Shape};

fn sphere(r: f32, falloff: f32, amount: f32) -> Zone {
    Zone {
        v: RadiationVolume {
            amount,
            bypass_armor: false,
            scale_by_armor: false,
            falloff,
            per_axis: None,
            shape: Shape::Sphere(r),
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            lossy_scale: [1.0; 3],
            use_los: false,
            increase_near_center: true,
            min_local_height: None,
            ignore_above_ground: false,
            interest_layers: 131_072,
        },
        position: v3(0.0, 0.0, 0.0),
        rotation: Quat::IDENTITY,
        lossy_scale: v3(1.0, 1.0, 1.0),
    }
}

#[test]
fn sphere_fades_in_over_the_falloff_and_protection_subtracts() {
    let world = World::new();
    let z = sphere(60.0, 0.2, 2.0);
    let at = |d: f32, prot: f32| radiation_for_position(&world, &z, v3(d, 0.0, 0.0), prot, Entity::PLACEHOLDER);
    assert_eq!(at(61.0, 0.0), 0.0);
    assert_eq!(at(30.0, 0.0), 2.0);
    assert!((at(54.0, 0.0) - 1.0).abs() < 1e-5);
    assert_eq!(at(30.0, 5.0), 0.0);
}
