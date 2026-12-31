//! Sharks on a live server: they patrol while a player is near, hunt a swimmer and bite.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::damage_fixture::player;
use super::harness::{Harness, SIZE, packets};
use crate::base::flags::OPEN;
use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::Transform;
use crate::math::Vec3;
use crate::sim::Content;
use crate::testing::synthetic_truth_files;
use crate::world::layers::{BIOME_PLANES, BiomeMap, SPLAT_PLANES, SplatMap, TerrainLayers, TopologyMap};

const SHARK: u32 = 947_646_353;
const BLOOD: &str = "assets/rust.ai/agents/fish/shark/effects/bloodcloud.prefab";
const BLOOD_ID: u32 = 0x7300_0201;
/// The sea is 19 m deep here (the synthetic map's west side).
pub(super) const SEA: Vec3 = Vec3 { x: -480.0, y: -6.0, z: 0.0 };
const FRAME: Duration = Duration::from_millis(50);

/// The synthetic truth with one more prefab.
pub(super) fn content_with(entity: Value, component: Value) -> Content {
    content_of(vec![entity], component)
}

pub(super) fn content_of(added: Vec<Value>, component: Value) -> Content {
    let mut files = synthetic_truth_files();
    let i = files.iter().position(|f| f.contains("\"prefabs\"")).unwrap();
    let mut components: Value = serde_json::from_str(&files[i]).unwrap();
    components["prefabs"].as_array_mut().unwrap().push(component);
    files[i] = components.to_string();
    let mut entities: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    entities.extend(added);
    files[1] = Value::Array(entities).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn content() -> Content {
    let entity = json!({"prefabID": SHARK, "path": "assets/rust.ai/agents/fish/simpleshark.prefab", "type": "SimpleShark",
        "typeChain": ["SimpleShark", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 148.0, "aggroRange": 15.0, "attackCooldown": 7.0, "bloodCloud": BLOOD, "minSpeed": 4.0, "maxSpeed": 10.0,
            "minTurnSpeed": 1.5, "maxTurnSpeed": 3.5, "obstacleDetectionRadius": 0.35}});
    let component = json!({"prefabID": SHARK, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0},
        "bounds": {"center": {"x": 0.0, "y": 0.11, "z": -0.36}, "extents": {"x": 1.1, "y": 0.88, "z": 2.49}},
        "networkRange": "Medium", "positionTickFixedTime": false, "positionTickRate": 0.1, "syncPosition": true, "components": []});
    let mut c = content_with(entity, component);
    c.truth.pool.insert(BLOOD, BLOOD_ID);
    c
}

fn booted(at: Vec3) -> Harness {
    booted_with(at, content())
}

/// A server booted as the binary boots, one player at `at`.
pub(super) fn booted_with(at: Vec3, content: Content) -> Harness {
    let mut h = Harness::with_content(|c| c.spawn_point = Some(([at.x, at.y, at.z], Some(0.0))), content);
    let w = h.sim.world_mut();
    w.insert_resource(TerrainLayers {
        size: SIZE as f32,
        // Ocean everywhere: the sea is level 0
        topology: TopologyMap::new(2, vec![128; 4]).unwrap(),
        biome: BiomeMap::new(2, vec![0; 4 * BIOME_PLANES]).unwrap(),
        splat: SplatMap::new(2, vec![0; 4 * SPLAT_PLANES]).unwrap(),
        water: None,
    });
    crate::determinism::start::install_free(w);
    h.join(1, 100);
    h.wake(1, at);
    h
}

