//! Storage boxes: deploy, loot (in and out), and the hammer pickup's rules.

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::*;
use super::privilege::entity;
use crate::base::pickup::RPC_PICKUP_START;
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::MAIN;
use crate::loot::panel::RPC_OPEN_LOOT;

const WOOD: i32 = -151_838_493;
const BOX_ITEM: i32 = -180_129_657;

fn main_uid(b: &Builder) -> u64 {
    let w = b.h.sim.world();
    w.get::<PlayerInventory>(b.player()).unwrap().containers.0[MAIN].uid
}

#[test]
fn a_picked_up_box_keeps_the_share_it_was_placed_with() {
    use rsf_proto::generated::protobuf::ItemOwnershipAmount;
    let share = |reason: &str| ItemOwnershipAmount { username: Some("maker".into()), reason: Some(reason.into()), amount: 1 };
    for (kept, want) in [(share("ownership.crafted"), ("maker", "ownership.crafted")), (share(""), ("player7", "ownership.pick_up"))] {
        let (mut b, f) = base(1.5, 0.0, 50);
        let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
        let e = entity(&b, id_of(&bx)).unwrap();
        b.h.sim.world_mut().get_mut::<crate::entity::saved::Restored>(e).unwrap().0.ownership = Some(Box::new(kept));
        hold_item(&mut b, "hammer");
        rpc(&mut b, id_of(&bx), RPC_PICKUP_START, Vec::new());
        let inv = b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap();
        let item = inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == BOX_ITEM && i.amount > 0).expect("picked up");
        let shares = item.ownership.as_ref().expect("a stackable item");
        assert_eq!((shares[0].username.as_deref(), shares[0].reason.as_deref(), shares.len()), (Some(want.0), Some(want.1), 1));
    }
}

#[test]
fn a_loot_containers_first_looter_owns_its_items() {
    let (mut b, f) = base(1.5, 0.0, 50);
    super::loot_refused::retype(&mut b, &["LootContainer"]);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let (id, e) = (id_of(&bx), entity(&b, id_of(&bx)).unwrap());
    let stock = |b: &mut Builder| {
        let w = b.h.sim.world_mut();
        let hammer = crate::entity::inventory::create_item(w, "hammer").unwrap();
        w.get_mut::<crate::loot::LootInventory>(e).unwrap().0.insert(hammer).unwrap();
    };
    let opened = |b: &mut Builder| {
        let ps = rpc(b, id, RPC_OPEN_LOOT, Vec::new());
        let items = last_loot(&ps, b).unwrap().containers[0].contents.clone();
        items.iter().map(|i| i.ownership.iter().map(|o| (o.username.clone(), o.reason.clone())).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    let looted = vec![(Some("player7".to_owned()), Some("ownership.looted".to_owned()))];
    stock(&mut b);
    assert_eq!(opened(&mut b), std::slice::from_ref(&looted));
    stock(&mut b);
    assert_eq!(opened(&mut b), [looted, Vec::new()], "only the first opening");
}

#[test]
fn a_large_box_has_48_slots() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bx, _) = deploy(&mut b, &f, "box.wooden.large", LARGE_BOX, origin_offset());
    assert_eq!(bx.base_combat.as_deref().unwrap().health, 300.0);
    let ps = rpc(&mut b, id_of(&bx), RPC_OPEN_LOOT, Vec::new());
    assert_eq!(last_loot(&ps, &b).unwrap().containers[0].slots, 48);
}

#[test]
fn a_shift_click_with_a_box_open_goes_into_the_box() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let wood = b.give_main("wood", 100);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    rpc(&mut b, id_of(&bx), RPC_OPEN_LOOT, Vec::new());
    // ItemContainerID 0 (invalid): PlayerInventory.MoveItem sends it to `loot.entitySource`.
    let ps = move_item(&mut b, 1, wood, 0, -1, 0);
    let c = &last_loot(&ps, &b).expect("update after the deposit").containers[0].contents;
    assert_eq!((c.len(), c[0].itemid, c[0].amount), (1, WOOD, 100));
    assert_eq!(b.amount(WOOD), 0);
}

