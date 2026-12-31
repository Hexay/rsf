//! `WaterLevel.Test` in a lake above the sea: what drowns, lands or decays in it (`live_water::test`).

use bevy_ecs::prelude::{Entity, World};
use rsf_farm::model::Leaf;
use rsf_vehicle::input::button::FORWARD;

use super::boat_afloat::{skipper, standing};
use super::harness::Harness;
use super::invoke_effects::{ROWBOAT, live, spawn, stay};
use super::physx_player_boat::{boot, one_scene};
use crate::combat::state::health;
use crate::deployable::quarry::ResourceDeposits;
use crate::entity::Transform;
use crate::entity::player::{Player, flags};
use crate::math::Vec3;
use crate::world::HeightMap;
use crate::world::layers::TerrainLayers;

const MINICOPTER: &str = "assets/content/vehicles/minicopter/minicopter.entity.prefab";
const MOTORBIKE: &str = "assets/content/vehicles/bikes/motorbike.prefab";
const BALLOON: &str = "assets/prefabs/deployable/hot air balloon/hotairballoon.prefab";
const SURVEY_CHARGE: &str = "assets/prefabs/tools/surveycharge/survey_charge.deployed.prefab";

/// Fixed steps past a helicopter's 5 s of starting.
const STARTS: u32 = 88;

/// A water map `level` m above the sea everywhere.
fn lake(level: f32) -> Option<HeightMap> {
    HeightMap::new(1000, 2, vec![rsf_unity::cast::f32_i32(((level + 500.0) / 1000.0 * 32767.0).round()) as i16; 4])
}

fn flood(w: &mut World, level: f32) {
    if w.get_resource::<TerrainLayers>().is_none() {
        w.insert_resource(super::spawn::layers(8, |_, _| 0));
    }
    w.resource_mut::<TerrainLayers>().water = lake(level);
}

