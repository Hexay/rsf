//! Workbench upgrades moved in and out through the upgrade panel, as a client does it. What an
//! installed one does: `benches_upgrade_effects`.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_physics::{Collider, Geom, Quat, v3};
use serde_json::{Value, json};

use super::blueprints::{BENCH, Extra, Lab, RESEARCH, SCRAP, content};
use super::craft_fixture::lines;
use super::harness::{Harness, NET, packets};
use crate::building::BuildingDefs;
use crate::building::defs::{Construction, DeployVolume, VolumeShape};
use crate::combat::max_health::max_health;
use crate::deployable::farm::workbench_upgrades::saved_ids;
use crate::entity::inventory::PlayerInventory;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{Networkable, Transform};
use crate::item::Ownership;
use crate::loot::LootInventory;
use crate::net::NetCommand;
use crate::physics::Physics;
use crate::truth::StringPool;
use crate::truth::bones::{Bones, ModelBones, Pose, PreventBox};

pub(super) const SALVAGE: i32 = -160_105_346;
pub(super) const REINFORCED: i32 = 112_268_546;
pub(super) const ACCELERATED: i32 = 798_382_300;
pub(super) const RANGE: i32 = 1_470_387_662;
pub(super) const COMFORT: i32 = -770_390_391;
const MULTIPLIER: u32 = 0x7100_0201;
const STATIC_BENCH: u32 = 1_899_388_596;

/// The bench's `cachedUpgradeVisualPoints`: the salvage upgrade needs its box free.
pub(super) fn visual_points() -> Value {
    json!([{"upgradeItem": "item:ItemModWorkbenchSalvage", "preventBuildingVolume": "BoxCollider:SalvageBox"}])
}

/// The deployed benches' `TriggerComfort`, off until an upgrade asks for it.
pub(super) fn comfort_trigger() -> Value {
    let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
    let one = json!({"x": 1.0, "y": 1.0, "z": 1.0});
    let still = json!({"w": 1.0, "x": 0.0, "y": 0.0, "z": 0.0});
    let sphere = json!({"$type": "SphereCollider", "center": zero, "enabled": true, "isTrigger": true, "lossyScale": one, "radius": 4.0, "rotation": still});
    json!([{"$active": false, "$colliders": [sphere], "$enabled": true, "$inactiveSelf": ["ComfortTrigger"], "$interestLayers": 131_072, "$layer": 18,
        "$lossyScale": one, "$name": "ComfortTrigger", "$path": "ComfortTrigger", "$position": zero, "$rotation": still, "$type": "TriggerComfort",
        "applyToHorses": false, "baseComfort": 1.0, "interestLayers": 131_072, "minComfortRange": 2.5, "triggerSize": 4.0}])
}

pub(super) fn upgrade(id: i32, class: &str, fields: Value) -> Value {
    let mut c = json!({"$type": class, "minimumWorkbenchLevel": 0});
    c.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    json!({"itemid": id, "shortname": class, "stackable": 1, "category": "Component", "flags": "0", "itemType": "Generic", "rarity": "None",
        "condition": {"enabled": false, "max": 0.0}, "components": [c]})
}

/// A joined player with the upgrade panel of the bench `place` puts down open.
pub(super) fn lab_at(place: impl FnOnce(&mut Lab) -> Entity) -> (Lab, Entity) {
    lab_with(Vec::new(), place)
}

