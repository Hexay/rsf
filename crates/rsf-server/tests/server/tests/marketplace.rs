//! The drone marketplace's terminal: the shop list, an order with its fee, refusals, expiry and claiming.

use bevy_ecs::prelude::*;
use rsf_deploy::vending::SellOrder;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::{SCRAP, call, content_with};
use crate::base::flags::{self, RESERVED1, RESERVED4};
use crate::building::pay::get_amount;
use crate::conn::convars::ConsoleVars;
use crate::deployable::display::vending::Vending;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::truth::scriptables::Scriptables;

pub(super) const MARKET: u32 = 0x7711_0001;
pub(super) const TERMINAL: u32 = 0x7711_0002;
pub(super) const DRONE: u32 = 0x7711_0003;
const MACHINE: u32 = 0x7711_0004;
const MARKER: u32 = 0x7711_0005;
pub(super) const DRONE_MARKER: u32 = 0x7711_0006;
const OPEN_MARKET: u32 = 0x7711_0101;
const NOTICE: u32 = 0x7711_0102;
const OPEN: &str = "MarketTerminal.Server_TryOpenMarket";
const PURCHASE: &str = "MarketTerminal.Server_Purchase";
/// The fixture's one stackable item is also what the shop sells.
const GOODS: i32 = SCRAP;

