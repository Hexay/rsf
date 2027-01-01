//! `NetIds::take_next_as`: a recorded id put back on ours' counter (`entity::id_pins`).

use crate::entity::{NetId, NetIds};

fn taken(n: usize) -> (NetIds, Vec<u64>) {
    let mut ids = NetIds::default();
    let v = (0..n).map(|_| ids.take().0).collect();
    (ids, v)
}

/// clocks3-loot-w8: an overgrazed area vanilla made 3.6 s before the start mark has the mark's `uid_base` itself.
#[test]
fn a_recorded_overgrazed_area_takes_its_own_id_and_no_other() {
    let Some(mut h) = super::livestock_live::world() else { return };
    let w = h.sim.world_mut();
    let base = w.resource::<NetIds>().last() + 1;
    w.resource_mut::<NetIds>().raise(base);
    let tick: crate::clocks::pins::Tick = serde_json::from_str(r#"{"pos":[1144745600,1083702563,3290744949]}"#).unwrap();
    crate::livestock::overgrazed::spawn_pinned(w, base, &tick);
    assert!(w.resource::<crate::entity::NetIndex>().0.contains_key(&NetId(base)), "the area is under another id");
    assert_eq!(w.resource_mut::<NetIds>().take().0, base + 1);
}

/// deaths-helispawn-s21: a barrel vanilla made just before the start mark (`at` is when a client saw it) has the mark's
/// `uid_base` itself as its last item's uid.
#[test]
fn a_pin_made_before_the_mark_uses_its_ids_up_to_the_marks() {
    let mut h = super::harness::Harness::new();
    let w = h.sim.world_mut();
    let base = w.resource::<NetIds>().last() + 4;
    w.insert_resource(super::pins::load(&format!(r#"{{"uid_base":{base}}}"#)));
    crate::populate::pinned::init(w);
    let mut ids = w.resource_mut::<NetIds>();
    ids.rebase(base - 2);
    let contents = [ids.take().0, ids.take().0];
    ids.restore();
    assert_eq!(contents, [base - 1, base]);
    assert_eq!(ids.take().0, base + 1);
}

#[test]
fn a_later_id_skips_ahead() {
    let (mut ids, _) = taken(3);
    ids.take_next_as(1040);
    assert_eq!(ids.take().0, 1040);
    assert_eq!(ids.take().0, 1041);
}

#[test]
fn an_earlier_free_id_is_given_and_ours_are_passed_over() {
    let (mut ids, v) = taken(5);
    assert_eq!(v, [1025, 1026, 1027, 1028, 1029]);
    ids.take_next_as(1027);
    // 1027 is ours already: unchanged.
    assert_eq!(ids.take().0, 1030);
    let (mut ids, _) = taken(2);
    ids.take_next_as(1040);
    ids.take();
    ids.take();
    ids.take_next_as(1030);
    assert_eq!(ids.take().0, 1030);
    assert_eq!(ids.take().0, 1031);
    // 1040 and 1041 were taken before: passed over.
    ids.take_next_as(1039);
    assert_eq!([ids.take().0, ids.take().0], [1039, 1042]);
}

#[test]
fn a_doplace_takes_the_nearest_fresh_pin_of_its_prefab_once() {
    use crate::gather::pins::{SpawnPins, WorldPin};
    let pin = |uid, prefab, x, at: Option<f64>| WorldPin { uid, prefab, pos: [x, 0.0, 0.0], rot: [0.0; 3], at, sink: None, sink_group: vec![], unsaved: false, held: vec![], snapshot: String::new(), children: vec![], population: None, group_spawn: false };
    let mut world = bevy_ecs::world::World::new();
    let (ids, _) = taken(3);
    world.insert_resource(ids);
    let mut pins = SpawnPins::default();
    pins.world = vec![pin(1040, 7, 0.0, Some(1.0)), pin(1050, 7, 0.1, Some(2.0)), pin(1060, 8, 0.0, Some(1.0)), pin(1070, 7, 0.0, None)];
    world.insert_resource(pins);
    let place = |w: &mut bevy_ecs::world::World, x| {
        crate::entity::id_pins::before_place(w, 7, [x, 0.0, 0.0]);
        w.resource_mut::<NetIds>().take().0
    };
    assert_eq!(place(&mut world, 0.01), 1040);
    assert_eq!(place(&mut world, 0.01), 1050, "a taken pin is not matched again");
    assert_eq!(place(&mut world, 0.01), 1051, "no fresh pin left: the counter runs on");
    assert_eq!(place(&mut world, 3.0), 1052, "too far from any pin");
    world.resource_mut::<SpawnPins>().world.push(pin(1080, 7, 5.0, Some(3.0)));
    world.resource_mut::<NetIds>().reserve(NetId(1080));
    assert_eq!(place(&mut world, 5.0), 1080, "reserved for a pin placed from its snapshot (a barricade): the client's own");
}

/// hunt-3 s13's lamb 34295: ours' counter was past it at its `entity.spawn` line.
#[test]
fn a_spawn_lines_id_waits_for_its_line() {
    use crate::entity::id_pins::{before_spawn, reserve_spawns};
    let mut world = bevy_ecs::world::World::new();
    world.insert_resource(taken(3).0);
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.stream.ids = serde_json::from_value(serde_json::json!({"spawn_ids": [["Lamb 1,2,3", 1029], ["Cow 1,2,3", 1040]]})).unwrap();
    world.insert_resource(pins);
    reserve_spawns(&mut world);
    let take = |w: &mut bevy_ecs::world::World| w.resource_mut::<NetIds>().take().0;
    assert_eq!([take(&mut world), take(&mut world)], [1028, 1030], "1029 is the lamb's");
    before_spawn(&mut world, "Lamb 1,2,3");
    assert_eq!([take(&mut world), take(&mut world)], [1029, 1031]);
    before_spawn(&mut world, "Cow 1,2,3");
    assert_eq!([take(&mut world), take(&mut world)], [1040, 1041]);
}

/// accept-access-v2's 77 unseen tunnel dwellers: 24103 + 10 ids each, then the client's planner 24873.
#[test]
fn ids_of_spawns_ours_does_not_make_are_passed_over() {
    let mut world = bevy_ecs::world::World::new();
    world.insert_resource(taken(3).0);
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.stream.ids = serde_json::from_value(serde_json::json!({"taken_ids": [[1030, 10], [1040, 10]]})).unwrap();
    world.insert_resource(pins);
    crate::entity::id_pins::reserve_spawns(&mut world);
    let mut ids = world.resource_mut::<NetIds>();
    assert_eq!([ids.take().0, ids.take().0, ids.take().0], [1028, 1029, 1050]);
}

const SCIENTIST: u32 = 0x7712_0201;

/// A world whose `SCIENTIST` rolls one of two loadouts: a gun with room for mods and a player-only tool, or the same with `more`.
fn with_scientist(more: &[&str]) -> super::harness::Harness {
    use crate::spawn_group::loadout::{LoadItem, Loadout, NpcDef};
    let mut files = super::guns_fixture::gun_files();
    let mut list: Vec<serde_json::Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = ["ScientistNPC", "HumanNPC", "NPCPlayer", "BasePlayer", "BaseCombatEntity", "BaseEntity"];
    list.push(serde_json::json!({"prefabID": SCIENTIST, "path": "assets/test/scientist.prefab", "type": chain[0], "typeChain": chain,
        "fields": {"startHealth": 115.0}, "flags": 0}));
    files[1] = serde_json::Value::Array(list).to_string();
    let mut items: Vec<serde_json::Value> = serde_json::from_str(&files[3]).unwrap();
    let ak = items.iter_mut().find(|i| i["shortname"] == "rifle.ak").unwrap();
    let mut tool = ak.clone();
    tool["itemid"] = serde_json::json!(77_120_202);
    tool["shortname"] = serde_json::json!("tool");
    tool["components"][0]["playerOnlyEntity"] = serde_json::json!(true);
    ak["components"].as_array_mut().unwrap().push(serde_json::json!({"$type": "ItemModContainer", "capacity": 4}));
    items.push(tool);
    files[3] = serde_json::Value::Array(items).to_string();
    let content = crate::sim::Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() };
    let mut h = super::harness::Harness::with_content(|_| {}, content);
    let item = |n: &&str| LoadItem { shortname: (*n).into(), amount: 1.0, skin: 0, blueprint: false };
    let kit = |names: &[&str]| Loadout { strip: [true; 3], items: [Vec::new(), names.iter().map(item).collect(), Vec::new()], ..Default::default() };
    let loadouts = vec![kit(&["rifle.ak", "tool"]), kit(&[&["rifle.ak", "tool"], more].concat())];
    let defs = [(SCIENTIST, NpcDef { loadouts, ..Default::default() })].into();
    h.sim.world_mut().insert_resource(crate::spawn_group::NpcDefs(defs));
    h
}

/// accept-shop-v5's scientist 24172, alone in the window: no second one's id tells how many it took.
#[test]
fn an_unseen_npcs_loadout_says_how_many_ids_it_took() {
    use crate::math::Vec3;
    let mut h = with_scientist(&[]);
    let w = h.sim.world_mut();
    let n = crate::spawn_group::loadout::spawn_ids(w, SCIENTIST).unwrap();
    assert_eq!(n, 9, "its own, 3 containers, the gun with its contents and entity, the tool with its entity");
    let before = w.resource::<NetIds>().last();
    crate::entity::spawn::create_entity(w, SCIENTIST, Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO).unwrap();
    let last = w.resource::<NetIds>().last();
    assert_eq!(last - before, n);
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.stream.ids = serde_json::from_value(serde_json::json!({"unseen_npcs": [[last + 2, SCIENTIST]]})).unwrap();
    w.insert_resource(pins);
    crate::entity::id_pins::reserve_spawns(w);
    let mut ids = w.resource_mut::<NetIds>();
    assert_eq!([ids.take().0, ids.take().0], [last + 1, last + 2 + n]);
}

#[test]
fn loadouts_of_different_sizes_say_nothing() {
    let h = with_scientist(&["ammo.rifle"]);
    assert_eq!(crate::spawn_group::loadout::spawn_ids(h.sim.world(), SCIENTIST), None);
}

/// held-loot-s39: crates made before the start mark roll their own contents, with more ids than vanilla's had: the last ones
/// took the window's first three.
#[test]
fn a_pin_made_before_the_mark_takes_no_id_after_it() {
    let (mut ids, _) = taken(1);
    let mark = ids.last() + 10;
    ids.raise(mark);
    ids.rebase(mark - 1);
    let contents = [ids.take().0, ids.take().0, ids.take().0];
    ids.restore();
    assert_eq!(contents, [mark, NetIds::ASIDE + 1, NetIds::ASIDE + 2]);
    assert_eq!(ids.take().0, mark + 1);
    ids.rebase(mark + 5);
    assert_eq!(ids.take().0, mark + 6, "one made in the window");
    ids.restore();
    assert_eq!(ids.take().0, mark + 7);
}

#[test]
fn a_registered_id_is_passed_over_after_seal() {
    let (mut ids, _) = taken(1);
    ids.register(NetId(1030));
    ids.seal();
    ids.take_next_as(1028);
    assert_eq!([ids.take().0, ids.take().0, ids.take().0], [1028, 1029, 1031]);
}
