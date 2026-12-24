//! Hungry and thirsty livestock on a live server: its own FSMs on bigmap's saved navmesh, real truth
//! and terrain (no colliders). At BARE (arctic) there is nothing to graze and no fresh shore; the lake
//! at SHORE is bigmap's only one. Without the install or the map each test passes with a note.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_ai::livestock::flags;
use rsf_proto::generated::protobuf::LivestockNeed;

use super::harness::Harness;
use crate::entity::networkable_port::get_parent_entity;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Transform};
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::sim::Content;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const MAP: &str = "out/m2-26139947-2000/proceduralmap.2000.2026.289";
const NATIVE: &str = "../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so";
const COW: &str = "assets/rust.ai/agents/cow/cow.prefab";
const TROUGH: &str = "assets/prefabs/deployable/hitch & trough/hitchtrough.deployed.prefab";
const BARREL: &str = "assets/prefabs/deployable/liquidbarrel/waterbarrel.prefab";
const BARE: (f32, f32) = (488.0, -200.0);
const SHORE: (f32, f32) = (-104.0, -566.0);
const FRAME: Duration = Duration::from_millis(33);

fn world() -> Option<Harness> {
    let root = std::fs::canonicalize(ROOT).unwrap();
    // a slot's `out` links to the main checkout, whose neighbour is rust-builds
    let out = std::fs::canonicalize(root.join("out")).ok()?;
    let at = |p: &str| p.strip_prefix("out/").map_or_else(|| root.join(p), |p| out.join(p));
    let (map, nav) = (at(&format!("{MAP}.map")), at(&format!("{MAP}.navmesh")));
    let native = std::env::var_os("RSF_RUSTNATIVE").map_or_else(|| out.parent().unwrap().join(NATIVE), PathBuf::from);
    let truth = at("out/truth/26139947");
    if let Some(p) = [&map, &nav, &native, &truth].into_iter().find(|p| !p.exists()) {
        println!("not run: {} missing", p.display());
        return None;
    }
    let parsed = crate::physics::parse_map(&map).unwrap();
    let layers = crate::world::layers::TerrainLayers::from_map(&parsed).ok();
    let content = Content { truth: crate::truth::load(&truth).unwrap(), layers, ..Default::default() };
    let info = crate::world::map::load(Path::new(&map), None).unwrap();
    let auth = Box::new(crate::conn::auth::DevAuth::default());
    let set = |c: &mut crate::ServerConfig| {
        c.truth = truth;
        c.ai.prefabs = Some(at("data/ai/prefabs-26139947.jsonl"));
        c.ai.navmesh = Some(nav);
        c.ai.rustnative = Some(native);
    };
    let h = Harness::on_map(set, content, auth, info);
    assert!(!crate::metabolism::sun::is_night(h.sim.world()), "they feed by day only");
    Some(h)
}

fn spawn(w: &mut World, path: &str, (x, z): (f32, f32)) -> Entity {
    let y = w.resource::<crate::world::WorldInfo>().height.height(x, z);
    let id = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap_or_else(|| panic!("{path}"));
    crate::entity::spawn::create_entity(w, id, Vec3::new(x, y, z), Vec3::ZERO).unwrap()
}

/// A cow with `fullness` and `hydration`, set before the needs queue first reads them.
fn cow(h: &mut Harness, at: (f32, f32), fullness: f32, hydration: f32) -> Entity {
    let w = h.sim.world_mut();
    let e = spawn(w, COW, at);
    let needs = [fullness, 1.0, hydration].map(|need_value| LivestockNeed { need_value, need_tick: 5.0 });
    w.get_mut::<Restored>(e).unwrap().0.livestock_animal.get_or_insert_default().needs = needs.to_vec();
    e
}

fn stock(w: &mut World, e: Entity, items: &[(&str, i32)]) {
    for (slot, &(name, n)) in (0..).zip(items) {
        let id = w.resource::<crate::truth::ItemDefinitions>().by_name(name).unwrap().itemid;
        let mut item = crate::item_create::create(w, id, n).unwrap();
        item.position = slot;
        w.get_mut::<LootInventory>(e).unwrap().0.items.push(item);
    }
}

fn amounts(w: &World, e: Entity) -> Vec<i32> {
    w.get::<LootInventory>(e).unwrap().0.items.iter().map(|i| i.amount).collect()
}

fn has(w: &World, e: Entity, flag: u32) -> bool {
    crate::base::flags::has(w, e, flag as i32)
}

fn need(w: &World, e: Entity, i: usize) -> f32 {
    crate::clocks::needs(w, e)[i].0
}

fn distance(w: &World, a: Entity, b: Entity) -> f32 {
    let at = |e| w.get::<Transform>(e).unwrap().position;
    let (p, q) = (at(a), at(b));
    (p.x - q.x).hypot(p.z - q.z)
}

/// Frames until `done`, at most `seconds`; whether it came.
fn until(h: &mut Harness, seconds: f32, mut done: impl FnMut(&World) -> bool) -> bool {
    (0..(seconds / FRAME.as_secs_f32()) as u32).any(|_| {
        h.advance(FRAME);
        done(h.sim.world())
    })
}

