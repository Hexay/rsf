//! Hungry and thirsty livestock on a live server: its own FSMs on bigmap's saved navmesh, real truth
//! and terrain (no colliders). At BARE (arctic) there is nothing to graze and no fresh shore; the lake
//! at SHORE is bigmap's only one. Without the install or the map each test passes with a note.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_ai::livestock::flags;
use rsf_proto::generated::protobuf::LivestockNeed;
use rsf_proto::generated::unityengine::Vector3;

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
pub(super) const COW: &str = "assets/rust.ai/agents/cow/cow.prefab";
const CALF: &str = "assets/rust.ai/agents/calf/calf.prefab";
const TROUGH: &str = "assets/prefabs/deployable/hitch & trough/hitchtrough.deployed.prefab";
const BARREL: &str = "assets/prefabs/deployable/liquidbarrel/waterbarrel.prefab";
pub(super) const BARE: (f32, f32) = (488.0, -200.0);
const SHORE: (f32, f32) = (-104.0, -566.0);
pub(super) const FRAME: Duration = Duration::from_millis(33);

pub(super) fn world() -> Option<Harness> {
    world_with(|_| ())
}

pub(super) fn world_with(change: impl FnOnce(&mut crate::ServerConfig)) -> Option<Harness> {
    world_from(change, |_| ())
}

/// [`world_with`], its content changed by `fill`; the config names the map file.
pub(super) fn world_from(change: impl FnOnce(&mut crate::ServerConfig), fill: impl FnOnce(&mut Content)) -> Option<Harness> {
    world_on(&format!("{MAP}.map"), &format!("{MAP}.navmesh"), change, fill)
}

/// [`world_from`] on the given map and navmesh files (relative to the repo root).
pub(super) fn world_on(map: &str, nav: &str, change: impl FnOnce(&mut crate::ServerConfig), fill: impl FnOnce(&mut Content)) -> Option<Harness> {
    let root = std::fs::canonicalize(ROOT).unwrap();
    // a slot's `out` links to the main checkout, whose neighbour is rust-builds
    let out = std::fs::canonicalize(root.join("out")).ok()?;
    let at = |p: &str| p.strip_prefix("out/").map_or_else(|| root.join(p), |p| out.join(p));
    let (map, nav) = (at(map), at(nav));
    let native = std::env::var_os("RSF_RUSTNATIVE").map_or_else(|| out.parent().unwrap().join(NATIVE), PathBuf::from);
    let truth = at("out/truth/26139947");
    if let Some(p) = [&map, &nav, &native, &truth].into_iter().find(|p| !p.exists()) {
        println!("not run: {} missing", p.display());
        return None;
    }
    let parsed = crate::physics::parse_map(&map).unwrap();
    let layers = crate::world::layers::TerrainLayers::from_map(&parsed).ok();
    let mut content = Content { truth: crate::truth::load(&truth).unwrap(), layers, ..Default::default() };
    fill(&mut content);
    let info = crate::world::map::load(Path::new(&map), None).unwrap();
    let auth = Box::new(crate::conn::auth::DevAuth::default());
    let set = |c: &mut crate::ServerConfig| {
        c.truth = truth;
        c.map = map;
        c.ai.prefabs = Some(at("data/ai/prefabs-26139947.jsonl"));
        c.ai.navmesh = Some(nav);
        c.ai.rustnative = Some(native);
        change(c);
    };
    let h = Harness::on_map(set, content, auth, info);
    assert!(!crate::metabolism::sun::is_night(h.sim.world()), "they feed by day only");
    Some(h)
}

