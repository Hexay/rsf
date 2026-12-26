//! The bench upgrades with a random part: the recycle bin, the efficiency bonus, the prototype's bypass.

use bevy_ecs::prelude::*;
use serde_json::json;

use super::benches_upgrades::{lab_with, move_in, move_uid, upgrade};
use super::blueprints::{Lab, SCRAP};
use super::craft_fixture::{HATCHET, WOOD, add_exact, lines};
use crate::blueprints::player::{has_unlocked, unlock};
use crate::deployable::farm::workbench_bonus::apply_upgrades;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::rand::{Draws, UnityRandom};

const BIN: i32 = -286_541_059;
const EFFICIENCY: i32 = 1_215_602_244;
const PROTOTYPE: i32 = -180_862_419;
const DEFENSIVE: i32 = 7_100_301;
const VEST: i32 = 7_100_302;

/// A bench with `id` in slot 2; `chance`: of the bonus, or of the prototype's failure.
fn bench_with(id: i32, chance: f32, excluded: &[&str]) -> (Lab, Entity) {
    let mut bin = upgrade(BIN, "ItemModWorkbenchRecycleBin", json!({"maxRefundFraction": 0.1}));
    let contents = json!({"$type": "ItemModContainer", "capacity": 18, "containerFlags": "NoItemInput", "containerVolume": 0,
        "defaultContents": [], "maxStackSize": 0, "onlyAllowedContents": "Generic", "onlyAllowedItemType": null, "availableSlots": [], "validItemWhitelist": []});
    bin["components"].as_array_mut().unwrap().push(contents);
    let vest = json!({"$type": "ItemModContainerArmorSlot", "MinSlots": 0, "MaxSlots": 2, "CraftedItemsOnly": true, "capacity": 0,
        "containerFlags": "0", "defaultContents": [], "maxStackSize": 0, "onlyAllowedContents": "Generic", "availableSlots": [], "validItemWhitelist": []});
    let items = vec![
        bin,
        json!({"itemid": VEST, "shortname": "vest", "stackable": 1, "category": "Attire", "flags": "0", "itemType": "Generic", "rarity": "None",
            "condition": {"enabled": false, "max": 0.0}, "components": [vest]}),
        upgrade(DEFENSIVE, "ItemModWorkbenchDefensive", json!({"bonusSlots": 1})),
        upgrade(EFFICIENCY, "ItemModWorkbenchEfficiency", json!({"bonusChance": chance, "ExcludedItems": excluded})),
        upgrade(PROTOTYPE, "ItemModWorkbenchPrototype", json!({"costMultiplier": 2.0, "failChance": chance})),
    ];
    let (mut l, b) = lab_with(items, Lab::bench);
    move_in(&mut l, b, id, 2);
    assert_eq!(l.slot(b, 2).map(|s| s.0), Some(id));
    // the fixture's `give` makes a bare item: the contents come from a created one
    let w = l.c.h.sim.world_mut();
    let contents = crate::item_create::create(w, id, 1).unwrap().contents;
    let c = &mut w.get_mut::<LootInventory>(b).unwrap().0;
    let i = c.slot(2).unwrap();
    c.items[i].contents = contents;
    (l, b)
}

fn craft(l: &mut Lab, n: i32) {
    l.c.give(WOOD, 10 * n, 0);
    unlock(l.c.h.sim.world_mut(), l.player, HATCHET);
    l.c.console(&add_exact(HATCHET, n));
    l.c.run_lines(31.0 * n as f32);
}

/// The bin's contents: its uid and each stack of wood.
fn bin(l: &Lab, bench: Entity) -> (u64, Vec<(u64, i32)>) {
    let c = &l.c.h.sim.world().get::<LootInventory>(bench).unwrap().0;
    let n = c.items[c.slot(2).unwrap()].contents.as_ref().unwrap();
    (n.uid, n.items.iter().map(|i| (i.uid, i.amount)).collect())
}

fn toasted(out: &[crate::net::NetCommand], phrase: &str) -> bool {
    lines(out).iter().any(|s| s.contains(phrase))
}

#[test]
fn a_recycle_bin_gives_part_of_the_ingredients_back_on_one_stack() {
    let (mut l, b) = bench_with(BIN, 0.0, &[]);
    pin_refunds(&mut l, 4, 10);
    craft(&mut l, 10);
    let (_, stacks) = bin(&l, b);
    // each craft's 10 * Range(0, 0.1) wood and its roll from that state: up in 8 of 10, and never whole
    assert_eq!((l.c.amount(HATCHET), stacks.iter().map(|s| s.1).collect()), (10, vec![8]));
}

