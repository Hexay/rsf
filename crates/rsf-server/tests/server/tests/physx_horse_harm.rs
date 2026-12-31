//! A ridden horse in deep water, off a height and into a barricade, on the PhysX scene (`rsf.physx.rides`).

use bevy_ecs::prelude::*;

use super::physx_horse::Rider;
use super::physx_player_boat::one_scene;
use crate::math::Vec3;
use rsf_vehicle::input::button::FORWARD;

/// `Reserved13`: swimming; `Reserved19`: wading.
const SWIMMING: i32 = 0x40_0000;
const WADING: i32 = i32::MIN;
const BARRICADE: &str = "assets/prefabs/deployable/barricades/barricade.concrete.prefab";

fn deep(w: &World) -> Vec3 {
    let h = &w.resource::<crate::world::WorldInfo>().height;
    let spots = (-12..12i8).flat_map(|x| (-12..12i8).map(move |z| (f32::from(x) * 40.0, f32::from(z) * 40.0)));
    let (x, z) = spots.into_iter().find(|&(x, z)| h.height(x, z) < -12.0).expect("deep water");
    Vec3::new(x, -1.0, z)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_ridden_horse_swims_and_drowns_when_spent() {
    let _lock = one_scene();
    let mut r = Rider::mounted();
    let at = deep(r.h.sim.world());
    r.put(at);
    r.hold(0, 48);
    let from = r.at().position;
    println!("\nhorse: floats at {:.2}", from.y);
    assert!(r.has(SWIMMING) && r.has(WADING), "neither swims nor wades at {}", from.y);
    r.hold(FORWARD, 96);
    let to = r.at().position;
    let gone = (to.x - from.x).hypot(to.z - from.z);
    println!("horse: swam {gone:.2} m in 6 s, now at {:.2}, {:.2} m/s", to.y, r.speed());
    assert!((-3.0..0.5).contains(&to.y), "at {} in 12 m of water", to.y);
    assert!(gone > 3.0 && r.rides(), "swam {gone} m");
    let before = r.health(r.horse);
    r.h.sim.world_mut().get_mut::<crate::vehicle::engine::Engine>(r.horse).unwrap().0.horse.stamina = 0.0;
    r.hold(0, 8);
    let first = before - r.health(r.horse);
    r.hold(0, 32);
    let second = before - r.health(r.horse);
    println!("horse: {before:.0} health, drowning took {first:.1}, then {second:.1}");
    assert_eq!((first, second), (75.0, 150.0), "every 2 s, unprotected");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_horse_that_drowns_is_gone_and_the_server_goes_on() {
    let _lock = one_scene();
    let mut r = Rider::mounted();
    let at = deep(r.h.sim.world());
    r.put(at);
    r.hold(0, 32);
    let w = r.h.sim.world_mut();
    w.get_mut::<crate::vehicle::engine::Engine>(r.horse).unwrap().0.horse.stamina = 0.0;
    w.get_mut::<crate::combat::hurt::Combat>(r.horse).unwrap().health = 50.0;
    r.hold(0, 64);
    assert!(r.h.sim.world().get_entity(r.horse).is_err(), "still there");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_fall_hurts_the_horse_and_throws_its_rider() {
    let _lock = one_scene();
    let mut r = Rider::mounted();
    let ground = r.at().position;
    let (horse, player) = (r.health(r.horse), r.health(r.player));
    r.put(Vec3::new(ground.x, ground.y + 6.0, ground.z));
    let mut last = 0.0f32;
    for _ in 0..32 {
        let v = crate::vehicle::car_px::velocity(r.h.sim.world(), r.horse).unwrap().y;
        last = last.min(v);
        r.hold(0, 1);
    }
    let (lost, hurt) = (horse - r.health(r.horse), player - r.health(r.player));
    println!("\nhorse: hit the ground at {last:.2} m/s or more, lost {lost:.1}, its rider {hurt:.1}");
    // (impact speed - 5) * 10 to the horse, a quarter of what is past 30 to the rider, thrown past 100
    assert!(lost > (-last - 5.0) * 10.0 - 1.0 && lost > 100.0, "{lost} for {last} m/s");
    assert!((hurt - (lost - 30.0) / 4.0).abs() < 1.0, "the rider lost {hurt}");
    assert!(!r.rides(), "still in the saddle");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_crash_hurts_the_horse_and_throws_its_rider() {
    let _lock = one_scene();
    let mut r = Rider::mounted();
    let at = r.at().position;
    let w = r.h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(BARRICADE).expect(BARRICADE);
    crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y, at.z + 5.0), Vec3::ZERO).unwrap();
    r.hold(0, 4);
    let (horse, player) = (r.health(r.horse), r.health(r.player));
    crate::item_physics::physx::cars::with_car(r.h.sim.world_mut(), r.horse, |px, c| px.set_velocity(c.id, [0.0, 0.0, 20.0], [0.0; 3]));
    // the first damage tick: thrown there, the rider is spared the riderless horse's next touch
    for _ in 0..16 {
        r.hold(FORWARD, 1);
        if r.health(r.horse) < horse {
            break;
        }
    }
    let (lost, hurt) = (horse - r.health(r.horse), player - r.health(r.player));
    println!("\nhorse: lost {lost:.1} at the barricade, its rider {hurt:.1}, now {:.2} m on", r.at().position.z - at.z);
    // 600 kg at 20 m/s: 12000 of 5000..15000
    assert!((50.0..=200.0).contains(&lost), "lost {lost}");
    assert!((hurt - (lost - 30.0) / 4.0).abs() < 1.0, "the rider lost {hurt}");
    assert!(!r.rides(), "still in the saddle");
}
