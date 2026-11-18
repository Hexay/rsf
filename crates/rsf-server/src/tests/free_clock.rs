use super::harness::{Harness, NET};
use crate::determinism::start::install_free;
use crate::entity::invoke_handler::InvokeHandler;
use crate::gather::pins::SpawnPins;

#[test]
fn a_free_clock_server_gets_the_boot_invokes_and_keeps_stepping() {
    let mut h = Harness::new();
    install_free(h.sim.world_mut());
    assert!(h.sim.world().contains_resource::<InvokeHandler>());
    h.advance(NET * 20);
}

#[test]
fn a_recorded_window_keeps_its_pins_in_charge() {
    let mut h = Harness::new();
    h.sim.world_mut().resource_mut::<SpawnPins>().live_save = true;
    install_free(h.sim.world_mut());
    assert!(!h.sim.world().contains_resource::<InvokeHandler>());
}