/// [`lab_at`] with more upgrade `items`.
pub(super) fn lab_with(items: Vec<Value>, place: impl FnOnce(&mut Lab) -> Entity) -> (Lab, Entity) {
    let chain = ["Workbench", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    let mut extra = Extra {
        items: vec![
            upgrade(SALVAGE, "ItemModWorkbenchSalvage", json!({"costReduction": 0.2})),
            upgrade(
                REINFORCED,
                "ItemModWorkbenchReinforced",
                json!({"healthBonusLevel1": 500.0, "healthBonusLevel2": 500.0, "healthBonusLevel3": 750.0, "healthBonusIOBench": 500.0}),
            ),
            upgrade(ACCELERATED, "ItemModWorkbenchAccelerated", json!({"speedBonusPerItem": 0.25, "maxSpeedMultiplier": 0.25})),
            upgrade(RANGE, "ItemModWorkbenchRange", json!({"rangeMultiplier": 2.0})),
            upgrade(COMFORT, "ItemModWorkbenchComfort", json!({"comfortLevel": 1.0})),
        ],
        prefabs: vec![json!({"prefabID": STATIC_BENCH, "path": "assets/bundled/prefabs/static/workbench1.static.prefab", "type": "Workbench",
            "typeChain": chain, "fields": {"startHealth": 500.0, "inventorySlots": 0, "upgradeSlotCount": 4, "Workbenchlevel": 1, "Static": true}})],
        ..Default::default()
    };
    extra.items.extend(items);
    let mut l = Lab::joined(Harness::with_content(|c| c.blueprints.db = Some(None), content(&extra)));
    l.c.h.sim.world_mut().resource_mut::<StringPool>().insert("RPC_TechTreeMultiplier", MULTIPLIER);
    let b = place(&mut l);
    l.call(b, "Workbench.RPC_OpenUpgradeInventory", Vec::new());
    l.c.h.advance(NET);
    (l, b)
}

fn lab() -> (Lab, Entity) {
    lab_at(|l| l.spawn(BENCH, 1.5))
}

pub(super) fn move_in(l: &mut Lab, bench: Entity, itemid: i32, slot: i8) -> Vec<NetCommand> {
    l.c.give(itemid, 1, 0);
    let (uid, into) = (l.uid(itemid), l.container(bench));
    move_uid(l, uid, into, slot)
}

pub(super) fn take_out(l: &mut Lab, bench: Entity, slot: i32) -> Vec<NetCommand> {
    let (uid, main) = (l.uid_in(bench, slot), l.c.inventory().containers.0[0].uid);
    move_uid(l, uid, main, -1)
}

pub(super) fn move_uid(l: &mut Lab, uid: u64, into: u64, slot: i8) -> Vec<NetCommand> {
    let args = [&uid.to_le_bytes()[..], &into.to_le_bytes(), &[slot.cast_unsigned()], &1u32.to_le_bytes(), &0i32.to_le_bytes()];
    l.send(l.player, crate::entity::rpc_inventory::MOVE_ITEM, args.concat())
}

fn multipliers(out: &[NetCommand]) -> Vec<f32> {
    let of = |p| match p {
        Packet::RpcMessage(r) if r.name_id == MULTIPLIER => Some(f32::from_le_bytes(r.args[..4].try_into().unwrap())),
        _ => None,
    };
    packets(out, 1).into_iter().filter_map(of).collect()
}

#[test]
fn an_upgrade_goes_in_and_out_and_tells_the_group_the_new_price() {
    let (mut l, b) = lab();
    let out = move_in(&mut l, b, SALVAGE, 4);
    assert_eq!(l.slot(b, 4).map(|s| s.0), Some(SALVAGE));
    assert_eq!(multipliers(&out), [1.0 - 0.2f32]);
    assert_eq!(saved_ids(l.c.h.sim.world(), b), [0, 0, SALVAGE, 0, 0, 0, 0, 0, 0, 0]);
    let out = take_out(&mut l, b, 4);
    assert_eq!((l.slot(b, 4), l.has(SALVAGE)), (None, 1));
    assert_eq!(multipliers(&out), [1.0]);
}

#[test]
fn the_filter_takes_one_of_each_upgrade_and_only_into_upgrade_slots() {
    let (mut l, b) = lab();
    for (item, slot) in [(SCRAP, 2), (SALVAGE, 0), (SALVAGE, 12)] {
        assert_eq!(multipliers(&move_in(&mut l, b, item, slot)), [0.0; 0], "{item} into {slot}");
        assert_eq!(l.slot(b, i32::from(slot)), None);
    }
    move_in(&mut l, b, SALVAGE, -1);
    assert_eq!(l.slot(b, 2).map(|s| s.0), Some(SALVAGE), "a quick move takes the first free upgrade slot");
    move_in(&mut l, b, SALVAGE, 3);
    assert_eq!(l.slot(b, 3), None, "a second one of the same");
}

#[test]
fn a_part_put_in_takes_its_share_of_the_ownership_along() {
    let (mut l, b) = lab();
    l.c.give(SALVAGE, 1, 0);
    let (uid, player) = (l.uid(SALVAGE), l.player);
    let share = |amount| Some(vec![Ownership { username: Some("a".into()), reason: Some("b".into()), amount }]);
    let stack = |inv: &mut PlayerInventory| {
        let (c, i) = inv.containers.find(uid).unwrap();
        (inv.containers.0[c].items[i].amount, inv.containers.0[c].items[i].ownership) = (2, share(2));
    };
    stack(&mut l.c.h.sim.world_mut().get_mut::<PlayerInventory>(player).unwrap());
    let into = l.container(b);
    move_uid(&mut l, uid, into, 4);
    let w = l.c.h.sim.world();
    let bench = &w.get::<LootInventory>(b).unwrap().0;
    let kept = w.get::<PlayerInventory>(player).unwrap().containers.item(uid).unwrap();
    let placed = &bench.items[bench.slot(4).unwrap()];
    assert_eq!([(placed.amount, &placed.ownership), (kept.amount, &kept.ownership)], [(1, &share(1)), (1, &share(1))]);
}

#[test]
fn a_reinforced_bench_has_more_health_until_the_upgrade_leaves() {
    let (mut l, b) = lab();
    let saved = |l: &Lab| save(l.c.h.sim.world(), b, SaveInfo::disk(0.0, 0)).unwrap().base_combat.unwrap().max_health_override;
    move_in(&mut l, b, REINFORCED, 2);
    assert_eq!((max_health(l.c.h.sim.world(), b), saved(&l)), (1000.0, 1000.0));
    take_out(&mut l, b, 2);
    assert_eq!((max_health(l.c.h.sim.world(), b), saved(&l)), (500.0, 0.0));
}

#[test]
fn an_upgrade_dropped_on_another_changes_places_with_it() {
    let (mut l, b) = lab();
    move_in(&mut l, b, SALVAGE, 4);
    let out = move_in(&mut l, b, REINFORCED, 4);
    assert_eq!((l.slot(b, 4).map(|s| s.0), l.has(REINFORCED), l.has(SALVAGE)), (Some(REINFORCED), 0, 1));
    assert_eq!(multipliers(&out), [1.0, 1.0], "one leaves, the other comes");
    assert_eq!(max_health(l.c.h.sim.world(), b), 1000.0);
}

#[test]
fn a_working_bench_says_its_container_is_locked() {
    let (mut l, b) = lab();
    l.call(b, "Workbench.RPC_BeginExperiment", Vec::new());
    let out = lines(&move_in(&mut l, b, SALVAGE, 4));
    assert_eq!(l.slot(b, 4), None);
    let toast = r#"gametip.showtoast_translated "5" "error_containerlocked" "Container locked" "False""#;
    assert!(out.iter().any(|l| l == toast), "{out:?}");
}

#[test]
fn a_benchs_save_has_an_id_for_every_upgrade_slot() {
    let (mut l, b) = lab();
    let fixed = l.spawn(STATIC_BENCH, 4.0);
    move_in(&mut l, b, SALVAGE, 4);
    let ids = |e| save(l.c.h.sim.world(), e, SaveInfo::disk(0.0, 0)).unwrap().workbench.map(|w| w.upgrade_item_ids);
    assert_eq!(ids(fixed), Some(vec![0; 4]));
    assert_eq!(ids(b), Some(vec![0, 0, SALVAGE, 0, 0, 0, 0, 0, 0, 0]));
}

/// A box of a metre in front of the bench is the salvage upgrade's; `other` has a Prevent_Building
/// volume of the same size around its own origin.
fn put_volume(l: &mut Lab, bench: Entity, other: Entity) {
    let pose = Pose { pos: v3(0.0, 0.5, 1.0), rot: Quat::IDENTITY };
    let boxed = PreventBox { pose, center: v3(0.0, 0.0, 0.0), size: v3(1.0, 1.0, 1.0) };
    let prevent_boxes = [("SalvageBox".to_owned(), boxed)].into_iter().collect();
    let w = l.c.h.sim.world_mut();
    let prefab = w.get::<Networkable>(bench).unwrap().prefab_id;
    w.insert_resource(Bones([(prefab, ModelBones { model: pose, by_id: Default::default(), prevent_boxes })].into_iter().collect()));
    let volume = DeployVolume {
        shape: VolumeShape::Obb { center: v3(0.0, 0.5, 0.0), size: v3(1.0, 1.0, 1.0) },
        position: v3(0.0, 0.0, 0.0),
        rotation: Quat::IDENTITY,
        layers: 1 << 29,
        ignore: 0,
        include_list: false,
        entity_list: Vec::new(),
        entity_groups: Vec::new(),
    };
    let c = Construction { prefab_id: RESEARCH, volumes: vec![volume], ..Default::default() };
    w.resource_mut::<BuildingDefs>().constructions.insert(RESEARCH, Arc::new(c));
    let (id, at) = (w.get::<Networkable>(other).unwrap().id.0, w.get::<Transform>(other).unwrap().position);
    let geom = Geom::Capsule { a: v3(at.x, at.y + 0.3, at.z), b: v3(at.x, at.y + 0.7, at.z), radius: 0.3, physx: None };
    w.resource::<Physics>().world.add_dynamic(Collider { geom, layer: 8, owner: id, px: None });
}

const SKIP: &str = r#"[{"fullName":"workbench.skipclearancechecks","current":"True","type":"Boolean","flags":["ServerAdmin"],"variable":true}]"#;

#[test]
fn an_upgrade_needs_its_box_beside_the_bench_free() {
    for (ahead, free) in [(2.9, false), (3.9, true)] {
        let (mut l, b) = lab();
        let other = l.spawn(RESEARCH, ahead);
        put_volume(&mut l, b, other);
        move_in(&mut l, b, REINFORCED, 3);
        assert_eq!(l.slot(b, 3).map(|s| s.0), Some(REINFORCED), "one without a box");
        move_in(&mut l, b, SALVAGE, 4);
        assert_eq!(l.slot(b, 4).is_some(), free, "a table {ahead} m ahead");
        l.c.h.sim.world_mut().insert_resource(crate::conn::convars::ConsoleVars::from_json(SKIP).unwrap());
        move_in(&mut l, b, SALVAGE, 4);
        assert!(l.slot(b, 4).is_some(), "skipclearancechecks");
    }
}

#[test]
fn an_installed_upgrade_keeps_its_box_free_of_building() {
    let (mut l, b) = lab();
    let other = l.spawn(RESEARCH, 3.9);
    put_volume(&mut l, b, other);
    let blocked = |l: &Lab| {
        let w = l.c.h.sim.world();
        let t = w.get::<Transform>(b).unwrap();
        let q = crate::entity::bounds::rotation_of(w, b);
        let at = rsf_physics::Vec3::from(t.position) + q.rotate(v3(0.0, 0.5, 1.0));
        crate::building::entity_prevent::overlapping(w, &rsf_physics::Volume::Sphere { center: at, radius: 0.2 }).iter().any(|(e, _)| *e == b)
    };
    assert!(!blocked(&l));
    move_in(&mut l, b, SALVAGE, 4);
    assert!(blocked(&l));
    take_out(&mut l, b, 4);
    assert!(!blocked(&l));
}