#[test]
fn a_change_to_a_looted_container_re_sends_the_panel_once() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let quiet = advance(&mut b, 400);
    assert!(rpcs(&quiet, &b, "UpdateLoot").is_empty(), "nothing changed since the open");
    let e = entity(&b, id).unwrap();
    let w = b.h.sim.world_mut();
    let mut wood = crate::entity::inventory::create_item(w, "wood").unwrap();
    wood.amount = 5;
    w.get_mut::<crate::loot::LootInventory>(e).unwrap().0.insert(wood).unwrap();
    let mut ps = Vec::new();
    for _ in 0..4 {
        ps.extend(advance(&mut b, 100));
    }
    assert_eq!(rpcs(&ps, &b, "UpdateLoot").len(), 1, "one update for the change");
}

/// PlayerLoot.SendUpdate is an invoke (LateUpdate), the food's spoil queue runs in Update: the update tells the frame's own spoiling.
#[test]
fn a_loot_update_goes_out_after_the_frames_spoil_jobs() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let e = entity(&b, id).unwrap();
    let w = b.h.sim.world_mut();
    let meat = crate::entity::inventory::create_item(w, "chicken.raw").unwrap();
    let uid = meat.uid;
    w.get_mut::<crate::loot::LootInventory>(e).unwrap().0.insert(meat).unwrap();
    let now = crate::determinism::start::time(w);
    let jobs: Vec<_> = (1..1000u16).map(|k| serde_json::json!({"tt": (now + f32::from(k) * 0.001).to_bits(), "dt": 1f32.to_bits()})).collect();
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.clocks.recorded = true;
    pins.clocks.spoil = serde_json::from_value(serde_json::json!({uid.to_string(): jobs})).unwrap();
    w.insert_resource(pins);
    let sent = (0..50).find_map(|_| last_loot(&advance(&mut b, 10), &b)).expect("UpdateLoot");
    let left = |c: &crate::item::ItemContainer| c.items[0].instance_data.as_ref().unwrap().data_float;
    let here = left(&b.h.sim.world().get::<crate::loot::LootInventory>(e).unwrap().0);
    assert_eq!(sent.containers[0].contents[0].instance_data.as_ref().unwrap().data_float, here);
}

#[test]
fn an_item_dropped_from_the_loot_panel_leaves_the_box() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let wood = b.give_main("wood", 100);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    rpc(&mut b, id_of(&bx), RPC_OPEN_LOOT, Vec::new());
    let ps = move_item(&mut b, 1, wood, 0, -1, 0);
    let stored = last_loot(&ps, &b).unwrap().containers[0].contents[0].uid.0;
    let mut args = stored.to_le_bytes().to_vec();
    args.extend(string_arg("drop"));
    args.extend(30i32.to_le_bytes());
    let me = player_id(&b, 1);
    let ps = rpc(&mut b, me, crate::entity::rpc_inventory::ITEM_CMD, args);
    let c = &last_loot(&ps, &b).expect("the panel re-sent").containers[0].contents;
    assert_eq!(c[0].amount, 70);
    let w = b.h.sim.world_mut();
    let dropped: Vec<i32> = w
        .query::<&crate::entity::world_item::WorldItem>()
        .iter(w)
        .map(|d| d.0.amount)
        .collect();
    assert_eq!(dropped, vec![30]);
}

