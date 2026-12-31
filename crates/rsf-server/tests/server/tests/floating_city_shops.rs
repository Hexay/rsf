//! A floating city's shops with the game's own prefabs: its keepers are NPCs, each at its machine, and sell to a player.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Packet, Payload, RpcMessage};

use super::damage_fixture::player;
use super::harness::{A_ID, Harness, packets};
use crate::building::pay::get_amount;
use crate::deployable::ctx;
use crate::deployable::display::vending::Vending;
use crate::deployable::display::vending_invisible::AttachedNpc;
use crate::entity::Transform;
use crate::math::Vec3;
use crate::npc::shopkeeper::VendingRef;

const CITY: &str = "assets/bundled/prefabs/deepsea/deepsea_floatingcity1.prefab";
/// Above the map: a server without a deep sea has no `ValidBounds` out there, where no line of sight is clear.
const HEIGHT: f32 = 300.0;
const TICK: Duration = Duration::from_micros(62_500);
const WAVE: [u8; 4] = [4, 0, 0, 0];

struct City {
    h: Harness,
    me: Entity,
    /// The eight shops' and the boat vendor.
    keepers: Vec<Entity>,
}

/// The city's entities of `class`, by net id; the map has shops of its own.
fn of_city(w: &mut World, class: &str) -> Vec<Entity> {
    let mut all: Vec<_> = w.query::<(Entity, &crate::entity::Networkable, &Transform)>().iter(w).filter(|q| q.2.position.y > HEIGHT - 50.0).map(|(e, n, _)| (n.id.0, e)).collect();
    all.sort_unstable();
    all.into_iter().map(|q| q.1).filter(|&e| ctx::is(w, e, class)).collect()
}

fn city() -> City {
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = false;
        c.determ.start_follows = true;
    });
    let w = sim.world_mut();
    crate::determinism::start::install_free(w);
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(CITY).unwrap();
    crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, HEIGHT, 0.0), Vec3::ZERO).unwrap();
    let mut keepers = of_city(w, "NPCShopKeeper");
    keepers.retain(|&e| !["NPCFarmAccess", "NPCSimpleMissionProvider"].iter().any(|t| ctx::is(w, e, t)));
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    let me = player(&h, 1);
    let at = h.sim.world().get::<Transform>(me).unwrap().position;
    h.wake(1, at);
    City { h, me, keepers }
}

impl City {
    /// The player `ahead` metres in front of `keeper`.
    fn stand(&mut self, keeper: Entity, ahead: f32) {
        let w = self.h.sim.world_mut();
        let k = w.get::<Transform>(keeper).unwrap();
        let (p, f) = (k.position, Vec3::forward_from_euler(k.rotation));
        crate::entity::antihack::teleport(w, self.me, Vec3::new(p.x + f.x * ahead, p.y, p.z + f.z * ahead));
    }

    fn wait(&mut self, seconds: f32) -> Vec<Packet> {
        let mut out = Vec::new();
        for _ in 0..crate::math::cast::f32_i32(seconds * 16.0) {
            out.extend(packets(&self.h.advance(TICK), 1));
        }
        out
    }

    fn rpc(&mut self, target: Entity, method: &str, args: &[i32]) {
        let w = self.h.sim.world();
        let name_id = w.resource::<crate::truth::StringPool>().get(method);
        let args = args.iter().flat_map(|a| a.to_le_bytes()).collect();
        self.h.send(1, RpcMessage { entity: ctx::net_id(w, target), name_id, args }.encode().unwrap());
    }

