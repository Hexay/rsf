//! ModularCarGarage's RPCs, sent by a client (`deployable::car_lift::rpc`).

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use super::base_harness::string_arg;
use super::car_lift_car::{AT, BOX, CAR, COCKPIT, COCKPIT_ITEM, CRUDE, ENGINE, ENGINE_ITEM, METAL, Rig, TANK, TRUNK, TRUNK_ITEM, id, spawn};
use super::damage_fixture::player;
use crate::base::flags::{self, RESERVED6, RESERVED9};
use crate::building::pay::get_amount;
use crate::combat::health_port::{get_health, set_health};
use crate::deployable::car_lift::CarLift;
use crate::entity::Networkable;
use crate::entity::inventory::PlayerInventory;
use crate::entity::stream::get_save_cache;
use crate::item::item_flags::IS_LOCKED;
use crate::loot::LootInventory;
use crate::loot::panel::{self, Looting};
use crate::loot::player_loot::LootRef;
use crate::math::Vec3;
use crate::persist::boot_cache;
use crate::truth::ItemDefinitions;
use crate::vehicle::attached_modules::attached;
use crate::vehicle::conditionals::data::{ModuleData, ModuleDef, Socket};
use crate::vehicle::modular_car::{ModularInventory, edit, lift_hold, lock};

fn rpc_id(method: &str) -> u32 {
    let key = format!("ModularCarGarage.{method}");
    *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0
}

fn send_from(r: &mut Rig, method: &str, args: Vec<u8>, at: Vec3) {
    let (me, lift) = (player(&r.h, 1), r.lift);
    crate::entity::antihack::teleport(r.w(), me, at);
    let entity = id(r.w(), lift);
    r.h.send(1, RpcMessage { entity, name_id: rpc_id(method), args }.encode().unwrap());
}

fn send_with(r: &mut Rig, method: &str, args: Vec<u8>) {
    let (me, lift, at) = (player(&r.h, 1), r.lift, Vec3::new(AT.x + 1.8, AT.y, AT.z));
    crate::entity::antihack::teleport(r.w(), me, at);
    assert!(crate::entity::guards::is_visible(r.w(), lift, me, 3.0), "the test player sees the lift");
    send_from(r, method, args, at);
}

pub(super) fn send(r: &mut Rig, method: &str) {
    send_with(r, method, Vec::new());
}

fn lift_has(r: &mut Rig, flag: i32) -> bool {
    let lift = r.lift;
    flags::has(r.w(), lift, flag)
}

fn car_lives(r: &mut Rig) -> bool {
    let car = r.car;
    r.w().get::<Networkable>(car).is_some()
}

pub(super) fn give(r: &mut Rig, itemid: i32, amount: i32) -> u64 {
    let me = player(&r.h, 1);
    let w = r.w();
    let item = crate::item_create::create(w, itemid, amount).unwrap();
    let uid = item.uid;
    w.resource_scope(|w, defs: Mut<ItemDefinitions>| {
        w.get_mut::<PlayerInventory>(me).unwrap().containers.give(&defs, item, Some(0)).unwrap();
    });
    uid
}

fn has(r: &mut Rig, itemid: i32) -> i32 {
    let me = player(&r.h, 1);
    get_amount(r.w(), me, itemid)
}

