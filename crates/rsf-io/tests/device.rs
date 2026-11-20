//! `Kind::Device` classes and the typeChain fallback over truth entities.json (skipped without
//! the truth dump).

use rsf_io::device::{fuel, reactive, sam, sensors};
use rsf_io::env::NoEnv;
use rsf_io::graph::{Clock, Io, ON, RESERVED1, RESERVED8, RESERVED9};
use serde_json::Value;

fn truth() -> Option<Vec<Value>> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The node of the prefab whose path ends with `suffix`, as net id `id`.
fn node(all: &[Value], suffix: &str, id: u64) -> rsf_io::graph::Node {
    let Some(e) = all.iter().find(|e| e["path"].as_str().is_some_and(|p| p.ends_with(suffix))) else { panic!("{suffix}") };
    let chain: Vec<&str> = e["typeChain"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let fields = e["fields"].as_object().cloned().unwrap_or_default();
    let Some(mut n) = rsf_io::prefab::node_of_chain(id, &chain, &fields) else { panic!("node {suffix}") };
    n.flags = e["flags"].as_i64().unwrap_or(0) as i32;
    n
}

/// Runs frames of 50 ms from `io.clock.time` for `secs`.
fn run(io: &mut Io, secs: f32) {
    let end = io.clock.time + secs;
    while io.clock.time < end {
        let c = Clock { realtime: io.clock.realtime + 0.05, time: io.clock.time + 0.05, frame: io.clock.frame + 1, delta: 0.05 };
        rsf_io::tick::frame(io, &mut NoEnv, c);
        rsf_io::tick::late_update(io, c, None);
    }
}

/// Every unported subclass in [`rsf_io::kind::INHERITS`] resolves past it to a ported class.
#[test]
fn inherits_resolve_to_ported_ancestors() {
    let Some(all) = truth() else { return };
    let mut seen = std::collections::BTreeMap::new();
    for e in &all {
        let chain: Vec<&str> = e["typeChain"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if let Some(&ty) = chain.first().filter(|t| rsf_io::kind::INHERITS.contains(t)) {
            seen.insert(ty, rsf_io::kind::ported_class(&chain).map(str::to_owned));
        }
    }
    let want = [
        ("BigWheelGame", Some("Signage")),
        ("ContainerIOEntity", Some("IOEntity")),
        ("GasStationCarGarage", Some("ModularCarGarage")),
        ("InvisibleVendingMachine", Some("NPCVendingMachine")),
        ("PressButton_TrainTunnel", Some("PressButton")),
        ("RentableShopVendingMachine", Some("NPCVendingMachine")),
        ("SpinnerWheel", Some("Signage")),
    ];
    let got: Vec<(&str, Option<&str>)> = seen.iter().map(|(k, v)| (*k, v.as_deref())).collect();
    assert_eq!(got, want);
}

/// A small fuel generator (outputEnergy 40) on a table lamp: on with fuel, the lamp takes 40;
/// 1 fuel on start, then fuelPerSec × 3 every 3 s (the 1st whole unit at the 5th tick, 15 s); off
/// when the slot runs dry.
#[test]
fn fuel_generator_powers_a_lamp() {
    let Some(all) = truth() else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node(&all, "small_fuel_generator.deployed.prefab", 1));
    io.nodes.insert(2, node(&all, "electric.tablelamp.deployed.prefab", 2));
    rsf_io::virt::init(&mut io, 1);
    rsf_io::virt::init(&mut io, 2);
    rsf_io::conn::connect_to(&mut io, 1, 2, 0, 0);
    run(&mut io, 2.0);
    assert!(!io.n(2).has(RESERVED8), "no fuel, no power");
    fuel::set_generator_state(&mut io, 1, true);
    assert!(!io.n(1).has(ON), "an empty generator doesn't start");
    fuel::set_fuel(&mut io, 1, 2);
    fuel::set_generator_state(&mut io, 1, true);
    run(&mut io, 1.0);
    assert!(io.n(1).has(ON) && io.n(2).has(RESERVED8));
    assert_eq!(io.n(2).current_energy, 40);
    run(&mut io, 13.0);
    assert_eq!(fuel::take_used(&mut io, 1), 0, "pending below 1 before the 5th tick");
    run(&mut io, 2.5);
    assert_eq!(fuel::take_used(&mut io, 1), 1);
    fuel::set_fuel(&mut io, 1, 0);
    run(&mut io, 3.5);
    assert!(!io.n(1).has(ON) && !io.n(2).has(RESERVED8), "dry: off");
}

/// Paddling pool (maxStackSize 500): its own class, no power draw; FilledUp (Reserved4) set by
/// the add that fills it, not by a later merge into the stack.
#[test]
fn paddling_pool_filled_up() {
    let Some(all) = truth() else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node(&all, "paddlingpool.deployed.prefab", 1));
    io.nodes.insert(2, node(&all, "abovegroundpool.deployed.prefab", 2));
    assert_eq!(io.n(1).ty, "PaddlingPool");
    assert_eq!(io.n(1).kind.consumption(), 0);
    rsf_io::liquid::set_item(&mut io, 1, Some(("water".into(), 500)));
    assert!(io.n(1).has(rsf_io::graph::RESERVED4));
    rsf_io::liquid::set_item(&mut io, 2, Some(("water".into(), 300)));
    rsf_io::liquid::set_item(&mut io, 2, Some(("water".into(), 2000)));
    assert!(!io.n(2).has(rsf_io::graph::RESERVED4), "a merge runs no OnItemAddedOrRemoved");
    assert_eq!(rsf_io::pool::fill_level(&io, 2), 1.0);
}

