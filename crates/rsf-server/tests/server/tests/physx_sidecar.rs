//! A player on a sidecar motorbike the PhysX scene simulates: the bike, the sidecar's own Rigidbody and their hinge.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::physx_horse::Rider;
use super::physx_player_boat::one_scene;
use super::physx_ride_updates::ride;
use crate::vehicle::engine::ground_save::sidecar_angle;
use rsf_vehicle::input::button::FORWARD;

const SIDECAR: &str = "assets/content/vehicles/bikes/motorbike_sidecar.prefab";
/// The hinge's place on the bike (vehiclebodies.json).
const HINGE_Y: f32 = 0.34109998;

fn upright(w: &World, e: Entity) -> f32 {
    crate::entity::bounds::rotation_of(w, e).rotate(rsf_physics::v3(0.0, 1.0, 0.0)).y
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sidecar_motorbike_stands_after_its_spawn() {
    let _lock = one_scene();
    let mut sim = super::physx_player_boat::boot();
    let w = sim.world_mut();
    let at = super::physx_heli::flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(SIDECAR).unwrap();
    let e = crate::entity::spawn::create_entity(w, id, crate::math::Vec3::new(at.x, at.y + 0.1, at.z), crate::math::Vec3::ZERO).unwrap();
    let mut h = super::harness::Harness::from_sim(sim);
    let mut lowest = 1.0f32;
    for _ in 0..96 {
        h.advance(Duration::from_micros(62_500));
        lowest = lowest.min(upright(h.sim.world(), e));
    }
    println!("speed: lowest up.y {lowest}, sidecar {}", sidecar_angle(h.sim.world(), e));
    assert!(lowest > 0.98, "fell over: {lowest}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sidecar_motorbike_drives() {
    let _lock = one_scene();
    let mut r = Rider::on(SIDECAR);
    crate::vehicle::engine::add_fuel(r.h.sim.world_mut(), r.horse, 100).expect("a tank");
    r.hold(FORWARD, 96);
    let speed = r.speed();
    assert!(r.rides(), "thrown off");
    let w = r.h.sim.world();
    let up = upright(w, r.horse);
    let off = crate::item_physics::physx::car_door::levels(w, r.horse).expect("no sidecar body")[0].position - rsf_physics::v3(0.0, HINGE_Y, 0.0);
    println!("speed {speed}, up.y {up}, hinge off by {} m", off.length());
    assert!(speed > 5.0, "{speed} m/s after 6 s on the throttle");
    assert!(up > 0.9, "fell over: {up}");
    assert!(off.length() < 0.02, "the sidecar came off its hinge: {off:?}");
}

/// Loaded and saved at once, PhysX off and on: the angle the save had.
#[test]
#[ignore = "needs out/botfarm/sidecar-drive-v2, out/truth/26139947 and out/physics/26139947"]
fn a_loaded_sidecar_motorbike_keeps_its_angle() {
    use crate::entity::saved::Restored;
    use crate::entity::save::{SaveInfo, save};
    let _lock = one_scene();
    let run = super::physx_player_boat::root().join("out/botfarm/sidecar-drive-v2");
    let angle = |m: &rsf_proto::generated::protobuf::Entity| m.bike.as_ref().map_or(0.0, |b| b.sidecar_angle);
    for physx in [false, true] {
        let mut sim = super::player_water::boot_with(|c| {
            c.map = run.join("vanilla/proceduralmap.2000.2026.289.map");
            c.save = Some(run.join("r1/window.sav"));
            (c.physx, c.physx_rides) = (physx, physx);
        });
        let w = sim.world_mut();
        let loaded: Vec<(Entity, f32)> = w.query::<(Entity, &Restored)>().iter(w).map(|(e, r)| (e, angle(&r.0))).filter(|a| a.1 != 0.0).collect();
        assert!(!loaded.is_empty(), "the save has no sidecar at an angle");
        for (e, had) in loaded {
            let m = save(w, e, SaveInfo::disk(1.0, 1)).unwrap();
            println!("speed: physx {physx}, loaded at {had}, saves {}", angle(&m));
            assert_eq!(angle(&m), had, "physx {physx}");
        }
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sidecar_motorbike_sends_its_sidecar_angle() {
    let _lock = one_scene();
    let mut r = ride(SIDECAR, "BikeUpdateSC");
    let out = r.hold(FORWARD, 8);
    let sent = super::physx_ride_updates::sent(&r, &out, "BikeUpdateSC", [4, 17]).1;
    let signed = if sent > 180.0 { sent - 360.0 } else { sent };
    println!("speed: sent sidecar angle {sent}, now {}", sidecar_angle(r.h.sim.world(), r.horse));
    assert!(signed != 0.0 && (-46.0..=16.0).contains(&signed), "the hinge's limits don't hold: {signed}");
}