/// The client's MoveItem, whole stack.
pub(super) fn move_item(r: &mut Rig, uid: u64, container: u64, slot: i8) {
    let me = player(&r.h, 1);
    let entity = id(r.w(), me);
    let args = [&uid.to_le_bytes()[..], &container.to_le_bytes(), &[slot as u8], &1u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
    r.h.send(1, RpcMessage { entity, name_id: crate::entity::rpc_inventory::MOVE_ITEM, args }.encode().unwrap());
}

fn prefabs_on(r: &mut Rig) -> Vec<u32> {
    let car = r.car;
    let w = r.w();
    attached(w, car).into_iter().map(|m| w.get::<Networkable>(m).unwrap().prefab_id).collect()
}

/// A bare chassis with two sockets, up on a powered lift.
pub(super) fn chassis() -> Rig {
    let mut r = Rig::new(false, true);
    let socket = |z| Socket { location: 0, wheel: 0, position: rsf_physics::v3(0.0, 0.0, z) };
    let mut data = ModuleData::default();
    data.chassis.insert(CAR, vec![socket(1.0), socket(-1.0)]);
    for m in [COCKPIT, ENGINE, TRUNK] {
        data.modules.insert(m, ModuleDef { visual_group: 0, sockets: 1, conditionals: Vec::new(), sliders: Vec::new(), switches: Vec::new() });
    }
    r.w().insert_resource(data);
    r.run(3.0);
    r
}

/// `chassis`, its editing panel open, with `items` put on it in turn: their uids.
fn edited(items: &[i32]) -> (Rig, Vec<u64>) {
    let mut r = chassis();
    send(&mut r, "RPC_OpenEditing");
    let uids = items.iter().map(|&i| {
        let uid = give(&mut r, i, 1);
        move_item(&mut r, uid, 0, -1);
        uid
    });
    let uids = uids.collect();
    assert_eq!(prefabs_on(&mut r).len(), items.len());
    (r, uids)
}

/// `prefab` on the car's module `i`, holding `amount` of `itemid`.
fn store_on(r: &mut Rig, i: usize, prefab: u32, itemid: i32, amount: i32) -> Entity {
    let car = r.car;
    let w = r.w();
    let module = attached(w, car)[i];
    let e = spawn(w, prefab, AT, Some(module));
    let mut item = crate::item_create::create(w, itemid, amount).unwrap();
    item.position = 0;
    w.get_mut::<LootInventory>(e).unwrap().0.items.push(item);
    e
}

fn looted(r: &mut Rig) -> Vec<LootRef> {
    let me = player(&r.h, 1);
    r.w().get::<Looting>(me).map(|l| l.containers.clone()).unwrap_or_default()
}

#[test]
fn a_bare_chassis_is_destroyed_ten_seconds_after_the_call_and_not_from_afar() {
    let mut r = Rig::new(false, false);
    r.run(3.0);
    send_from(&mut r, "RPC_StartDestroyingChassis", Vec::new(), Vec3::new(AT.x + 9.0, AT.y, AT.z));
    assert!(!lift_has(&mut r, RESERVED6), "out of reach");
    r.run(1.1);
    send(&mut r, "RPC_StartDestroyingChassis");
    assert!(lift_has(&mut r, RESERVED6));
    r.run(9.5);
    assert!(car_lives(&mut r));
    r.run(1.0);
    assert!(!car_lives(&mut r) && !lift_has(&mut r, RESERVED6));
}

#[test]
fn a_flag_change_runs_on_flags_changed_once() {
    use crate::probe::{ProbeConfig, Probes};
    use crate::unit::probe::{Sink, lines};
    let mut r = Rig::new(false, false);
    r.run(3.0);
    let sink = Sink::default();
    let cfg = ["OnFlagsChanged", "UpdateOccupantMode"].map(|f| format!("[[probe]]\nfn = \"ModularCarGarage.{f}\"\n")).concat();
    r.w().insert_resource(Probes::new(ProbeConfig::parse(&cfg).unwrap(), 0.0, Box::new(sink.clone())));
    let calls = |sink: &Sink| -> Vec<(String, u64)> {
        lines(sink).iter().map(|l| (l["fn"].as_str().unwrap().to_owned(), l["depth"].as_u64().unwrap())).collect()
    };
    // records come in exit order
    let once = [("ModularCarGarage.UpdateOccupantMode".to_owned(), 1), ("ModularCarGarage.OnFlagsChanged".to_owned(), 0)];
    send(&mut r, "RPC_StartDestroyingChassis");
    assert!(lift_has(&mut r, RESERVED6));
    assert_eq!(calls(&sink), once, "set in the graph");

    let lift = r.lift;
    {
        let _scope = crate::probe::scope(r.w());
        flags::set(r.w(), lift, RESERVED9, true);
    }
    assert_eq!(calls(&sink)[2..], once, "set outside it");
}

#[test]
fn a_stopped_destroy_leaves_the_chassis_and_one_with_modules_never_starts() {
    let mut r = Rig::new(false, false);
    r.run(3.0);
    send(&mut r, "RPC_StartDestroyingChassis");
    assert!(lift_has(&mut r, RESERVED6));
    r.run(2.0);
    send(&mut r, "RPC_StopDestroyingChassis");
    assert!(!lift_has(&mut r, RESERVED6));
    r.run(10.0);
    assert!(car_lives(&mut r));
    let mut r = Rig::new(true, true);
    r.run(1.0);
    send(&mut r, "RPC_StartDestroyingChassis");
    assert!(!lift_has(&mut r, RESERVED6));
}

#[test]
fn an_unpowered_lift_opens_no_panel() {
    for powered in [false, true] {
        let mut r = Rig::new(false, powered);
        r.run(3.0);
        send(&mut r, "RPC_OpenEditing");
        assert_eq!((lift_has(&mut r, flags::OPEN), !looted(&mut r).is_empty()), (powered, powered));
    }
}

/// Vanilla vector v3#3644: Shutdown's OnFlagsChanged sets `inEditableLocation` again after ReleaseOccupant cleared it.
#[test]
fn a_car_freed_from_a_raised_powered_lift_stays_editable() {
    let mut r = Rig::new(true, true);
    r.run(1.0);
    send(&mut r, "RPC_OpenEditing");
    r.run(3.0);
    let (lift, car) = (r.lift, r.car);
    assert!(lift_hold::is_editable_now(r.w(), car));
    crate::entity::kill::kill(r.w(), lift);
    assert!(!r.held() && lift_hold::is_editable_now(r.w(), car));
}

#[test]
fn a_bare_chassis_is_built_into_a_complete_car_on_the_lift_and_taken_apart() {
    let mut r = chassis();
    let (car, lift, me) = (r.car, r.lift, player(&r.h, 1));
    let (cockpit, engine) = (give(&mut r, COCKPIT_ITEM, 1), give(&mut r, ENGINE_ITEM, 1));
    send(&mut r, "RPC_OpenEditing");
    let modules = edit::container(r.w(), car, false).unwrap().uid;
    move_item(&mut r, cockpit, modules, 0);
    assert_eq!(prefabs_on(&mut r), [COCKPIT]);
    move_item(&mut r, engine, modules, 0);
    assert_eq!(prefabs_on(&mut r), [COCKPIT], "socket taken");
    move_item(&mut r, engine, 0, -1);
    assert_eq!(prefabs_on(&mut r), [COCKPIT, ENGINE], "the first free socket");
    r.run(0.2);
    assert!(lift_hold::is_complete(r.w(), car));
    assert!(r.w().get::<CarLift>(lift).unwrap().garage.has_driveable_occupant);
    let main = r.w().get::<PlayerInventory>(me).unwrap().containers.0[0].uid;
    move_item(&mut r, cockpit, main, 5);
    assert_eq!(prefabs_on(&mut r), [ENGINE]);
    assert!(r.w().get::<PlayerInventory>(me).unwrap().containers.item(cockpit).is_some());
}

#[test]
fn a_chassis_built_complete_is_mounted_off_the_lift() {
    let (mut r, _) = edited(&[COCKPIT_ITEM, ENGINE_ITEM]);
    let me = player(&r.h, 1);
    panel::clear(r.w(), me);
    r.run(2.0);
    assert!(r.held());
    r.mount();
    assert!(!r.held());
}

#[test]
fn anyone_at_the_lift_takes_a_cars_lock_off_and_drives_it_away() {
    let mut r = Rig::new(true, true);
    r.run(1.0);
    r.cut_power();
    let (car, me) = (r.car, player(&r.h, 1));
    assert!(lock::try_add_a_lock(r.w(), car, "1234", 42));
    r.run(0.3);
    assert!(r.held() && !lock::has_lock_permission(r.w(), car, me));
    send(&mut r, "RPC_RequestRemoveLock");
    assert!(!lock::has_a_lock(r.w(), car) && lock::has_lock_permission(r.w(), car, me));
    r.mount();
    assert!(!r.held());
}

#[test]
fn a_lock_costs_its_fragments_and_a_good_code() {
    let mut r = Rig::new(true, true);
    r.run(1.0);
    let (car, me) = (r.car, player(&r.h, 1));
    let locked = |r: &mut Rig| lock::has_a_lock(r.w(), car);
    send_with(&mut r, "RPC_RequestAddLock", string_arg("1234"));
    assert!(!locked(&mut r), "no fragments");
    give(&mut r, METAL, 100);
    send_with(&mut r, "RPC_RequestAddLock", string_arg("12a4"));
    assert!(!locked(&mut r) && has(&mut r, METAL) == 100);
    send_with(&mut r, "RPC_RequestAddLock", string_arg("1234"));
    assert!(locked(&mut r) && has(&mut r, METAL) == 25);
    assert!(lock::has_lock_permission(r.w(), car, me));
}

#[test]
fn a_new_code_passes_the_lock_to_its_sender() {
    let mut r = Rig::new(true, true);
    r.run(1.0);
    let (car, me) = (r.car, player(&r.h, 1));
    send_with(&mut r, "RPC_RequestNewCode", string_arg("5678"));
    assert!(!lock::has_a_lock(r.w(), car), "no lock to change");
    assert!(lock::try_add_a_lock(r.w(), car, "1234", 42));
    send_with(&mut r, "RPC_RequestNewCode", string_arg("56"));
    assert!(!lock::has_lock_permission(r.w(), car, me));
    send_with(&mut r, "RPC_RequestNewCode", string_arg("5678"));
    assert!(lock::has_lock_permission(r.w(), car, me));
}

#[test]
fn a_keycode_being_typed_keeps_the_lift_up_until_its_player_dies() {
    let mut r = Rig::new(true, true);
    r.run(1.0);
    send(&mut r, "RPC_StartKeycodeEntry");
    assert!(lift_has(&mut r, RESERVED9));
    send(&mut r, "RPC_DiedWithKeypadOpen");
    assert!(!lift_has(&mut r, RESERVED9));
}

#[test]
fn editing_shows_the_modules_and_the_chassis_of_the_car_on_the_lift() {
    let mut r = Rig::new(false, true);
    r.run(3.0);
    send(&mut r, "RPC_OpenEditing");
    let (me, car, lift) = (player(&r.h, 1), r.car, r.lift);
    let l = r.w().get::<Looting>(me).cloned().unwrap();
    assert_eq!(l.source, Some(lift));
    assert_eq!(l.containers, [LootRef::Inventory(lift), LootRef::Modular(car, false), LootRef::Modular(car, true)]);
    let inv = r.w().get::<ModularInventory>(car).cloned().unwrap();
    assert_eq!((inv.modules.max_stack_size, inv.chassis.max_stack_size), (1, 1));
}

#[test]
fn a_selected_module_shows_its_storage_until_another_is_selected_or_none() {
    let (mut r, uids) = edited(&[TRUNK_ITEM, ENGINE_ITEM]);
    let store = store_on(&mut r, 0, BOX, METAL, 5);
    let select = |r: &mut Rig, uid: u64| send_with(r, "RPC_SelectedLootItem", uid.to_le_bytes().to_vec());
    for deselect in [false, true] {
        select(&mut r, uids[0]);
        assert_eq!(looted(&mut r)[3..], [LootRef::Inventory(store)]);
        if deselect { send(&mut r, "RPC_DeselectedLootItem") } else { select(&mut r, uids[1]) }
        assert_eq!(looted(&mut r).len(), 3);
    }
    let me = player(&r.h, 1);
    let main = r.w().get::<PlayerInventory>(me).unwrap().containers.0[0].uid;
    move_item(&mut r, uids[0], main, 5);
    assert_eq!(prefabs_on(&mut r).len(), 2, "its storage holds items");
}

#[test]
fn a_damaged_module_is_repaired_for_a_fifth_of_its_missing_share() {
    let (mut r, uids) = edited(&[COCKPIT_ITEM, ENGINE_ITEM]);
    let car = r.car;
    let engine = attached(r.w(), car)[1];
    set_health(r.w(), engine, 100.0);
    let mut inv = r.w().get_mut::<ModularInventory>(car).unwrap();
    inv.modules.items.iter_mut().find(|i| i.uid == uids[1]).unwrap().condition = Some((100.0, 200.0));
    let repair = |r: &mut Rig| {
        send_with(r, "RPC_RepairItem", uids[1].to_le_bytes().to_vec());
        let condition = edit::get_vehicle_item(r.w(), car, uids[1]).unwrap().condition.unwrap().0;
        (condition, get_health(r.w(), engine), has(r, METAL))
    };
    give(&mut r, METAL, 9);
    assert_eq!(repair(&mut r), (100.0, 100.0, 9), "10 needed");
    give(&mut r, METAL, 9);
    r.run(1.0);
    let me = player(&r.h, 1);
    assert!(r.w().get::<Looting>(me).unwrap().send_at.is_none());
    boot_cache::start_empty(r.w());
    for e in [engine, car] {
        get_save_cache(r.w(), e);
        assert!(boot_cache::kept(r.w(), e).is_some());
    }
    assert_eq!(repair(&mut r), (200.0, 200.0, 8));
    for e in [engine, car] {
        assert!(boot_cache::kept(r.w(), e).is_none(), "the next save holds the repaired module");
    }
    assert!(r.w().get::<Looting>(me).unwrap().send_at.is_some(), "the panel is sent again");
    assert_eq!(repair(&mut r), (200.0, 200.0, 8), "nothing to repair");
}

#[test]
fn a_looter_draws_a_stack_of_crude_at_a_time() {
    let (mut r, _) = edited(&[TRUNK_ITEM]);
    let tank = store_on(&mut r, 0, TANK, CRUDE, 700);
    let me = player(&r.h, 1);
    let left = |r: &mut Rig| r.w().get::<LootInventory>(tank).unwrap().0.items.first().map_or(0, |i| i.amount);
    r.w().get_mut::<LootInventory>(tank).unwrap().0.items[0].flags = IS_LOCKED;
    send(&mut r, "Server_RequestFuelExtract");
    assert_eq!((left(&mut r), has(&mut r, CRUDE)), (200, 500));
    let inv = &r.w().get::<PlayerInventory>(me).unwrap().containers;
    assert_eq!(inv.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == CRUDE).unwrap().flags, 0, "the split part is a new item");
    assert_eq!(r.w().get::<LootInventory>(tank).unwrap().0.items[0].flags, IS_LOCKED);
    panel::clear(r.w(), me);
    send(&mut r, "Server_RequestFuelExtract");
    assert_eq!((left(&mut r), has(&mut r, CRUDE)), (200, 500), "not looting");
    r.run(2.0);
    send(&mut r, "RPC_OpenEditing");
    send(&mut r, "Server_RequestFuelExtract");
    assert_eq!((left(&mut r), has(&mut r, CRUDE)), (0, 700));
}
