//! `CanBeLooted` / `CanOpenLootPanel` overrides on a wooden box retyped as each class, and the
//! release of a tied underwater crate.

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::*;
use super::privilege::entity;
use crate::base::flags::{self, RESERVED1, RESERVED8};
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::entity::saved::Restored;
use crate::loot::panel::{Looting, RPC_OPEN_LOOT};
use crate::truth::Prefabs;
use crate::vehicle::mount::Mounted;

const FREE_CRATE: u32 = 2_202_685_945;
const FREE_CRATE_TIMER: u32 = 1_460_413_277;

/// A wooden box whose prefab is `class`, deployed next to the player: its net id.
pub(super) fn typed_box(classes: &[&str]) -> (Builder, u64) {
    let (mut b, f) = base(1.5, 0.0, 50);
    retype(&mut b, classes);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    (b, id_of(&bx))
}

pub(super) fn retype(b: &mut Builder, classes: &[&str]) {
    let mut prefabs = b.h.sim.world_mut().resource_mut::<Prefabs>();
    let p = prefabs.get_mut(WOODBOX).unwrap();
    p.type_name = classes[0].into();
    p.chain.splice(0..0, classes.iter().map(|c| (*c).to_owned()));
}

pub(super) fn opens(b: &mut Builder, id: u64) -> bool {
    let ps = rpc(b, id, RPC_OPEN_LOOT, Vec::new());
    !rpcs(&ps, b, "RPC_OpenLootPanel").is_empty()
}

fn set_flag(b: &mut Builder, id: u64, flag: i32, on: bool) {
    let e = entity(b, id).unwrap();
    flags::set_local(b.h.sim.world_mut(), e, flag, on);
}

fn tied_crate() -> (Builder, u64) {
    let (mut b, id) = typed_box(&["FreeableLootContainer"]);
    set_flag(&mut b, id, RESERVED8, true);
    (b, id)
}

fn tied(b: &Builder, id: u64) -> bool {
    world_flags(b, id) & RESERVED8 != 0
}

fn wait(b: &mut Builder, tenths: u32) {
    for _ in 0..tenths {
        advance(b, 100);
    }
}

#[test]
fn a_tied_crate_opens_only_after_the_untie_timer() {
    let (mut b, id) = tied_crate();
    assert!(!opens(&mut b, id), "tied");
    rpc(&mut b, id, FREE_CRATE_TIMER, Vec::new());
    wait(&mut b, 43);
    rpc(&mut b, id, FREE_CRATE, Vec::new());
    assert!(tied(&b, id), "4.5 s: more than the 1 s forgiveness early");
    wait(&mut b, 12);
    rpc(&mut b, id, FREE_CRATE, Vec::new());
    assert!(!tied(&b, id), "5.9 s");
    assert!(opens(&mut b, id));
}

#[test]
fn a_crate_stays_tied_without_the_timer_or_long_after_it() {
    let (mut b, id) = tied_crate();
    wait(&mut b, 80);
    rpc(&mut b, id, FREE_CRATE, Vec::new());
    assert!(tied(&b, id), "no timer");
    rpc(&mut b, id, FREE_CRATE_TIMER, Vec::new());
    wait(&mut b, 75);
    rpc(&mut b, id, FREE_CRATE, Vec::new());
    assert!(tied(&b, id), "7.7 s");
}

#[test]
fn a_rope_cutting_knife_frees_a_crate_at_no_health_left() {
    let (mut b, id) = tied_crate();
    let (_, held) = hold_item(&mut b, "hammer");
    let (e, weapon, me) = (entity(&b, id).unwrap(), entity(&b, held).unwrap(), b.player());
    let mut hit = |cuts: bool| {
        let w = b.h.sim.world_mut();
        let prefab = w.get::<crate::entity::Networkable>(weapon).unwrap().prefab_id;
        w.resource_mut::<Prefabs>().get_mut(prefab).unwrap().fields.melee.as_mut().unwrap().can_untie_crates = cuts;
        let mut info = HitInfo::new_damage(Some(me), e, 0, 0.0, Default::default(), Default::default());
        info.weapon = Some(weapon);
        crate::melee::on_attacked(w, e, &mut info);
        (w.get::<Combat>(e).unwrap().health, flags::has(w, e, RESERVED8), info.did_gather)
    };
    let (max, ..) = hit(false);
    assert_eq!(hit(false), (max, true, false), "another weapon");
    for n in 1..max as i32 {
        assert_eq!(hit(true), (max - n as f32, true, true));
    }
    assert_eq!(hit(true), (max, false, true), "freed at full health");
    assert_eq!(hit(true), (max, false, false), "no longer tied");
}