/// The recorded calls of `n` refunds of one ingredient (two draws each) from `Random.InitState(seed)`.
fn pin_refunds(l: &mut Lab, seed: i32, n: usize) {
    let mut g = UnityRandom::init_state(seed);
    let mut call = || {
        let from = g.s;
        g.next_u32();
        g.next_u32();
        let ([a, b, c, d], [e, f, h, i]) = (from, g.s);
        [a, b, c, d, e, f, h, i]
    };
    let calls = (0..n).map(|_| call()).collect();
    let sites = [("ItemModWorkbenchRecycleBin.GetBonusItems".to_owned(), calls)];
    l.c.h.sim.world_mut().insert_resource(Draws::new(sites.into()));
}

#[test]
fn a_defensive_upgrade_adds_an_armor_slot_up_to_the_most() {
    let (mut l, b) = bench_with(DEFENSIVE, 0.0, &[]);
    let w = l.c.h.sim.world_mut();
    let mut vest = crate::item_create::create(w, VEST, 1).unwrap();
    let mut slots = || {
        apply_upgrades(w, b, &mut vest);
        vest.contents.as_ref().map(|c| c.capacity)
    };
    assert_eq!([slots(), slots(), slots()], [Some(1), Some(2), Some(2)]);
}

#[test]
fn a_bin_opens_alone_takes_nothing_and_leaves_the_bench_only_empty() {
    let (mut l, b) = bench_with(BIN, 0.0, &[]);
    craft(&mut l, 3);
    let (uid, stacks) = bin(&l, b);
    // unpinned: the site's own stream refunds 1, 0 and 1 of 10
    assert_eq!((l.c.amount(HATCHET), stacks[0].1), (3, 2));
    let main = l.c.inventory().containers.0[0].uid;
    let upgrade = l.uid_in(b, 2);
    let out = move_uid(&mut l, upgrade, main, -1);
    assert!(toasted(&out, "workbench.recyclebin.notempty"));
    l.call(b, "Workbench.RPC_OpenRecycleBin", Vec::new());
    assert_eq!(l.c.h.sim.world().get::<Looting>(l.player).unwrap().containers.len(), 1);
    l.c.give(SCRAP, 5, 0);
    let scrap = l.uid(SCRAP);
    let out = move_uid(&mut l, scrap, uid, -1);
    assert!(toasted(&out, "error_doesntacceptplayeritems"));
    let root = l.container(b);
    let out = move_uid(&mut l, scrap, root, -1);
    assert!(toasted(&out, "error_invalidcontainer"), "the bench's own container is not looted");
    let had = l.c.amount(WOOD);
    l.move_item(stacks[0].0, main, -1, stacks[0].1.cast_unsigned());
    assert_eq!((l.c.amount(WOOD), bin(&l, b).1.len()), (had + stacks[0].1, 0));
}

#[test]
fn an_efficiency_upgrade_doubles_a_piece_of_a_batch_only() {
    for (n, chance, excluded, made) in [(1, 1.0, &[][..], 1), (3, 1.0, &[], 6), (3, -1.0, &[], 3), (3, 1.0, &["item:hatchet"], 3)] {
        let (mut l, _) = bench_with(EFFICIENCY, chance, excluded);
        craft(&mut l, n);
        assert_eq!(l.c.amount(HATCHET), made, "{n} at {chance}, excluded {excluded:?}");
    }
}

#[test]
fn a_prototype_unlocks_past_the_tree_for_twice_the_price_or_fails() {
    for (chance, unlocked) in [(0.0, true), (1.1, false)] {
        let (mut l, b) = bench_with(PROTOTYPE, chance, &[]);
        l.c.give(SCRAP, 500, 0);
        l.unlock(b, 3, 0, true);
        let ids = [HATCHET, super::craft_fixture::PICKAXE];
        let player = l.player;
        assert_eq!(ids.map(|i| has_unlocked(l.c.h.sim.world_mut(), player, i)), [false, unlocked], "fails at {chance}");
        assert_eq!(l.c.amount(SCRAP), 500 - 2 * 30, "paid either way");
    }
}

#[test]
fn without_a_prototype_nothing_goes_past_the_tree() {
    let (mut l, b) = bench_with(BIN, 0.0, &[]);
    l.c.give(SCRAP, 500, 0);
    l.unlock(b, 3, 0, true);
    assert_eq!(l.c.amount(SCRAP), 500);
}