/// `path` on dry land with a tank of fuel, and that land.
fn parked(path: &str) -> (Harness, Entity, Vec3) {
    let mut sim = boot();
    let w = sim.world_mut();
    let at = super::physx_heli::flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
    let e = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + 0.3, at.z), Vec3::ZERO).unwrap();
    crate::vehicle::engine::add_fuel(w, e, 100).expect("a tank");
    (Harness::from_sim(sim), e, at)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_lake_drowns_a_ridden_engine_and_dry_land_starts_it_again() {
    for path in [MOTORBIKE, MINICOPTER] {
        let lock = one_scene();
        let (h, e, at) = parked(path);
        let mut s = skipper(h, e, 0.0, lock);
        s.mount();
        s.hold(FORWARD, STARTS);
        assert!(s.on(), "{path} does not start");
        for (place, p) in [("dry land", rsf_physics::v3(at.x, at.y + 60.0, at.z)), ("open sea", rsf_physics::v3(-700.0, -0.5, 0.0))] {
            let start = std::time::Instant::now();
            for _ in 0..10_000 {
                std::hint::black_box(crate::item_physics::live_water::test(s.h.sim.world(), p, true, true, Some(e)));
            }
            println!("\nmeasured test, {place}: {:?} per call", start.elapsed() / 10_000);
        }
        let dry = s.h.sim.world_mut().resource_mut::<TerrainLayers>().water.take();
        let y = s.at().y;
        flood(s.h.sim.world_mut(), y + 0.3);
        s.hold(0, 2);
        assert!(s.on(), "{path} drowns 0.3 m deep");
        flood(s.h.sim.world_mut(), at.y + 30.0);
        s.hold(0, 2);
        assert!(!s.on(), "{path} runs under water");
        s.hold(FORWARD, STARTS);
        assert!(!s.on(), "{path} starts under water");
        s.h.sim.world_mut().resource_mut::<TerrainLayers>().water = dry;
        s.hold(0, 2);
        s.hold(FORWARD, STARTS);
        assert!(s.on(), "{path} does not start again");
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_lake_puts_a_balloons_burner_out() {
    let lock = one_scene();
    let (h, e, at) = parked(BALLOON);
    let mut s = standing(h, e, Vec3::new(at.x + 2.5, at.y, at.z), 0.0, lock);
    s.goes(Vec3::new(at.x, at.y + 0.5, at.z));
    s.call("EngineSwitch", vec![1]);
    assert!(s.on(), "not lit");
    flood(s.h.sim.world_mut(), at.y + 1.5);
    s.hold(0, 2);
    assert!(s.on(), "goes out with the burner dry");
    flood(s.h.sim.world_mut(), at.y + 30.0);
    s.hold(0, 2);
    assert!(!s.on(), "burns under water");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_player_drinks_from_a_lake() {
    let lock = one_scene();
    let (h, e, at) = parked(BALLOON);
    let mut s = standing(h, e, Vec3::new(at.x + 4.0, at.y, at.z), 0.0, lock);
    let drinks = |s: &mut super::boat_afloat::Skipper| {
        let p = s.h.sim.world().get::<Transform>(s.player).unwrap().position;
        let args = [p.x, p.y + 0.2, p.z].iter().flat_map(|f| f.to_le_bytes()).collect();
        let id = s.h.sim.world().resource::<crate::truth::StringPool>().get("SV_Drink");
        s.rpc(s.player, id, args);
        s.h.sim.world().get::<crate::item_mod::LastConsume>(s.player).is_some()
    };
    assert!(!drinks(&mut s), "drinks dry land");
    flood(s.h.sim.world_mut(), at.y + 1.0);
    assert!(drinks(&mut s), "refused at the lake");
}

#[test]
fn a_parachute_lets_go_in_a_lake() {
    let (mut h, me) = super::parachute_deploy::deploy(60.0, 40.0);
    let above = h.sim.world().get::<Transform>(me).unwrap().position.y;
    let fly = |h: &mut Harness| {
        let mut stream = h.wake(1, h.sim.world().get::<Transform>(me).unwrap().position).0;
        let at = h.sim.world().get::<Transform>(me).unwrap().position;
        h.send(1, super::harness::tick_with(&mut stream, at, Vec3::ZERO, 0));
        h.advance(std::time::Duration::from_millis(100));
        h.sim.world().get::<crate::vehicle::Mounted>(me).is_some()
    };
    assert!(fly(&mut h), "off in the air");
    flood(h.sim.world_mut(), above + 5.0);
    assert!(!fly(&mut h), "still on the chute under water");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sleeper_stops_falling_in_a_lake() {
    let lock = one_scene();
    let (h, e, at) = parked(BALLOON);
    let mut s = standing(h, e, Vec3::new(at.x + 4.0, at.y, at.z), 0.0, lock);
    let (h, me, from) = (&mut s.h, s.player, at.y + 60.0);
    h.disconnect(1);
    h.advance(std::time::Duration::from_millis(50));
    let w = h.sim.world_mut();
    w.get_mut::<Transform>(me).unwrap().position.y = from;
    flood(w, from - 20.0);
    crate::entity::server_fall::set_server_fall(w, me, true);
    let mut ended = None;
    for _ in 0..200 {
        h.advance(std::time::Duration::from_millis(50));
        let w = h.sim.world();
        if !w.get::<Player>(me).unwrap().has(flags::SERVER_FALL) {
            ended = Some(from - w.get::<Transform>(me).unwrap().position.y);
            break;
        }
    }
    let fell = ended.expect("still falling after 10 s");
    assert!((20.0..25.0).contains(&fell), "fell {fell} m to a lake 20 m below");
}

#[test]
fn a_boat_on_a_deep_lake_decays_at_the_deep_rate() {
    let mut h = live();
    let w = h.sim.world_mut();
    let e = spawn(w, ROWBOAT, Vec3::new(5.0, 31.0, 5.0));
    w.get_mut::<crate::vehicle::engine::Engine>(e).unwrap().0.boat.last_used_fuel = -1.0e6;
    flood(w, 30.0);
    let full = health(w, e);
    stay(&mut h, 62);
    let lost = full - health(h.sim.world(), e);
    assert!((lost - 500.0 / 120.0).abs() < 0.01, "lost {lost} in a minute");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_lake_hides_the_ore_and_kills_the_ground() {
    let _lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    let at = super::physx_heli::flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(SURVEY_CHARGE).expect(SURVEY_CHARGE);
    let surveyed = |w: &mut World| {
        let e = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + 0.1, at.z), Vec3::ZERO).unwrap();
        crate::weapons::explosive::explode_virtual(w, e);
        w.get_resource::<ResourceDeposits>().is_some_and(|d| !d.0.is_empty())
    };
    let wet = |w: &mut World| crate::farming::with_farm(w, |_, env| env.leaf(Leaf::UnderWater, 0, [at.x, at.y + 0.1, at.z])).unwrap();
    let dry = w.resource_mut::<TerrainLayers>().water.take();
    flood(w, at.y + 5.0);
    assert!(!surveyed(w), "a survey under water");
    assert_eq!(wet(w), 1.0);
    w.resource_mut::<TerrainLayers>().water = dry;
    assert_eq!(wet(w), 0.0);
    assert!(surveyed(w), "no survey on dry land");
}