#[test]
fn a_deposit_tops_up_a_stack_and_the_rest_takes_a_new_slot() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let wood = b.give_main("wood", 1000);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let ps = rpc(&mut b, id_of(&bx), RPC_OPEN_LOOT, Vec::new());
    let box_uid = last_loot(&ps, &b).unwrap().containers[0].uid.0;
    move_item(&mut b, 1, wood, box_uid, -1, 995);
    b.give_main("wood", 50);
    assert_eq!(b.amount(WOOD), 55);
    let ps = move_item(&mut b, 1, wood, 0, -1, 0);
    let c = &last_loot(&ps, &b).unwrap().containers[0].contents;
    let mut amounts: Vec<(i32, i32)> = c.iter().map(|i| (i.slot, i.amount)).collect();
    amounts.sort_unstable();
    assert_eq!(amounts, vec![(0, 1000), (1, 50)]);
    assert_eq!(b.amount(WOOD), 0);
}

#[test]
fn a_loot_item_dropped_on_an_occupied_slot_swaps() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let wood = b.give_main("wood", 100);
    let stones = b.give_main("stones", 50);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    rpc(&mut b, id_of(&bx), RPC_OPEN_LOOT, Vec::new());
    move_item(&mut b, 1, wood, 0, -1, 0);
    let slot = |b: &Builder, uid: u64| {
        let w = b.h.sim.world();
        w.get::<PlayerInventory>(b.player()).unwrap().containers.item(uid).map(|i| i.position)
    };
    let to = slot(&b, stones).unwrap();
    let main = main_uid(&b);
    let ps = move_item(&mut b, 1, wood, main, to as i8, 100);
    assert_eq!(slot(&b, wood), Some(to));
    let c = &last_loot(&ps, &b).expect("the panel re-sent").containers[0].contents;
    assert_eq!(c.iter().map(|i| (i.uid.0, i.slot)).collect::<Vec<_>>(), vec![(stones, 0)]);
}

#[test]
fn a_box_deploys_takes_items_and_picks_up_empty() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let wood = b.give_main("wood", 100);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    assert_eq!(bx.base_combat.as_deref().unwrap().health, 150.0);
    assert_eq!(b.amount(BOX_ITEM), 0, "the box item is used");

    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let panel = rpcs(&ps, &b, "RPC_OpenLootPanel");
    assert_eq!(panel[0].args[4..], *b"generic_resizable");
    let loot = last_loot(&ps, &b).expect("UpdateLoot");
    assert_eq!(loot.containers[0].slots, 18);
    let box_uid = loot.containers[0].uid.0;
    assert_ne!(world_flags(&b, id) & crate::base::flags::OPEN, 0, "open while looted");

    let ps = move_item(&mut b, 1, wood, box_uid, -1, 60);
    let loot = last_loot(&ps, &b).expect("update after the deposit");
    let c = &loot.containers[0].contents;
    assert_eq!((c.len(), c[0].itemid, c[0].amount), (1, WOOD, 60));
    assert_eq!(b.amount(WOOD), 40);
    let stored = c[0].uid.0;

    // Not empty: `requireEmptyInv` refuses with the formatted toast.
    hold_item(&mut b, "hammer");
    let ps = rpc(&mut b, id, RPC_PICKUP_START, Vec::new());
    let err = rpcs(&ps, &b, "Client_ShowFormattedErrorToast");
    assert_eq!(err.len(), 1, "{:?}", commands(&ps));
    let mut want = string_arg("pickuperror_iteminventorymustbeempty");
    want.extend(string_arg("box.wooden"));
    assert_eq!(err[0].args, want);
    assert!(entity(&b, id).is_some());

    let main = main_uid(&b);
    move_item(&mut b, 1, stored, main, -1, 60);
    assert_eq!(b.amount(WOOD), 100);
    let ps = rpc(&mut b, id, RPC_PICKUP_START, Vec::new());
    assert!(entity(&b, id).is_none(), "picked up: {:?}", commands(&ps));
    assert_eq!(b.amount(BOX_ITEM), 1);
    assert!(
        commands(&ps).iter().any(|c| c == &format!("note.inv \"{BOX_ITEM}\" \"1\" \"\" \"2\"")),
        "{:?}",
        commands(&ps)
    );
}
