//! `NPCVendingMachine.Refill` of a machine spawned while the server runs, off lockstep's handler (a replay without det).

use rsf_deploy::vending::{Entry, EntryRandom, VendingOrders};

use super::held_tools::{GOODS, SCRAP};
use super::rentable_machine::Market;
use crate::deployable::display::vending::Vending;

/// Shopkeeper_VM_Invis_WaterWell has none (accept-shop-v1: no marker is spawned with it); this prefab names none either.
#[test]
fn a_machine_whose_prefab_has_no_map_marker_gets_none() {
    let mut m = Market::new();
    let vm = m.vm;
    assert!(!m.s.w().get::<Vending>(vm).unwrap().m.has_marker_prefab);
}

/// RefreshSellOrderStockLevel: an offered gun's order carries its magazine (accept-shop-v1's double barrel).
#[test]
fn a_guns_stack_carries_its_magazine() {
    use super::guns_fixture::{AK, RIFLE_AMMO, gunner};
    use rsf_deploy::vending::VendingEnv;
    let mut g = gunner();
    let loaded = g.magazine().contents;
    assert!(loaded > 0);
    let mut env = crate::deployable::display::vending_env::WorldEnv(g.h.sim.world_mut());
    let stacks = env.buyer_items(super::harness::A_ID, AK);
    assert_eq!(stacks.iter().map(|s| s.magazine).collect::<Vec<_>>(), [Some((loaded, RIFLE_AMMO))]);
}

/// Its prefab's template carries another run's keeper and clock.
#[test]
fn an_invisible_machine_saves_its_own_keeper() {
    use rsf_proto::generated::{global::NetworkableId, protobuf::NPCVendingMachine};
    let mut m = Market::new();
    let (vm, shop) = (m.vm, m.s.shop);
    let template = NPCVendingMachine { attached_npc: NetworkableId(11_147), next_refresh: 5.0 };
    let w = m.s.w();
    w.get_mut::<crate::entity::saved::Restored>(vm).unwrap().0.npc_vending_machine = Some(Box::new(template));
    let keeper = w.get::<crate::deployable::display::vending_invisible::AttachedNpc>(vm).unwrap().0;
    let t = w.resource::<crate::sim::SimTime>();
    let info = crate::entity::save::SaveInfo::disk(t.seconds(), t.frame);
    let now = info.game_time(w);
    let saved = |w: &bevy_ecs::prelude::World, info| {
        let msg = crate::entity::save::save(w, vm, info).unwrap();
        (*msg.npc_vending_machine.unwrap(), msg.vending_machine.unwrap().in_deep_sea)
    };
    for for_disk in [true, false] {
        let (n, deep) = saved(w, crate::entity::save::SaveInfo { for_disk, ..info });
        assert_eq!((n.attached_npc.0, n.next_refresh), (keeper, -now), "no canRefreshOrders: nextOrderRefresh stays 0");
        assert!(!deep);
    }
    w.get_mut::<crate::entity::Transform>(shop).unwrap().position = crate::math::Vec3::new(-5900.0, 0.0, 0.0);
    assert!(saved(w, info).1, "a floating city's shop");
}

#[test]
fn a_spawned_machine_restocks_every_refill_delay() {
    let mut m = Market::new();
    let vm = m.vm;
    let entry = Entry {
        sell_item: GOODS,
        sell_item_amount: 1,
        sell_item_as_bp: false,
        currency_item: SCRAP,
        currency_amount: 1,
        currency_as_bp: false,
        max_stock: 10,
        refill_amount: 1,
        refill_delay: 10.0,
        random: EntryRandom::default(),
    };
    let mut w = m.s.w().get_mut::<Vending>(vm).unwrap();
    let npc = w.m.npc.as_mut().expect("the shop's machine is an NPC machine");
    npc.orders = Some(VendingOrders { orders: vec![entry], ..Default::default() });
    npc.refill_times = None;
    let goods = |m: &mut Market| m.stock().iter().filter(|s| s.0 == GOODS).map(|s| s.1).sum::<i32>();
    assert_eq!(goods(&mut m), 0);
    m.s.f.wait(3.0);
    assert_eq!(goods(&mut m), 1, "the first run after the orders came");
    m.s.f.wait(6.0);
    assert_eq!(goods(&mut m), 1, "refillDelay is not over");
    m.s.f.wait(6.0);
    assert_eq!(goods(&mut m), 2);
}
