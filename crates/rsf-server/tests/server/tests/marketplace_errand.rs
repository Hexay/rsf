//! How a delivery drone's errand ends: landed, its shop or terminal gone, killed, the server restarted on the way.

use std::time::Duration;

use super::car_lift_car::id;
use super::marketplace::content;
use super::marketplace_flight::{Errand, FLY, FRAME, LANDING, RETURN};
use super::persist::restart;
use crate::base::flags::{self, RESERVED1};
use crate::entity::saved::Restored;
use crate::farming::entity_of;

#[test]
fn a_drone_under_way_flies_on_after_a_restart() {
    let mut e = Errand::new();
    e.until(Some(FLY), 60.0);
    let w = e.s.f.h.sim.world();
    let (drone, terminal) = (id(w, e.drone), id(w, e.s.terminal));
    let mut h = restart(w, content());
    let d = entity_of(h.sim.world(), drone).expect("saved with its errand");
    assert_eq!(h.sim.world().get::<Restored>(d).unwrap().0.delivery_drone.as_ref().map(|j| j.state), Some(FLY));
    let mut frames = 0;
    while entity_of(h.sim.world(), drone).is_some() {
        frames += 1;
        assert!(frames < 3000, "still under way");
        h.advance(Duration::from_secs_f32(FRAME));
    }
    let w = h.sim.world();
    let t = entity_of(w, terminal).unwrap();
    assert!(w.get::<Restored>(t).unwrap().0.market_terminal.as_ref().unwrap().orders.is_empty());
    assert!(flags::has(w, t, RESERVED1), "the goods wait for the customer");
}

#[test]
fn an_order_ends_as_its_drone_lands_and_the_goods_are_the_customers() {
    let mut e = Errand::new();
    let drone = e.drone;
    e.until(Some(LANDING), 200.0);
    assert!(!e.s.claimable(), "the drone is not down yet");
    e.until(None, 60.0);
    assert!(e.s.w().get_entity(drone).is_err());
    assert_eq!((e.s.orders().len(), e.s.claimable(), e.s.goods()), (0, true, 30));
}

#[test]
fn a_shop_gone_on_the_way_sends_the_drone_home_and_the_order_still_ends() {
    let mut e = Errand::new();
    e.until(Some(FLY), 60.0);
    let machine = e.s.machine;
    crate::entity::kill::kill(e.s.w(), machine);
    let back = e.until(Some(LANDING), 60.0);
    assert_eq!(back.iter().map(|s| s.0).collect::<Vec<_>>(), [FLY, RETURN, LANDING]);
    e.until(None, 60.0);
    assert_eq!((e.s.orders().len(), e.s.claimable()), (0, true));
}

#[test]
fn a_terminal_gone_takes_its_drone_with_it() {
    let mut e = Errand::new();
    e.until(Some(FLY), 60.0);
    let terminal = e.s.terminal;
    crate::entity::kill::kill(e.s.w(), terminal);
    e.until(None, 2.0);
}

#[test]
fn a_killed_drone_leaves_the_order_to_its_expiry() {
    let mut e = Errand::new();
    e.until(Some(FLY), 60.0);
    let drone = e.drone;
    crate::entity::kill::kill(e.s.w(), drone);
    e.until(None, 1.0);
    for _ in 0..280 {
        e.s.f.wait(1.0);
    }
    assert_eq!((e.s.orders().len(), e.s.claimable()), (1, false));
    for _ in 0..25 {
        e.s.f.wait(1.0);
    }
    assert_eq!((e.s.orders().len(), e.s.claimable()), (0, true));
}