fn add_prefabs(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    components.push(json!({"prefabID": TERMINAL, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": [],
        "bounds": {"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.5, "y": 0.5, "z": 0.2}}}));
    entities.push(json!({"prefabID": MARKET, "path": "assets/test/marketplace.prefab", "type": "Marketplace", "flags": 0,
        "typeChain": ["Marketplace", "BaseEntity"], "fields": {"deliveryDronePrefab": "assets/test/drone.delivery.prefab"}}));
    entities.push(json!({"prefabID": TERMINAL, "path": "assets/test/marketterminal.prefab", "type": "MarketTerminal", "flags": 0,
        "typeChain": ["MarketTerminal", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "inventorySlots": 36, "isLootable": true, "onlyOneUser": true, "allowedContents": "0",
            "onlyAcceptCategory": "All", "panelName": "generic", "deliveryFeeAmount": 20, "deliveryFeeCurrency": "item:scrap",
            "lockToCustomerDuration": 600, "orderTimeout": 300, "config": "DeliveryDroneConfig:Drone"}}));
    entities.push(json!({"prefabID": DRONE, "path": "assets/test/drone.delivery.prefab", "type": "DeliveryDrone", "flags": 0,
        "typeChain": ["DeliveryDrone", "Drone", "RemoteControlEntity", "BaseCombatEntity", "BaseEntity"], "fields": drone_fields()}));
    components.push(json!({"prefabID": DRONE, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "syncPosition": true, "positionTickFixedTime": true, "positionTickRate": 0.1,
        "components": [{"$active": false, "$path": "", "$type": "Rigidbody", "mass": "3f800000", "drag": "3f800000", "angularDrag": "3f800000",
            "collisionDetectionMode": "Continuous", "constraints": 0, "isKinematic": false, "useGravity": true}]}));
    entities.push(json!({"prefabID": MACHINE, "path": "assets/test/npcvending.prefab", "type": "NPCVendingMachine", "flags": 0,
        "typeChain": ["NPCVendingMachine", "VendingMachine", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0, "inventorySlots": 30, "isLootable": true, "allowedContents": "0", "onlyAcceptCategory": "All"}}));
    entities.push(json!({"prefabID": MARKER, "path": "assets/test/vendingmarker.prefab", "type": "VendingMachineMapMarker", "flags": 0,
        "typeChain": ["VendingMachineMapMarker", "MapMarker", "BaseEntity"], "fields": {}}));
    entities.push(json!({"prefabID": DRONE_MARKER, "path": "assets/test/deliverydronemarker.prefab", "type": "MapMarkerDeliveryDrone", "flags": 0,
        "typeChain": ["MapMarkerDeliveryDrone", "MapMarker", "BaseEntity"], "fields": {}}));
    components.push(json!({"prefabID": DRONE_MARKER, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": [], "globalBroadcast": "Default",
        "globalNetworkBehavior": 0}));
}

/// drone.delivery.prefab's own values (entities.json).
fn drone_fields() -> Value {
    json!({"startHealth": 100000.0, "stateTimeout": 300.0, "targetPositionTolerance": 0.5, "preferredCruiseHeight": 15.0,
        "preferredHeightAboveObstacle": 5.0, "marginAbovePreferredHeight": 3.0, "obstacleHeightLockDuration": 3.0, "pickUpDelayInTicks": 3,
        "config": "DeliveryDroneConfig:Drone", "altitudeAcceleration": 15.0, "movementAcceleration": 35.0, "yawSpeed": 2.0,
        "uprightSpeed": 2.0, "uprightPrediction": 0.15, "uprightDot": 0.5, "leanWeight": 0.33,
        "leanMaxVelocity": 5.0})
}

pub(super) struct Shop {
    pub f: Fight,
    pub a: Entity,
    pub market: Entity,
    pub terminal: Entity,
    pub machine: Entity,
}

pub(super) fn content() -> crate::sim::Content {
    let mut content = content_with(add_prefabs);
    let config = json!({"DeliveryDroneConfig:Drone": {"halfExtents": {"x": 0.5, "y": 0.5, "z": 0.5}, "layerMask": 27328769,
        "maxDistanceFromVendingMachine": 1.0, "testHeight": 200.0, "vendingMachineOffset": {"x": 0.0, "y": 1.0, "z": 1.0}}});
    content.truth.prefabs.scriptables = Scriptables::from_json(&config.to_string()).unwrap().into();
    let pose = |p: [&str; 3]| json!({"activeSelf": true, "localPosition": p, "localRotation": ["00000000", "00000000", "00000000", "3f800000"],
        "lossyScale": ["3f800000", "3f800000", "3f800000"], "path": "LaunchPosition", "type": "Transform"});
    let poses = json!({"prefabs": [{"path": "assets/test/marketplace.prefab", "prefabID": MARKET,
        "fields": {"droneLaunchPoint": pose(["00000000", "40800000", "00000000"]), "terminalPoints": [pose(["3f874bc6", "3ffff972", "3f87381d"])]}}]});
    content.truth.prefabs.field_poses = crate::truth::field_poses::FieldPoses::from_json(&poses.to_string()).unwrap().into();
    content.truth.pool.insert("Client_OpenMarket", OPEN_MARKET);
    content.truth.pool.insert("Client_ShowItemNotice", NOTICE);
    content
}

impl Shop {
    /// A at a powered terminal with `scrap`; a shop 100 m off sells 30 scrap for 10 scrap.
    pub fn new(scrap: i32) -> Self {
        let mut f = Fight::with(content());
        let a = player(&f.h, 1);
        let p = f.a_pos;
        let w = f.h.sim.world_mut();
        let vars = json!([{"fullName": "powergrid.enabled", "current": "False", "type": "Boolean", "flags": ["ServerAdmin"], "variable": true}]);
        w.insert_resource(ConsoleVars::from_json(&vars.to_string()).unwrap());
        let market = spawn(w, MARKET, Vec3::new(p.x, p.y, p.z + 1.0), None);
        let terminal = spawn(w, TERMINAL, Vec3::new(p.x, p.y, p.z + 1.0), Some(market));
        let there = Vec3::new(p.x + 100.0, p.y, p.z);
        let machine = spawn(w, MACHINE, there, None);
        let marker = spawn(w, MARKER, there, None);
        let vm = id(w, machine);
        w.entity_mut(marker).insert(crate::deployable::display::vending_marker::VendMarker { shop_name: String::new(), vm: Some(vm) });
        w.get_mut::<Vending>(machine).unwrap().m.orders = vec![SellOrder {
            item_to_sell_id: GOODS, item_to_sell_amount: 30, currency_id: SCRAP, currency_amount_per_item: 10,
            price_multiplier: 1.0, received_quantity_multiplier: 1.0, ..Default::default()
        }];
        let stock = crate::item_create::create(w, GOODS, 90).unwrap();
        w.get_mut::<LootInventory>(machine).unwrap().0.insert(stock).unwrap();
        if scrap > 0 {
            let purse: Item = crate::item_create::create(w, SCRAP, scrap).unwrap();
            crate::gather::give::give_item(w, a, purse, crate::gather::give::GiveReason::Generic);
        }
        Self { f, a, market, terminal, machine }
    }

    pub fn w(&mut self) -> &mut World {
        self.f.h.sim.world_mut()
    }

    fn call(&mut self, key: &str, args: Vec<u8>) -> Vec<NetCommand> {
        let terminal = id(self.f.h.sim.world(), self.terminal);
        call(&mut self.f, terminal, key, args)
    }

    /// What everyone heard of the order.
    pub fn buy_heard(&mut self, n: i32) -> Vec<NetCommand> {
        let vm = id(self.f.h.sim.world(), self.machine);
        let args = [&vm.to_le_bytes()[..], &0i32.to_le_bytes(), &n.to_le_bytes()].concat();
        self.call(PURCHASE, args)
    }

    pub fn buy(&mut self, n: i32) -> Vec<Packet> {
        packets(&self.buy_heard(n), 1)
    }

    fn grid(&mut self, enabled: &str) {
        self.w().resource_mut::<ConsoleVars>().set("powergrid.enabled", enabled);
    }

    fn scrap(&mut self) -> i32 {
        let a = self.a;
        get_amount(self.w(), a, SCRAP)
    }

    pub fn goods(&mut self) -> i32 {
        let t = self.terminal;
        self.w().get::<LootInventory>(t).unwrap().0.items.iter().map(|i| i.amount).sum()
    }

    pub fn orders(&mut self) -> Vec<u64> {
        self.terminal_state().orders.iter().map(|o| o.drone_id.0).collect()
    }

    fn terminal_state(&mut self) -> rsf_proto::generated::protobuf::MarketTerminal {
        let t = self.terminal;
        self.w().get::<Restored>(t).unwrap().0.market_terminal.as_deref().cloned().unwrap_or_default()
    }

    pub fn claimable(&mut self) -> bool {
        let t = self.terminal;
        flags::has(self.w(), t, RESERVED1)
    }
}

fn heard(ps: &[Packet], rpc: u32) -> Vec<Vec<u8>> {
    ps.iter().filter_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == rpc => Some(r.args.clone()),
        _ => None,
    }).collect()
}

#[test]
fn opening_the_market_lists_the_shops_a_drone_reaches() {
    let mut s = Shop::new(0);
    let ps = packets(&s.call(OPEN, vec![]), 1);
    let lists = heard(&ps, OPEN_MARKET);
    assert_eq!(lists.len(), 1);
    assert!(!lists[0].is_empty(), "the far shop is in the list");
}

#[test]
fn the_market_lists_the_shops_in_the_order_their_markers_appeared() {
    let mut s = Shop::new(0);
    let first = s.machine;
    let w = s.w();
    let at = *w.get::<crate::entity::Transform>(first).unwrap();
    let late = spawn(w, MACHINE, at.position, None);
    let marker = spawn(w, MARKER, at.position, None);
    let (vm, frame) = (id(w, late), w.resource::<crate::sim::SimTime>().frame);
    w.entity_mut(marker).insert(crate::deployable::display::vending_marker::VendMarker { shop_name: String::new(), vm: Some(vm) });
    // a marker of a later frame with a lower id: a replay's own ids lie above the recorded ones
    let mut net = w.get_mut::<crate::entity::Networkable>(marker).unwrap();
    (net.id, net.creation_frame) = (crate::entity::NetId(1), frame + 1);
    let list = heard(&packets(&s.call(OPEN, vec![]), 1), OPEN_MARKET).remove(0);
    let ids = [id(s.w(), first), vm].map(rsf_proto::generated::global::NetworkableId).to_vec();
    assert_eq!(list, rsf_proto::Message::to_bytes(&rsf_proto::generated::protobuf::EntityIdList { entity_ids: ids }).unwrap());
}

#[test]
fn an_order_takes_fee_and_price_and_locks_the_goods_until_the_drone_is_done() {
    let mut s = Shop::new(100);
    let ps = s.buy(2);
    assert_eq!((s.scrap(), s.goods()), (100 - 20 - 20, 60));
    let notice = |item: i32, n: i32, bought: bool| [&item.to_le_bytes()[..], &n.to_le_bytes(), &[u8::from(bought)]].concat();
    assert_eq!(heard(&ps, NOTICE)[0], notice(SCRAP, -20, false), "the fee first");
    let drone = s.orders()[0];
    let e = crate::farming::entity_of(s.w(), drone).expect("a drone stands");
    let (at, m) = (s.w().get::<crate::entity::Transform>(e).unwrap().position, s.market);
    let base = s.w().get::<crate::entity::Transform>(m).unwrap().position;
    assert_eq!(at.y, base.y + 4.0, "launched from the launch point");
    assert_eq!(s.terminal_state().customer_steam_id, 7);
    assert!(!s.claimable(), "an order is pending");
}

#[test]
fn the_drones_errand_is_saved_but_never_sent() {
    let mut s = Shop::new(100);
    s.buy(1);
    let drone = s.orders()[0];
    let e = crate::farming::entity_of(s.w(), drone).unwrap();
    let errand = |s: &mut Shop, info: SaveInfo| {
        let mut msg = s.w().get::<Restored>(e).unwrap().0.clone();
        crate::deployable::save(s.w(), e, info, &mut msg);
        msg.delivery_drone.map(|d| d.vending_machine_id.0)
    };
    let vm = id(s.f.h.sim.world(), s.machine);
    let disk = SaveInfo::disk(0.0, 0);
    assert_eq!(errand(&mut s, disk), Some(vm));
    assert_eq!(errand(&mut s, SaveInfo { for_disk: false, ..disk }), None);
}

#[test]
fn an_order_nobody_can_pay_or_that_has_no_power_changes_nothing() {
    let mut s = Shop::new(29);
    s.buy(1);
    assert_eq!((s.scrap(), s.goods(), s.orders().len()), (29, 0, 0), "20 fee and 10 price need 30");

    let mut s = Shop::new(100);
    s.grid("True");
    s.buy(1);
    assert_eq!((s.scrap(), s.goods(), s.orders().len()), (100, 0, 0));
    s.grid("False");
    s.f.wait(1.0);
    s.buy(1);
    assert_eq!((s.scrap(), s.goods(), s.orders().len()), (70, 30, 1), "the same order with power");
}

#[test]
fn an_expired_order_kills_its_drone_and_frees_the_goods_for_the_customer_alone() {
    let mut s = Shop::new(100);
    let slow = json!([
        {"fullName": "powergrid.enabled", "current": "False", "type": "Boolean", "flags": ["ServerAdmin"], "variable": true},
        {"fullName": "drone.altitudespeedoverride", "current": "0.0001", "type": "Single", "flags": ["ServerAdmin"], "variable": true}]);
    s.w().insert_resource(ConsoleVars::from_json(&slow.to_string()).unwrap());
    s.buy(1);
    let drone = s.orders()[0];
    for _ in 0..299 {
        s.f.wait(1.0);
    }
    assert_eq!((s.orders().len(), s.claimable()), (1, false), "299 s");
    s.f.wait(1.0);
    s.f.wait(1.0);
    assert_eq!((s.orders().len(), s.claimable()), (0, true));
    assert!(crate::farming::entity_of(s.w(), drone).is_none());

    let (t, a, b) = (s.terminal, s.a, player(&s.f.h, 2));
    assert!(!crate::loot::panel::player_open_loot(s.w(), b, t), "not B's");
    assert!(crate::loot::panel::player_open_loot(s.w(), a, t));
    assert_eq!(s.w().get::<Looting>(a).unwrap().source, Some(t));
}

#[test]
fn an_admins_drone_tax_is_what_an_order_costs_until_the_restart() {
    let mut s = Shop::new(100);
    let ids = [s.market, s.terminal, s.machine].map(|e| id(s.w(), e));
    let tax = |s: &mut Shop, id: u64, to: &str| {
        let line = format!("entid dronetax {id} {to}");
        crate::console::run(s.w(), &crate::console::Source::Server, &line).unwrap_or_default()
    };
    assert_eq!(tax(&mut s, ids[2], "7"), "Entity is not a market terminal!");
    assert_eq!(tax(&mut s, ids[1], "0no"), "'0no' is not a tax amount or valid item!");
    assert_eq!(tax(&mut s, ids[0], "7"), "Set drone tax to '7'", "all of a marketplace's terminals");
    s.buy(1);
    assert_eq!(s.scrap(), 100 - 7 - 10);
    assert_eq!(tax(&mut s, ids[1], "good"), "Set drone tax item to 'goods'");
    let t = s.terminal;
    let disk = SaveInfo::disk(0.0, 0);
    let sent = |s: &mut Shop, info: SaveInfo| {
        let mut msg = s.w().get::<Restored>(t).unwrap().0.clone();
        crate::deployable::market::terminal::save(s.w(), t, info, &mut msg);
        let m = msg.market_terminal.unwrap();
        (m.delivery_fee_amount, m.delivery_fee_currency)
    };
    assert_eq!(sent(&mut s, disk), (0, 0));
    assert_eq!(sent(&mut s, SaveInfo { for_disk: false, ..disk }), (7, super::held_tools::GOODS));
}

#[test]
fn a_marketplace_with_an_empty_buffer_takes_no_orders_until_the_grid_is_off() {
    let mut s = Shop::new(0);
    let (m, t) = (s.market, s.terminal);
    s.f.wait(1.2);
    s.f.wait(1.2);
    assert!(flags::has(s.w(), m, flags::ON) && flags::has(s.w(), t, RESERVED4), "no grid: always");
    s.grid("True");
    s.f.wait(1.2);
    assert!(!flags::has(s.w(), m, flags::ON) && !flags::has(s.w(), t, RESERVED4));
}
