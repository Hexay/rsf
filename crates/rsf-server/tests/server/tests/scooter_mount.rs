//! Where a player gets on an underwater scooter and where it throws its rider off (`vehicle::dpv`, `rsf_vehicle::dpv`).

use bevy_ecs::prelude::World;
use rsf_vehicle::input::button::FORWARD;

use super::boat_afloat::Skipper;
use super::scooter_drive::{launched, mounts, run, swimmer};
use crate::math::Vec3;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};
use crate::world::{HeightMap, WorldInfo};
use crate::world::layers::TerrainLayers;

const BOX: &str = "assets/prefabs/deployable/large wood storage/box.wooden.large.prefab";

/// The first of the map's points, 4 m apart, that `is` takes.
fn spot(w: &World, is: impl Fn(&dyn Fn(f32, f32) -> f32, &dyn Fn(f32, f32) -> f32, f32, f32) -> bool) -> (f32, f32) {
    let (layers, info) = (w.resource::<TerrainLayers>(), w.resource::<WorldInfo>());
    let level = |x: f32, z: f32| layers.water_level(x, z);
    let bed = |x: f32, z: f32| info.height.height(x, z);
    let cells = (-120..120i16).flat_map(|x| (-120..120i16).map(move |z| (f32::from(x) * 4.0, f32::from(z) * 4.0)));
    cells.into_iter().find(|&(x, z)| is(&level, &bed, x, z)).expect("no such water on the map")
}

/// The name of the scooter's answer to a mount, if it has one.
fn refusal(s: &mut Skipper) -> Option<String> {
    let entity = crate::deployable::ctx::net_id(s.h.sim.world(), s.boat);
    let ask = rsf_net::RpcMessage { entity, name_id: RPC_WANTS_MOUNT, args: vec![] };
    let out = s.h.send(1, rsf_net::Payload::encode(&ask).unwrap());
    let pool = s.h.sim.world().resource::<crate::truth::StringPool>();
    let named = |n: &str| {
        let id = pool.get(n);
        super::harness::packets(&out, 1).iter().any(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == id))
    };
    ["CL_TooShallowToMount", "CL_MountingBlocked"].into_iter().find(|n| named(n)).map(str::to_owned)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooter_goes_in_a_lake_above_the_sea() {
    let (h, scooter, lock) = launched(|w| {
        let (x, z) = spot(w, |level, bed, x, z| (0..4u8).all(|i| level(x, z) - bed(x, z + 8.0 * f32::from(i)) > 3.0));
        // the map has no lake: its water map 6 m up
        let lake = HeightMap::new(1000, 2, vec![(506.0_f32 / 1000.0 * 32767.0).round() as i16; 4]).unwrap();
        w.resource_mut::<TerrainLayers>().water = Some(lake);
        Vec3::new(x, w.resource::<TerrainLayers>().water_level(x, z) - 0.3, z)
    });
    let mut s = swimmer(h, scooter, lock);
    let floats = s.at().y;
    assert!((5.0..6.2).contains(&floats), "afloat at {floats}");
    s.refuel(100);
    assert!(mounts(&mut s), "not on the scooter: {:?}", refusal(&mut s));
    let ahead = run(&mut s, FORWARD, 64);
    println!("measured lake: afloat at {floats}, {ahead} m ahead");
    assert!(ahead > 5.0, "{ahead} m in 4 s");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooter_with_something_in_the_riders_place_is_blocked() {
    let (h, scooter, lock) = launched(|_| Vec3::new(-700.0, -0.5, 0.0));
    let mut s = swimmer(h, scooter, lock);
    let at = s.at();
    let w = s.h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(BOX).expect(BOX);
    // the rider lies level, up to 2.1 m behind it, as it floats nose down
    let chest = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y - 0.2, at.z - 2.2), Vec3::ZERO).unwrap();
    assert_eq!(refusal(&mut s).as_deref(), Some("CL_MountingBlocked"));
    assert_eq!(mounted_on(s.h.sim.world(), s.boat), None);
    crate::entity::kill::kill(s.h.sim.world_mut(), chest);
    s.hold(0, 2);
    assert!(mounts(&mut s), "not on the scooter: {:?}", refusal(&mut s));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooter_throws_its_rider_off_at_the_shore() {
    let (h, scooter, lock) = launched(|w| {
        let (x, z) = spot(w, |level, bed, x, z| {
            let depth = |ahead: f32| level(x, z + ahead) - bed(x, z + ahead);
            level(x, z) == 0.0 && (1.5..3.0).contains(&depth(0.0)) && depth(-2.0) > 1.5 && depth(4.0) > 1.0 && depth(12.0) < 0.5
        });
        Vec3::new(x, -0.3, z)
    });
    let mut s = swimmer(h, scooter, lock);
    s.refuel(100);
    let from = s.at();
    assert!(mounts(&mut s), "not on the scooter: {:?}", refusal(&mut s));
    let off = (0..160).find(|_| {
        s.hold(FORWARD, 1);
        mounted_on(s.h.sim.world(), s.boat).is_none()
    });
    let at = s.at();
    let bed = s.h.sim.world().resource::<WorldInfo>().height.height(at.x, at.z);
    println!("measured shore: off after {off:?} ticks, from {from:?} to {at:?}, the bed at {bed}");
    assert!(off.is_some(), "still on at {at:?}, the bed at {bed}");
    assert!(bed > -1.2, "off in {} m of water", -bed);
    assert_eq!(refusal(&mut s).as_deref(), Some("CL_TooShallowToMount"));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooter_from_a_save_goes() {
    let (h, scooter, lock) = launched(|_| Vec3::new(-700.0, -0.5, 0.0));
    let (mut h, scooter) = super::deck_drops::rebooted(h, scooter, true);
    crate::determinism::start::install_free(h.sim.world_mut());
    let mut s = swimmer(h, scooter, lock);
    s.refuel(100);
    assert!(mounts(&mut s), "not on the scooter: {:?}", refusal(&mut s));
    let ahead = run(&mut s, FORWARD, 128);
    println!("measured save: {ahead} m ahead, at {:?}", s.at());
    assert!(ahead > 10.0, "{ahead} m in 8 s");
}
