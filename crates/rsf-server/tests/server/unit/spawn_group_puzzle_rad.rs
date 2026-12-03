use bevy_ecs::prelude::*;
use rsf_server::metabolism::radiation::{OwnedZones, PrefabTriggers};
use rsf_server::spawn_group::puzzle_rad::*;
use rsf_server::spawn_group::puzzle_tick::Cfg;
use rsf_server::truth::radiation::Shape;

fn template(name: &str, falloff: f32) -> (String, crate::truth::radiation::RadiationVolume) {
    let v = crate::truth::radiation::RadiationVolume {
        amount: 10.0,
        bypass_armor: false,
        scale_by_armor: false,
        falloff,
        per_axis: None,
        shape: Shape::Sphere(0.5),
        position: [0.0; 3],
        rotation: [0.0; 4],
        lossy_scale: [1.0; 3],
        use_los: false,
        increase_near_center: true,
        min_local_height: None,
        ignore_above_ground: false,
        interest_layers: 131_072,
    };
    (name.to_owned(), v)
}

#[test]
fn harbor_reset_zone_levels_and_sizes() {
    let mut world = World::new();
    let mut p = PrefabTriggers::default();
    p.0.insert(SPHERE_PATH.into(), vec![template("Inner", 1.0), template("Outer", 0.5)]);
    world.insert_resource(p);
    let sender = world.spawn_empty().id();
    let cfg = Cfg { origin: Some(crate::math::Vec3::new(52.0, 4.7, 152.0)), radius: 7.0, radiation_reset: true, ..Default::default() };
    set_amount(&mut world, sender, &cfg, true, 0.5);
    let z = &world.resource::<OwnedZones>().0[&sender];
    assert_eq!((z[0].v.shape, z[1].v.shape), (Shape::Sphere(7.0), Shape::Sphere(10.5)));
    assert_eq!((z[0].v.amount, z[1].v.amount), (1.5, 5.0));
    assert_eq!((z[0].v.min_local_height, z[1].v.min_local_height), (Some(-7.0), Some(-7.0)));
    assert!(z[0].v.bypass_armor && z[1].v.bypass_armor);
    set_amount(&mut world, sender, &cfg, true, 0.0);
    assert!(world.resource::<OwnedZones>().0.is_empty());
    assert!(!world.get::<RadiationZone>(sender).unwrap().active);
}