pub(super) fn spawn(w: &mut World, path: &str, (x, z): (f32, f32)) -> Entity {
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

/// Vanilla's `IsDrinkableShore` calls round bigmap's lake (`transform.position` bits, answer).
const SHORES: [([u32; 3], bool); 74] = [
    ([0xc2a95a0f, 0x40e002ca, 0xc409bc48], true),
    ([0xc2d2b49f, 0x40e563ed, 0xc4087547], false),
    ([0xc2c96416, 0x40de29dd, 0xc4082f68], true),
    ([0xc2c4593a, 0x40fd6592, 0xc4072b3c], false),
    ([0xc2c545bd, 0x40d41aba, 0xc40d0050], true),
    ([0xc2a6314d, 0x40e8c0bc, 0xc40a35d7], false),
    ([0xc2d5d3c3, 0x410288b2, 0xc407521d], false),
    ([0xc2d368e2, 0x40e6bc0f, 0xc4087a53], false),
    ([0xc2cb27a4, 0x40ca6461, 0xc4091513], false),
    ([0xc2c1e5f3, 0x40c501d6, 0xc408c7b7], false),
    ([0xc2bd0ff0, 0x40e7a3ca, 0xc407bf8f], false),
    ([0xc2bccf6a, 0x40d5fb8e, 0xc40d94e9], true),
    ([0xc29e4d85, 0x4106def3, 0xc40ab19b], false),
    ([0xc2d8a0cd, 0x40e32f24, 0xc4098351], false),
    ([0xc2cf5603, 0x40d78c0a, 0xc4093a72], true),
    ([0xc2ca602a, 0x40ddeb76, 0xc40834aa], true),
    ([0xc2cca71c, 0x410265ab, 0xc4070b51], false),
    ([0xc2cad475, 0x40fb96d8, 0xc40e09f7], false),
    ([0xc2abf9f2, 0x40d88b08, 0xc40b3585], true),
    ([0xc2a24fd4, 0x41081828, 0xc408f546], false),
    ([0xc2abc841, 0x40e6247b, 0xc40920af], false),
    ([0xc2b18503, 0x40b4b7f9, 0xc40a15ac], false),
    ([0xc2b029b8, 0x40c74927, 0xc40b44ba], false),
    ([0xc2a881d2, 0x40ed456c, 0xc40bfc52], false),
    ([0xc2d6e77c, 0x40e367de, 0xc40b5bad], false),
    ([0xc2ce5126, 0x40f9b386, 0xc4077c4e], false),
    ([0xc2d64444, 0x40f56954, 0xc40826a2], false),
    ([0xc2d81fca, 0x40e3d5b1, 0xc40952f4], false),
    ([0xc2d2cd2a, 0x40cbb5d0, 0xc40a5158], false),
    ([0xc2c96a98, 0x40b91577, 0xc40a8cc8], false),
    ([0xc2c1777a, 0x40ae3457, 0xc409e274], false),
    ([0xc2bf9bf4, 0x40c64a22, 0xc408b622], false),
    ([0xc2c4ee94, 0x40ecaff5, 0xc407b7be], false),
    ([0xc2b00c73, 0x41057c4a, 0xc40e360c], false),
    ([0xc2a99ad2, 0x40e6cb42, 0xc40bc004], false),
    ([0xc2a7612c, 0x40ff87bf, 0xc408e05a], false),
    ([0xc2aec3ca, 0x40ca6df2, 0xc409a2f7], false),
    ([0xc2afafbf, 0x40c4c807, 0xc40ad3b0], false),
    ([0xc2d57f90, 0x40d57017, 0xc409c4c9], true),
    ([0xc2ca53f3, 0x410131e6, 0xc40e580a], false),
    ([0xc2a1bee2, 0x410be36a, 0xc408bd5b], false),
    ([0xc2a189ea, 0x40fbf35e, 0xc409ef6f], false),
    ([0xc2c815ae, 0x40bdc39e, 0xc4097102], false),
    ([0xc2b8adc6, 0x40e23272, 0xc40dd1fa], false),
    ([0xc2c9550f, 0x40fd7508, 0xc4074afe], false),
    ([0xc2dbe033, 0x40efb0a3, 0xc409638a], false),
    ([0xc2d33b67, 0x40cc2327, 0xc409e6c3], false),
    ([0xc2ca386e, 0x40c1bab6, 0xc4097ff6], false),
    ([0xc2c61eac, 0x40d42241, 0xc4086b5d], true),
    ([0xc2c1d09d, 0x40f28864, 0xc40e3a5e], false),
    ([0xc2a56e02, 0x40f26b92, 0xc40b050e], false),
    ([0xc2a2c356, 0x40f89868, 0xc40a7021], false),
    ([0xc2aa9ecb, 0x410316ea, 0xc4082c4e], false),
    ([0xc2ab66ba, 0x40dbc412, 0xc40b4fa7], true),
    ([0xc2ad6e59, 0x40f63516, 0xc4085b1e], false),
    ([0xc2aff66f, 0x4106013d, 0xc4077ac7], false),
    ([0xc2b534ba, 0x40c0b56b, 0xc40c37d1], false),
    ([0xc2b6f585, 0x40bc2363, 0xc409390c], false),
    ([0xc2bdac24, 0x40ff01a2, 0xc406f3fa], false),
    ([0xc2c3aee8, 0x40e6201c, 0xc407e227], false),
    ([0xc2c45e92, 0x40ca6ff1, 0xc40cb9e4], false),
    ([0xc2c51b08, 0x40c2d557, 0xc40c1d3d], false),
    ([0xc2c53866, 0x40bc5b71, 0xc40b9caf], false),
    ([0xc2c6f05a, 0x40e7ac78, 0xc40d91c3], false),
    ([0xc2cd3252, 0x40e7b010, 0xc4080290], false),
    ([0xc2d0513a, 0x40c304eb, 0xc409d6e9], false),
    ([0xc2d213a1, 0x40cd3de0, 0xc40b03d6], false),
    ([0xc2d3f5e4, 0x40d80a5a, 0xc4094591], true),
    ([0xc2d4a3bf, 0x4101e4b1, 0xc4074237], false),
    ([0xc2d5b909, 0x40e4661a, 0xc408da51], false),
    ([0xc2d66048, 0x40f680ff, 0xc4081d57], false),
    ([0xc2d8cc56, 0x40dd344a, 0xc40a4db1], true),
    ([0xc2d9f868, 0x40eec1c3, 0xc40bb0d0], false),
    ([0xc2e20e28, 0x40ff466a, 0xc40a9afd], false),
];

#[test]
fn a_shore_is_drinkable_where_vanilla_says_so() {
    let Some(mut h) = world() else { return };
    let e = cow(&mut h, SHORE, 1.0, 1.0);
    h.advance(FRAME);
    let w = h.sim.world_mut();
    let differ: Vec<_> = SHORES
        .iter()
        .map(|&(p, vanilla)| (p.map(f32::from_bits), vanilla))
        .filter(|&([x, y, z], vanilla)| crate::animal::brain::livestock_vector::is_drinkable_shore(w, e, rsf_physics::v3(x, y, z)) != vanilla)
        .collect();
    assert!(differ.is_empty(), "{differ:?}");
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

/// Past roam.homeRadius (25 m, a cow's) `TrySetRoamDestination` picks the point nearest home's way.
#[test]
fn a_loaded_cow_far_from_its_saved_home_roams_back_to_it() {
    let Some(mut h) = world() else { return };
    let e = cow(&mut h, BARE, 1.0, 1.0);
    let w = h.sim.world_mut();
    let home = Vector3 { x: BARE.0 + 60.0, y: w.get::<Transform>(e).unwrap().position.y, z: BARE.1 };
    w.get_mut::<Restored>(e).unwrap().0.livestock_animal.as_mut().unwrap().home_position = home.clone();
    let away = |w: &World| {
        let p = w.get::<Transform>(e).unwrap().position;
        (p.x - home.x).hypot(p.z - home.z)
    };
    // it rests most of the time; the map's origin lies the other way
    assert!(until(&mut h, 240.0, |w| (away(w) - 60.0).abs() > 2.0), "it never roamed");
    assert!(away(h.sim.world()) < 60.0, "{} m from home, from 60", away(h.sim.world()));
}

/// The clip's end unpauses the agent, whose `Warp` drops it onto the navmesh; under lockstep that runs in
/// PlayServerTick's invoke.
#[test]
fn a_clips_end_in_lockstep_puts_a_floating_cow_on_the_navmesh() {
    floating_cow_lands(true);
}

#[test]
fn a_clips_end_on_a_live_server_puts_a_floating_cow_on_the_navmesh() {
    floating_cow_lands(false);
}

fn floating_cow_lands(lockstep: bool) {
    let Some(mut h) = world() else { return };
    let e = cow(&mut h, BARE, 1.0, 1.0);
    let w = h.sim.world_mut();
    if lockstep {
        w.insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
    }
    w.get_mut::<Transform>(e).unwrap().position.y += 0.3;
    let at = |w: &World| w.get::<Transform>(e).unwrap().position;
    let from = at(w);
    assert!(until(&mut h, 60.0, |w| at(w) != from), "it never moved");
    let to = at(h.sim.world());
    assert!((to.x, to.z) == (from.x, from.z) && to.y < from.y - 0.1, "{from:?} to {to:?}");
}

/// On the grass where det-io-small's sheep 12679 starts. A det run has `SpawnPins`, but no recorded `overgraze`.
#[test]
fn a_det_runs_herd_marks_the_ground_it_overgrazes() {
    let Some(mut h) = world_with(|c| c.determ.seed = Some(1)) else { return };
    let w = h.sim.world_mut();
    w.init_resource::<crate::gather::pins::SpawnPins>();
    w.resource_mut::<crate::conn::convars::ConsoleVars>().set("livestock.grazesuntilovergrazed", "1");
    let e = cow(&mut h, (598.04, -573.11), 0.0, 1.0);
    let marked = |w: &World| crate::livestock::overgrazed::is_overgrazed_read(w, w.get::<Transform>(e).unwrap().position);
    assert!(!marked(h.sim.world()));
    assert!(until(&mut h, 60.0, |w| has(w, e, flags::GRAZING)), "it never grazed");
    assert!(marked(h.sim.world()));
}

#[test]
fn a_loaded_calf_that_strayed_walks_back_to_its_mother() {
    let Some(mut h) = world() else { return };
    let mother = cow(&mut h, BARE, 1.0, 1.0);
    let w = h.sim.world_mut();
    let calf = spawn(w, CALF, (BARE.0 + 25.0, BARE.1));
    let id = w.get::<crate::entity::Networkable>(mother).unwrap().id.0;
    let mut r = w.get_mut::<Restored>(calf).unwrap();
    let l = r.0.livestock_animal.as_mut().unwrap();
    l.mother = rsf_proto::generated::global::NetworkableId(id);
    l.needs = vec![LivestockNeed { need_value: 1.0, need_tick: 5.0 }; 3];
    // stayNearMother.reunitedDistance
    assert!(until(&mut h, 40.0, |w| distance(w, calf, mother) < 4.5), "{} m apart", distance(h.sim.world(), calf, mother));
}

/// data/scenarios/livestock-find.txt's troughs: vanilla's order there (its vectors' `Query.Server[HitchTrough]`).
#[test]
fn troughs_come_in_the_grid_order_a_newcomer_in_the_last_freed_place() {
    let Some(mut h) = world() else { return };
    let w = h.sim.world_mut();
    let put = |w: &mut World, x, z| spawn(w, TROUGH, (x, z));
    let [a, b, c, d] = [(-36.0, -34.0), (-56.0, -34.0), (-46.0, -24.0), (-46.0, -44.0)].map(|(x, z)| put(w, x, z));
    let [e, f, g, o] = [(-46.0, -54.0), (-46.0, -14.0), (-21.0, -34.0), (-30.0, -10.0)].map(|(x, z)| put(w, x, z));
    let y = w.get::<Transform>(a).unwrap().position.y;
    let ids = |w: &World, es: &[Entity]| es.iter().map(|&e| w.get::<crate::entity::Networkable>(e).unwrap().id.0).collect::<Vec<_>>();
    let found = |w: &World| crate::livestock::feed::in_sphere(w, "HitchTrough", rsf_physics::v3(-46.0, y, -34.0), 60.0);
    assert_eq!(found(w), ids(w, &[b, e, a, c, d, g, f, o]));
    crate::entity::kill::kill(w, a);
    let n = put(w, -46.0, -24.0);
    assert_eq!(found(w), ids(w, &[b, e, n, c, d, g, f, o]));
    crate::entity::kill::kill(w, d);
    crate::entity::kill::kill(w, g);
    let p = put(w, -36.0, -34.0);
    let q = put(w, -46.0, -44.0);
    assert_eq!(found(w), ids(w, &[b, e, n, c, q, p, f, o]));
}
