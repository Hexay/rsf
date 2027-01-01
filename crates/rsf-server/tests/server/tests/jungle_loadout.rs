//! `SpawnGroup.PostSpawnProcess`: a group's scientist in the jungle wears the outbreak suit and has the sprayer behind its
//! gun, with the game's own loadouts.

use rsf_proto::generated::protobuf::PlayerLifeStoryDeathInfo;

use super::seats_saved::{HEIGHT, boot};
use crate::entity::NetIds;
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::{BELT, WEAR};
use crate::math::Vec3;
use crate::spawn_group::SpawnGroups;
use crate::truth::{ItemDefinitions, Prefabs};
use crate::world::layers::{BiomeMap, TerrainLayers, TopologyMap};

const SCIENTIST: &str = "assets/rust.ai/agents/npcplayer/humannpc/scientist/scientistnpc_roamtethered.prefab";
const SPRAYER: &str = "assets/prefabs/tools/outbreaksprayer/outbreak_sprayer.entity.prefab";
/// Biome planes: temperate (type 2) and jungle (type 16).
const TEMPERATE: usize = 1;
const JUNGLE: usize = 4;
/// `TopologyMap` bit no jungle scientist stands on.
const OFF_LIMITS: i32 = 128;

struct Spawned {
    belt: Vec<String>,
    wear: Vec<String>,
    /// Net ids from the scientist's own to the last its spawn took.
    ids: u64,
    /// Net ids passed over for the same scientist in the jungle that no client saw (`unseen_npcs`).
    passed: u64,
    killer: PlayerLifeStoryDeathInfo,
}

/// A group's scientist spawned on a world of one biome and one topology.
fn spawned(biome: usize, topology: i32) -> Spawned {
    let mut sim = boot(None);
    let w = sim.world_mut();
    let size = w.resource::<TerrainLayers>().size;
    let mut planes = vec![0u8; 5];
    planes[biome] = 255;
    let splat = w.resource::<TerrainLayers>().splat.clone();
    let layers = TerrainLayers { size, topology: TopologyMap::new(1, vec![topology]).unwrap(), biome: BiomeMap::new(1, planes).unwrap(), splat, water: None };
    let read = |f: &str| std::fs::read_to_string(w.resource::<crate::config::ServerConfig>().truth.join(f)).unwrap();
    let defs = crate::truth::spawns::SpawnPopulations::from_json(&read("spawns.json")).unwrap();
    crate::populate::init(w, defs, layers);
    let prefab = w.resource::<Prefabs>().id_of(SCIENTIST).unwrap();
    // no nav mesh here: the point itself is as good
    w.remove_resource::<crate::npc::brain::NpcAi>();
    // this map has no free-standing group of them: one of its others, in the open, spawns one
    let mut groups = w.resource_mut::<SpawnGroups>();
    let group = groups.live.iter_mut().find(|l| !l.def.points.is_empty() && l.anchor.is_none()).expect("a group");
    let def = &mut group.def;
    (def.prefabs, def.registered, def.active, def.max_population) = (vec![(Some(prefab), 1)], true, true, 1);
    group.spawned.clear();
    group.free.fill(true);
    for p in &mut def.points {
        (p.position, p.drop_to_ground, p.bounds_check, p.effect) = (Vec3::new(0.0, HEIGHT, 0.0), false, None, None);
    }
    let uid = w.resource::<NetIds>().last() + 1;
    assert!(crate::spawn_group::pinned::spawn(w, prefab, uid), "spawned");
    let e = w.resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(uid)];
    let names = |c: usize| {
        let defs = w.resource::<ItemDefinitions>();
        let items = &w.get::<PlayerInventory>(e).unwrap().containers.0[c].items;
        items.iter().map(|i| defs.get(i.itemid).unwrap().shortname.clone()).collect::<Vec<_>>()
    };
    let (belt, wear) = (names(BELT), names(WEAR));
    let mut killer = PlayerLifeStoryDeathInfo::default();
    crate::combat::attacker_info::attacker_info(w, e, &mut killer);
    let last = w.resource::<NetIds>().last();
    let sprayer = w.resource::<Prefabs>().id_of(SPRAYER).unwrap();
    let own = crate::spawn_group::loadout::spawn_ids(w, prefab).unwrap();
    let mut pins = crate::gather::pins::SpawnPins::default();
    let unseen = serde_json::json!({"unseen_npcs": [[last + 2, prefab], [last + 2 + own + 1, sprayer]]});
    pins.stream.ids = serde_json::from_value(unseen).unwrap();
    w.insert_resource(pins);
    crate::entity::id_pins::reserve_spawns(w);
    let mut ids = w.resource_mut::<NetIds>();
    assert_eq!(ids.take().0, last + 1);
    let passed = ids.take().0 - (last + 2);
    Spawned { belt, wear, ids: last + 1 - uid, passed, killer }
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_jungle_scientist_gets_the_outbreak_kit_after_its_own() {
    let plain = spawned(TEMPERATE, 0);
    let jungle = spawned(JUNGLE, 0);
    let (last, own) = jungle.belt.split_last().unwrap();
    assert_eq!((last.as_str(), own), ("outbreak.sprayer", &plain.belt[..]));
    assert_eq!(jungle.wear, ["oubreak_scientist"]);
    assert_ne!(plain.wear, jungle.wear);
    // accept-everyday-v2's 28572: the sprayer, its held entity and the suit
    assert_eq!(jungle.ids, plain.ids + 3);
    assert_eq!((plain.passed, jungle.passed), (jungle.ids, jungle.ids));
    assert_eq!(plain.killer.attacker_name.as_deref(), Some("scientistnpc_roamtethered"));
    assert_eq!(jungle.killer.attacker_name.as_deref(), Some("scientistnpc_outbreak"));
    assert_eq!(jungle.killer.inflictor_name, plain.killer.inflictor_name);
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_scientist_off_limits_to_the_kit_keeps_its_own() {
    let s = spawned(JUNGLE, OFF_LIMITS);
    assert!(!s.belt.is_empty() && !s.belt.iter().any(|i| i == "outbreak.sprayer"), "{:?}", s.belt);
    assert_ne!(s.wear, ["oubreak_scientist"]);
}
