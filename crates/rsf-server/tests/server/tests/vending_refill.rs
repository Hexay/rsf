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