#[test]
fn a_hungry_cow_walks_to_the_trough_with_food() {
    let Some(mut h) = world() else { return };
    let e = cow(&mut h, (480.0, -210.0), 0.2, 1.0);
    let w = h.sim.world_mut();
    let full = spawn(w, TROUGH, BARE);
    stock(w, full, &[("red.berry", 20), ("corn", 3)]);
    let empty = spawn(w, TROUGH, (481.0, -205.0));
    assert!(distance(w, e, full) > 8.0 && distance(w, e, empty) < 6.0);

    assert!(until(&mut h, 60.0, |w| has(w, e, flags::GRAZING)), "it never grazed");
    let w = h.sim.world();
    assert!(distance(w, e, full) < 4.0, "{} m from the full trough", distance(w, e, full));
    let (before, start) = (need(w, e, 0), amounts(w, full));
    assert_eq!(start, [20, 3]);
    let mut frames = 0;
    // graze.durationRange 30-50 s, the flag off postAnimationDuration (3 s) before its end
    assert!(until(&mut h, 47.1, |w| {
        frames += 1;
        !has(w, e, flags::GRAZING)
    }));
    let seconds = frames as f32 * FRAME.as_secs_f32();
    assert!(seconds > 26.9, "{seconds} s");
    let w = h.sim.world();
    let (gain, eaten) = (need(w, e, 0) - before, 20 - amounts(w, full)[0]);
    let prefabs = w.resource::<crate::truth::Prefabs>();
    let decay = prefabs.get(prefabs.id_of(COW).unwrap()).unwrap().fields.livestock.as_ref().unwrap().fullness_decay_rate;
    // a berry is 5 calories; what it ate covers what it gained and lost, a berry stored and one 5 s need tick aside
    let (berry, filled) = (5.0 * 0.0021, gain + decay * seconds);
    assert!(eaten > 0 && (eaten as f32 * berry - filled).abs() < berry + decay * 5.0, "{eaten} berries for {filled}");
    assert_eq!(amounts(w, full)[1], 3, "the first food in it goes first");
}

#[test]
fn an_empty_trough_is_left_alone() {
    let Some(mut h) = world() else { return };
    let e = cow(&mut h, (480.0, -210.0), 0.2, 1.0);
    spawn(h.sim.world_mut(), TROUGH, BARE);
    assert!(!until(&mut h, 40.0, |w| has(w, e, flags::GRAZING)));
    assert!(need(h.sim.world(), e, 0) < 0.2);
}

#[test]
fn a_thirsty_cow_drinks_from_a_barrel() {
    let Some(mut h) = world() else { return };
    let e = cow(&mut h, (480.0, -210.0), 1.0, 0.25);
    let w = h.sim.world_mut();
    let barrel = spawn(w, BARREL, BARE);
    stock(w, barrel, &[("water", 1000)]);
    assert!(until(&mut h, 60.0, |w| has(w, e, flags::DRINKING)), "it never drank");
    let w = h.sim.world();
    assert!(distance(w, e, barrel) < 4.0);
    assert_eq!(amounts(w, barrel), [850], "200 x (1 - 0.25), once");
    assert!(until(&mut h, 20.0, |w| !has(w, e, flags::DRINKING)));
    let w = h.sim.world();
    assert!(need(w, e, 2) > 0.99, "{}", need(w, e, 2));
    assert_eq!(amounts(w, barrel), [850]);
}

#[test]
fn a_thirsty_cow_drinks_at_a_fresh_shore_before_a_barrel() {
    let Some(mut h) = world() else { return };
    let e = cow(&mut h, SHORE, 1.0, 0.25);
    let w = h.sim.world_mut();
    let barrel = spawn(w, BARREL, (SHORE.0 - 4.0, SHORE.1 - 4.0));
    stock(w, barrel, &[("water", 1000)]);
    let mut spot = [0.0; 3];
    assert!(until(&mut h, 90.0, |w| {
        spot = crate::animal::brain::livestock_needs::walks_to(w, e).unwrap_or(spot);
        has(w, e, flags::DRINKING)
    }), "it never drank");
    let w = h.sim.world();
    // IsDrinkableShore judges the spot (the surface over its navmesh height), not where the animal stops
    let depth = w.resource::<crate::world::layers::TerrainLayers>().water_level(spot[0], spot[2]) - spot[1];
    assert!((0.05..=0.5).contains(&depth), "{depth} m of water at the spot it walks to");
    let p = w.get::<Transform>(e).unwrap().position;
    // RustNavMeshAgent.RestingDistance: maxTurnRadius (2 m) over _stoppingDistance (0.05 m)
    let rest = (p.x - spot[0]).hypot(p.z - spot[2]);
    assert!(rest <= 2.0, "it stopped {rest} m from the spot");
    assert_eq!(amounts(w, barrel), [1000]);
    assert!(until(&mut h, 20.0, |w| need(w, e, 2) > 0.99));
}

#[test]
fn a_trough_brings_its_water_storage() {
    let Some(mut h) = world() else { return };
    let w = h.sim.world_mut();
    let e = spawn(w, TROUGH, BARE);
    h.advance(FRAME);
    let w = h.sim.world();
    let storage = |c: Entity| crate::deployable::ctx::is(w, c, "LiquidContainer") && get_parent_entity(w, c) == Some(e);
    let held: Vec<NetId> = w.resource::<NetIndex>().0.iter().filter(|&(_, &c)| storage(c)).map(|(id, _)| *id).collect();
    assert_eq!(held.len(), 1, "{held:?}");
}