/// Seismic sensor: powered, a vibration within range + 0.5 m turns it On at that level for 3 s;
/// a sensor ranged 5 ignores one 10 m off; unpowered, nothing.
#[test]
fn seismic_sensor_notify() {
    let Some(all) = truth() else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node(&all, "electric.seismicsensor.deployed.prefab", 1));
    io.nodes.insert(2, node(&all, "electric.seismicsensor.deployed.prefab", 2));
    io.m(2).pos = [10.0, 0.0, 0.0];
    sensors::set_range(&mut io, 2, 5);
    sensors::notify(&mut io, [0.0, 0.0, 0.0], 3);
    assert!(!io.n(1).has(ON), "unpowered");
    for id in [1, 2] {
        rsf_io::virt::update_from_input(&mut io, id, 5, 0);
    }
    sensors::notify(&mut io, [0.0, 0.0, 0.0], 3);
    assert!(io.n(1).has(ON) && !io.n(2).has(ON));
    assert_eq!(rsf_io::virt::get_passthrough_amount(&mut io, 1, 0), 3);
    run(&mut io, 3.2);
    assert!(!io.n(1).has(ON));
    assert_eq!(rsf_io::virt::get_passthrough_amount(&mut io, 1, 0), 0);
}

/// Reactive target: knocked down by 100 damage it bursts 1 for 0.5 s and resets after 6 s; lowered
/// by input 2 it passes its powered input.
#[test]
fn reactive_target_knockdown_and_lower() {
    let Some(all) = truth() else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node(&all, "reactivetarget_deployed.prefab", 1));
    io.clock.time = 10.0;
    assert_eq!(reactive::on_hit(&mut io, 1, 60.0), reactive::Hit::Damaged);
    assert_eq!(reactive::on_hit(&mut io, 1, 40.0), reactive::Hit::KnockedDown);
    assert!(!io.n(1).has(ON) && io.n(1).has(RESERVED1));
    assert_eq!(reactive::get_passthrough_amount(&mut io, 1, 0), 1);
    run(&mut io, 0.6);
    assert_eq!(reactive::get_passthrough_amount(&mut io, 1, 0), 0);
    run(&mut io, 5.6);
    assert!(io.n(1).has(ON) && !io.n(1).has(RESERVED1), "reset after 6 s");
    run(&mut io, 1.1);
    rsf_io::virt::update_from_input(&mut io, 1, 10, 0);
    assert_eq!(reactive::get_passthrough_amount(&mut io, 1, 0), 0, "upright passes nothing");
    rsf_io::virt::update_from_input(&mut io, 1, 1, 2);
    assert!(!io.n(1).has(ON));
    assert_eq!(reactive::get_passthrough_amount(&mut io, 1, 0), 9);
}

/// SAM site: input 1 flips the target mode; outputs report no ammo until the host loads some,
/// low ammo below the threshold (10), a target on slot 0.
#[test]
fn sam_site_outputs_and_mode() {
    let Some(all) = truth() else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node(&all, "SAM_site_turret_deployed.prefab", 1));
    rsf_io::virt::update_from_input(&mut io, 1, 30, 0);
    assert!(io.n(1).has(RESERVED8));
    let outs = |io: &mut Io| (0..4).map(|s| rsf_io::virt::get_passthrough_amount(io, 1, s)).collect::<Vec<_>>();
    assert_eq!(outs(&mut io), vec![0, 0, 1, 5]);
    sam::set_has_target(&mut io, 1, true);
    sam::set_ammo(&mut io, 1, Some(4));
    assert_eq!(outs(&mut io), vec![1, 1, 0, 5]);
    rsf_io::virt::update_from_input(&mut io, 1, 1, 1);
    assert!(io.n(1).has(RESERVED9));
    rsf_io::virt::update_from_input(&mut io, 1, 0, 1);
    assert!(!io.n(1).has(RESERVED9));
}