#[test]
fn a_slot_machine_storage_opens_only_for_the_player_seated_at_it() {
    let (mut b, f) = base(1.5, 0.0, 50);
    retype(&mut b, &["SlotMachineStorage"]);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    assert!(!opens(&mut b, id), "not mounted");
    // the foundation stands in for the machine
    let (e, machine, me) = (entity(&b, id).unwrap(), entity(&b, id_of(&f)).unwrap(), b.player());
    let w = b.h.sim.world_mut();
    let other = w.spawn_empty().id();
    w.entity_mut(e).insert(crate::base::slots::Child { parent: crate::entity::NetId(id_of(&f)), bone: 0 });
    let mut allowed = |seat| {
        w.entity_mut(me).insert(Mounted { seat, root: seat, local: rsf_physics::Vec3::ZERO });
        crate::base::storage::can_open(w, me, e)
    };
    assert!(!allowed(other), "another seat");
    assert!(allowed(machine));
}

#[test]
fn a_market_terminal_opens_for_its_customer_or_once_it_expired() {
    let (mut b, id) = typed_box(&["MarketTerminal"]);
    assert!(!opens(&mut b, id), "nothing to collect: Reserved1 off");
    set_flag(&mut b, id, RESERVED1, true);
    let (e, me) = (entity(&b, id).unwrap(), b.player());
    let mut with = |customer: u64, expiry: f32| {
        let w = b.h.sim.world_mut();
        let t = w.get_mut::<Restored>(e).unwrap().into_inner().0.market_terminal.get_or_insert_with(Default::default);
        (t.customer_steam_id, t.time_until_expiry) = (customer, expiry);
        crate::base::storage::can_open(w, me, e)
    };
    assert!(with(0, 1e6), "no customer");
    assert!(with(7, 1e6), "the customer");
    assert!(!with(8, 1e6), "someone else's");
    assert!(with(8, 0.0), "expired");
}

#[test]
fn a_shop_front_opens_only_from_its_two_sides() {
    let (mut b, id) = typed_box(&["ShopFront"]);
    let (e, me) = (entity(&b, id).unwrap(), b.player());
    let w = b.h.sim.world_mut();
    let side = w.get::<crate::loot::LootInventory>(e).unwrap().0.clone();
    w.entity_mut(e).insert(crate::loot::CustomerInventory(side));
    let mut from = |turn: f32| {
        face_shop(w, e, me, turn);
        crate::base::storage::can_open(w, me, e)
    };
    assert!(from(0.0), "customer");
    assert!(from(180.0), "vendor");
    assert!(!from(90.0), "the front");
}

/// Turns the shop so that the player stands `turn` degrees off its `transform.right`.
pub(super) fn face_shop(w: &mut bevy_ecs::prelude::World, shop: bevy_ecs::prelude::Entity, player: bevy_ecs::prelude::Entity, turn: f32) {
    let at = |e| crate::entity::bounds::world_frame(w, e).0;
    let (s, p) = (at(shop), at(player));
    let yaw = (-(p.z - s.z)).atan2(p.x - s.x).to_degrees() + turn;
    let mut t = w.get_mut::<crate::entity::Transform>(shop).unwrap();
    t.rotation = crate::math::Vec3::new(0.0, yaw, 0.0);
}

#[test]
fn an_open_panel_closes_when_the_container_can_no_longer_be_looted() {
    let (mut b, id) = typed_box(&["FreeableLootContainer"]);
    assert!(opens(&mut b, id));
    let source = |b: &Builder| b.h.sim.world().get::<Looting>(b.player()).and_then(|l| l.source);
    assert!(source(&b).is_some());
    set_flag(&mut b, id, RESERVED8, true);
    wait(&mut b, 2);
    assert!(source(&b).is_none());
}