fn shark(h: &mut Harness, at: Vec3) -> Entity {
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, SHARK, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

fn at(h: &Harness, e: Entity) -> Vec3 {
    h.sim.world().get::<Transform>(e).unwrap().position
}

fn apart(a: Vec3, b: Vec3) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

#[test]
fn a_shark_hunts_and_bites_a_swimmer_and_lets_go_for_seven_seconds() {
    let mut h = booted(SEA);
    let me = player(&h, 1);
    let s = shark(&mut h, Vec3::new(SEA.x + 8.0, SEA.y, SEA.z));
    let health = |h: &Harness| h.sim.world().get::<Player>(me).unwrap().health;
    let (mut bites, mut seen_open) = (Vec::new(), false);
    for i in 0..1200 {
        // only the bites count: a minute under water drowns, a bite bleeds
        super::metabolism_fixture::edit(&mut h, me, |m| (m.oxygen.value, m.bleeding.value) = (1.0, 0.0));
        h.sim.world_mut().get_mut::<Player>(me).unwrap().health = 100.0;
        let before = health(&h);
        let out = h.advance(FRAME);
        seen_open |= ctx::has(h.sim.world(), s, OPEN);
        let lost = before - health(&h);
        if lost > 25.0 {
            assert!((30.0..=70.5).contains(&lost), "{lost}");
            assert!(packets(&out, 1).iter().any(|p| matches!(p, Packet::Effect(_))), "a blood cloud");
            bites.push(i);
        }
    }
    assert!(seen_open, "its jaws open on the way");
    assert!(bites.len() >= 2, "bites at frames {bites:?}");
    assert!(bites.windows(2).all(|w| w[1] - w[0] >= 140), "7 s apart: {bites:?}");
}

/// The prefab has `enableSaving` off: no save holds a shark, so none is ever loaded.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_shark_is_in_no_save() {
    let mut sim = super::player_water::boot_with(|_| {});
    let w = sim.world_mut();
    let s = crate::entity::spawn::create_entity(w, SHARK, SEA, Vec3::ZERO).unwrap();
    // woodbox_deployed: a save that holds what is saved
    let b = crate::entity::spawn::create_entity(w, 1_560_881_570, SEA, Vec3::ZERO).unwrap();
    let [shark, wood] = [s, b].map(|e| w.get::<crate::entity::Networkable>(e).unwrap().id.0);
    let saved: Vec<u64> = crate::persist::write::records(w).iter().map(crate::persist::reload::uid).collect();
    assert!(saved.contains(&wood) && !saved.contains(&shark), "{saved:?}");
}

#[test]
fn a_shark_patrols_near_a_player_ashore_and_sleeps_alone() {
    let mut h = booted(Vec3::new(SEA.x, 4.0, SEA.z));
    let near = shark(&mut h, Vec3::new(SEA.x + 40.0, SEA.y, SEA.z));
    let far = shark(&mut h, Vec3::new(SEA.x + 40.0, SEA.y, SEA.z + 400.0));
    // CheckSleepState's first runs
    for _ in 0..40 {
        h.advance(FRAME);
    }
    let (home, still, mut last, mut way) = (at(&h, near), at(&h, far), at(&h, near), 0.0);
    for _ in 0..600 {
        h.advance(FRAME);
        let now = at(&h, near);
        way += apart(last, now);
        last = now;
        assert!(apart(home, now) < 60.0, "off its ring: {now:?} from {home:?}");
        assert!(!ctx::has(h.sim.world(), near, OPEN), "nobody in the water");
    }
    assert!((90.0..=130.0).contains(&way), "30 s at 4 m/s: {way}");
    assert_eq!(at(&h, far), still, "asleep");
}

#[test]
fn a_shark_turns_on_the_swimmer_who_hits_it_from_outside_its_range() {
    let mut h = booted(SEA);
    let me = player(&h, 1);
    let s = shark(&mut h, Vec3::new(SEA.x + 45.0, SEA.y, SEA.z));
    let hunts = |h: &mut Harness, distance: f32, hit: bool| {
        let from = Vec3::new(SEA.x + distance, SEA.y, SEA.z);
        let w = h.sim.world_mut();
        w.get_mut::<Transform>(s).unwrap().position = from;
        if hit {
            let mut info = crate::combat::hit::HitInfo::new_damage(Some(me), s, crate::combat::damage::BULLET, 25.0, from.into(), SEA.into());
            crate::melee::on_attacked(w, s, &mut info);
        }
        (0..10).any(|_| {
            h.advance(FRAME);
            ctx::has(h.sim.world(), s, OPEN)
        })
    };
    assert!(!hunts(&mut h, 24.0, false), "out of its 15 m");
    assert!(!hunts(&mut h, 40.0, true), "over twice that");
    assert!(hunts(&mut h, 24.0, true));
}
