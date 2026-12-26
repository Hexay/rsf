//! Workbench upgrades moved in and out through the upgrade panel, as a client does it.

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::blueprints::{BENCH, Extra, Lab, SCRAP, content};
use super::harness::{Harness, NET, packets};
use crate::combat::max_health::max_health;
use crate::deployable::farm::workbench_upgrades::saved_ids;
use crate::net::NetCommand;
use crate::truth::StringPool;

const SALVAGE: i32 = -160_105_346;
const REINFORCED: i32 = 112_268_546;
const MULTIPLIER: u32 = 0x7100_0201;

fn upgrade(id: i32, class: &str, fields: Value) -> Value {
    let mut c = json!({"$type": class, "minimumWorkbenchLevel": 0});
    c.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    json!({"itemid": id, "shortname": class, "stackable": 1, "category": "Component", "flags": "0", "itemType": "Generic", "rarity": "None",
        "condition": {"enabled": false, "max": 0.0}, "components": [c]})
}

fn lab() -> (Lab, Entity) {
    let extra = Extra {
        items: vec![
            upgrade(SALVAGE, "ItemModWorkbenchSalvage", json!({"costReduction": 0.2})),
            upgrade(
                REINFORCED,
                "ItemModWorkbenchReinforced",
                json!({"healthBonusLevel1": 500.0, "healthBonusLevel2": 500.0, "healthBonusLevel3": 750.0, "healthBonusIOBench": 500.0}),
            ),
        ],
        ..Default::default()
    };
    let mut l = Lab::joined(Harness::with_content(|c| c.blueprints.db = Some(None), content(&extra)));
    l.c.h.sim.world_mut().resource_mut::<StringPool>().insert("RPC_TechTreeMultiplier", MULTIPLIER);
    let b = l.spawn(BENCH, 1.5);
    l.call(b, "Workbench.RPC_OpenUpgradeInventory", Vec::new());
    l.c.h.advance(NET);
    (l, b)
}

fn move_in(l: &mut Lab, bench: Entity, itemid: i32, slot: i8) -> Vec<NetCommand> {
    l.c.give(itemid, 1, 0);
    let (uid, into) = (l.uid(itemid), l.container(bench));
    move_uid(l, uid, into, slot)
}

fn move_uid(l: &mut Lab, uid: u64, into: u64, slot: i8) -> Vec<NetCommand> {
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
    let (uid, main) = (l.uid_in(b, 4), l.c.inventory().containers.0[0].uid);
    let out = move_uid(&mut l, uid, main, -1);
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
fn a_reinforced_bench_has_more_health_until_the_upgrade_leaves() {
    let (mut l, b) = lab();
    move_in(&mut l, b, REINFORCED, 2);
    assert_eq!(max_health(l.c.h.sim.world(), b), 1000.0);
    let (uid, main) = (l.uid_in(b, 2), l.c.inventory().containers.0[0].uid);
    move_uid(&mut l, uid, main, -1);
    assert_eq!(max_health(l.c.h.sim.world(), b), 500.0);
}