    fn has(&mut self, item: i32) -> i32 {
        let me = self.me;
        get_amount(self.h.sim.world_mut(), me, item)
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn every_shop_of_a_floating_city_sells() {
    let mut c = city();
    c.wait(2.0);
    assert_eq!(c.keepers.len(), 9);
    let mut closed = Vec::new();
    for k in c.keepers.clone() {
        let w = c.h.sim.world();
        let Some(vm) = w.get::<VendingRef>(k).map(|r| r.0) else {
            closed.push(format!("{}: no machine", ctx::net_id(w, k)));
            continue;
        };
        assert_eq!(w.get::<AttachedNpc>(vm).map(|a| a.0), Some(ctx::net_id(w, k)));
        let orders = &w.get::<Vending>(vm).unwrap().m.orders;
        let i = orders.iter().position(|o| o.in_stock > 0 && !o.currency_is_bp && !o.item_to_sell_is_bp).expect("something to sell");
        let o = orders[i].clone();
        let price = crate::math::cast::f32_i32(o.currency_amount_per_item as f32 * o.price_multiplier.max(1.0));
        let me = c.me;
        let purse = crate::item_create::create(c.h.sim.world_mut(), o.currency_id, price).unwrap();
        crate::gather::give::give_item(c.h.sim.world_mut(), me, purse, crate::gather::give::GiveReason::Generic);
        let mut seen = Vec::new();
        for ahead in [2.5, 2.0, 1.5, 1.0] {
            c.stand(k, ahead);
            c.wait(0.3);
            if crate::entity::guards::is_visible(c.h.sim.world(), vm, me, 3.0) {
                seen.push(ahead);
                break;
            }
        }
        let before = c.has(o.item_to_sell_id);
        c.rpc(vm, "RPC_OpenShopNoLOS", &[]);
        c.wait(0.3);
        let open = c.h.sim.world().get::<crate::loot::panel::Looting>(me).is_some_and(|l| l.source == Some(vm));
        c.rpc(vm, "BuyItem", &[i32::try_from(i).unwrap(), 1]);
        c.wait(1.0);
        let (got, left) = (c.has(o.item_to_sell_id) - before, c.has(o.currency_id));
        if got < o.item_to_sell_amount || left >= price {
            let w = c.h.sim.world();
            let at = |e: Entity| w.get::<Transform>(e).unwrap().position;
            closed.push(format!("{}: seen from {seen:?}, open {open}, {got} for {price}, {left} left, machine {:?}, player {:?}, {o:?}", ctx::net_id(w, k), at(vm), at(me)));
        }
    }
    assert!(closed.is_empty(), "{} of 9 shops sold nothing:\n{}", closed.len(), closed.join("\n"));
}

/// deepsea-travel-r47: a replay whose recording saw the city's keepers had two at each shop.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_recorded_keeper_goes_when_its_city_spawns_it() {
    use crate::entity::{NetId, NetIds, NetIndex, Networkable};
    use rsf_proto::Message;
    let mut c = city();
    let first = c.keepers[0];
    let w = c.h.sim.world_mut();
    let net = w.get::<Networkable>(first).unwrap().clone();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(CITY).unwrap();
    let cities = |w: &mut World| w.query::<&Networkable>().iter(w).filter(|n| n.prefab_id == prefab).map(|n| n.id.0).collect::<Vec<_>>();
    let root = cities(w)[0];
    let last = w.resource::<NetIds>().last();
    let id = last + 1 + net.id.0 - root;
    let t = w.resource::<crate::sim::SimTime>();
    let info = crate::entity::save::SaveInfo::disk(t.seconds(), t.frame);
    let mut msg = crate::entity::save::save(w, first, info).unwrap();
    msg.base_networkable.as_mut().unwrap().uid.0 = id;
    msg.base_player = None;
    let snapshot: String = msg.to_bytes().unwrap().iter().map(|b| format!("{b:02x}")).collect();
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.animals = serde_json::from_value(serde_json::json!({"pins": [{"uid": id, "track": []}]})).unwrap();
    pins.npcs = serde_json::from_value(serde_json::json!([{"uid": id, "prefab": net.prefab_id, "parent": 0, "snapshot": snapshot}])).unwrap();
    w.insert_resource(pins);
    crate::npc::spawn::init(w);
    crate::animal::puppet::init(w);
    assert!(w.resource::<NetIndex>().0.contains_key(&NetId(id)), "the recording's keeper stands");
    w.resource_mut::<NetIds>().rewind(last);
    let before = of_city(w, "NPCShopKeeper").len();
    crate::entity::spawn::create_entity(w, prefab, Vec3::new(300.0, HEIGHT, 0.0), Vec3::ZERO).unwrap();
    assert_eq!(of_city(w, "NPCShopKeeper").len(), 2 * (before - 1), "one keeper for each shop");
    let own = w.resource::<NetIndex>().0[&NetId(id)];
    assert!(w.get::<VendingRef>(own).is_some() && !crate::animal::puppet::is_puppet(w, id));
}

/// The city's prefab gives each machine its own `vendingOrders`; the machine's own prefab has one for all.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_floating_citys_shops_each_sell_their_own_goods() {
    let mut c = city();
    c.wait(2.0);
    let w = c.h.sim.world_mut();
    let mut lists: Vec<i32> = Vec::new();
    let mut tokens = Vec::new();
    for vm in of_city(w, "InvisibleVendingMachine") {
        let t = w.resource::<crate::sim::SimTime>();
        let info = crate::entity::save::SaveInfo::disk(t.seconds(), t.frame);
        let saved = *crate::entity::save::save(w, vm, info).unwrap().vending_machine.unwrap();
        lists.push(saved.vmo_index);
        tokens.extend(saved.translation_token.filter(|t| !t.is_empty()));
    }
    lists.sort_unstable();
    assert_eq!(lists, [0, 6, 9, 10, 11, 19, 20, 21, 22]);
    assert_eq!(tokens, ["npcvendor.boatvendor"]);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_floating_citys_keeper_waves_and_turns_to_a_player() {
    let mut c = city();
    let w = c.h.sim.world_mut();
    let npcs = of_city(w, "NPCPlayer");
    let without = npcs.iter().filter(|&&e| w.get::<crate::npc::Npc>(e).is_none()).count();
    assert_eq!((npcs.len(), without), (12, 0), "eight shops, a boat vendor, two farm guards, a mission provider");
    let k = c.keepers[0];
    let event = w.resource::<crate::truth::StringPool>().get("ClientNotifyShopEvent");
    let yaw = |c: &City| c.h.sim.world().get::<Transform>(k).unwrap().rotation.y;
    let facing = yaw(&c);
    c.stand(k, 2.0);
    let me = c.me;
    // to its side, still within the keeper's view (dot 0.2)
    c.h.sim.world_mut().get_mut::<Transform>(me).unwrap().position.x += 0.7;
    c.h.sim.world_mut().get_mut::<Transform>(me).unwrap().position.z += 0.7;
    let entity = ctx::net_id(c.h.sim.world(), k);
    let waves = |p: &Packet| matches!(p, Packet::RpcMessage(r) if r.entity == entity && r.name_id == event && r.args == WAVE);
    let waved = (0..170).any(|_| c.wait(0.1).iter().any(waves));
    assert!(waved);
    assert!((yaw(&c) - facing).abs() > 1.0, "still at {facing}");
    // the next Greeting has nobody new to wave at
    assert!(!c.wait(8.0).iter().any(waves));
    assert!((yaw(&c) - facing).abs() < 0.01, "back to {facing}");
}
