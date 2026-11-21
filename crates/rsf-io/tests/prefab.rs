//! Every ported IO prefab in truth entities.json builds a node (skipped without the truth dump).

use serde_json::Value;

#[test]
fn ported_prefabs_build_nodes() -> Result<(), serde_json::Error> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let all: Vec<Value> = serde_json::from_str(&text)?;
    let (mut ok, mut bad) = (0, Vec::new());
    for e in &all {
        let ty = e["type"].as_str().unwrap_or("");
        if rsf_io::kind::of_type(ty).is_none() {
            continue;
        }
        let fields = e["fields"].as_object().cloned().unwrap_or_default();
        match rsf_io::prefab::node_of_prefab(1, ty, &fields) {
            Some(_) => ok += 1,
            None => bad.push(e["path"].as_str().unwrap_or("").to_owned()),
        }
    }
    assert!(bad.is_empty(), "{ok} built, failed: {bad:?}");
    assert!(ok > 50, "{ok}");
    Ok(())
}

/// A deployed (item-sourced) PressButton queues low priority and pulses max(2, input) for
/// pressPowerTime (as does smallBurst); a monument one passes its input for the whole press.
#[test]
fn deployed_press_button_pulses() -> Result<(), serde_json::Error> {
    use rsf_io::graph::{Io, QueueType};
    use rsf_io::monument::{press_get_passthrough_amount, press_press, press_unpower_time};
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let all: Vec<Value> = serde_json::from_str(&text)?;
    let buttons = all.iter().filter(|e| e["type"] == "PressButton");
    let (mut deployed, mut monument) = (0, 0);
    for e in buttons {
        let fields = e["fields"].as_object().cloned().unwrap_or_default();
        let item = fields.get("sourceItem").is_some_and(Value::is_string);
        let Some(node) = rsf_io::prefab::node_of_prefab(1, "PressButton", &fields) else { panic!("PressButton") };
        assert_eq!(node.source_item, item, "{}", e["path"]);
        let want_queue = if item { QueueType::ElectricLowPriority } else { QueueType::ElectricHighPriority };
        assert_eq!(node.queue_type(), want_queue, "{}", e["path"]);
        let mut io = Io::default();
        io.nodes.insert(1, node);
        press_press(&mut io, 1);
        let burst = fields.get("smallBurst").and_then(Value::as_bool).unwrap_or(false);
        let want = if item || burst { 2 } else { 0 };
        assert_eq!(press_get_passthrough_amount(&mut io, 1, 0), want, "pulse {}", e["path"]);
        press_unpower_time(&mut io, 1);
        assert_eq!(press_get_passthrough_amount(&mut io, 1, 0), 0, "after pulse {}", e["path"]);
        if item { deployed += 1 } else { monument += 1 }
    }
    assert!(deployed > 0 && monument > 0, "deployed {deployed} monument {monument}");
    Ok(())
}

/// Elevator.UpdateHasPower: input 2 alone sets Reserved8 (≥ 5) and asks for the shaft refresh;
/// inputs 0/1 call the lift on a rising edge only.
#[test]
fn elevator_power_and_calls() -> Result<(), serde_json::Error> {
    use rsf_io::elevator::{CALL_ELEVATOR, REFRESH_POWER_STATUS, update_has_power};
    use rsf_io::graph::{Io, RESERVED8};
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let all: Vec<Value> = serde_json::from_str(&text)?;
    let Some(e) = all.iter().find(|e| e["type"] == "Elevator") else { panic!("no Elevator prefab") };
    let fields = e["fields"].as_object().cloned().unwrap_or_default();
    let Some(node) = rsf_io::prefab::node_of_prefab(1, "Elevator", &fields) else { panic!("Elevator node") };
    let mut io = Io::default();
    io.nodes.insert(1, node);
    update_has_power(&mut io, 1, 4, 2);
    assert!(!io.n(1).has(RESERVED8));
    assert_eq!(io.host_invokes, vec![(1, REFRESH_POWER_STATUS)]);
    update_has_power(&mut io, 1, 5, 2);
    assert!(io.n(1).has(RESERVED8));
    io.host_invokes.clear();
    update_has_power(&mut io, 1, 5, 2);
    update_has_power(&mut io, 1, 1, 0);
    update_has_power(&mut io, 1, 2, 0);
    assert_eq!(io.host_invokes, vec![(1, CALL_ELEVATOR)]);
    Ok(())
}

fn truth_node(ty: &str) -> Option<rsf_io::graph::Node> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let e = all.iter().find(|e| e["type"] == ty)?;
    rsf_io::prefab::node_of_prefab(1, ty, &e["fields"].as_object().cloned().unwrap_or_default())
}

/// PressurePad: stepping on it pulses pressPowerAmount (truth 1) unpowered; afterwards it passes
/// only a powered input; stepping off ends both.
#[test]
fn pressure_pad_pulses_then_passes() {
    use rsf_io::graph::{Io, RESERVED8};
    use rsf_io::pad::{get_passthrough_amount, on_contents, unpower_time};
    let Some(node) = truth_node("PressurePad") else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node);
    assert!(io.n(1).kind.is_root());
    on_contents(&mut io, 1, true);
    assert_eq!(get_passthrough_amount(&mut io, 1, 0), 1);
    unpower_time(&mut io, 1);
    assert_eq!(get_passthrough_amount(&mut io, 1, 0), 0);
    io.m(1).set(RESERVED8, true);
    on_contents(&mut io, 1, false);
    assert_eq!(get_passthrough_amount(&mut io, 1, 0), 0);
}

/// StorageMonitor: a container change while powered turns it On (1 out of slot 0, the rest out
/// of slot 1) until ResetSwitch 0.5 s later; unpowered, nothing.
#[test]
fn storage_monitor_pulses_on_container_change() {
    use rsf_io::graph::{Io, ON, RESERVED8};
    use rsf_io::storage_monitor::{RESET_SWITCH, get_passthrough_amount, on_container_changed, reset_switch};
    let Some(node) = truth_node("StorageMonitor") else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node);
    io.m(1).current_energy = 5;
    on_container_changed(&mut io, 1);
    assert!(!io.n(1).has(ON) && !io.is_invoking(1, RESET_SWITCH));
    assert_eq!((get_passthrough_amount(&mut io, 1, 0), get_passthrough_amount(&mut io, 1, 1)), (0, 4));
    io.m(1).set(RESERVED8, true);
    on_container_changed(&mut io, 1);
    assert!(io.n(1).has(ON) && io.is_invoking(1, RESET_SWITCH));
    assert_eq!((get_passthrough_amount(&mut io, 1, 0), get_passthrough_amount(&mut io, 1, 1)), (1, 3));
    reset_switch(&mut io, 1);
    assert!(!io.n(1).has(ON));
}

/// SpookySpeaker: an update on input 0 turns it on (even at 0), input 1 off; on, it plays every
/// soundSpacing (truth 10) s.
#[test]
fn spooky_speaker_inputs_and_sound() {
    use rsf_io::graph::{Io, ON};
    use rsf_io::spooky::{SEND_PLAY_SOUND, update_has_power};
    let Some(node) = truth_node("SpookySpeaker") else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node);
    update_has_power(&mut io, 1, 0, 0);
    assert!(io.n(1).has(ON));
    assert!(io.is_invoking(1, SEND_PLAY_SOUND));
    update_has_power(&mut io, 1, 3, 1);
    assert!(!io.n(1).has(ON));
    assert!(!io.is_invoking(1, SEND_PLAY_SOUND));
}

/// SnowMachine (truth: fogLength 180, nozzle 10, 3 fuel a second): no fuel, no start; fuelled,
/// input 1 starts the loop, a round burns 3 and blasts; input 2 stops it; out of fuel turns off.
#[test]
fn snow_machine_rounds_burn_fuel() {
    use rsf_io::fog::{DISABLE_NOZZLE, FINISH_FOGGING, START_FOGGING, USE_FUEL, set_fuel, start_fogging, take_used, update_has_power};
    use rsf_io::graph::{Io, ON, RESERVED6};
    let Some(node) = truth_node("SnowMachine") else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node);
    update_has_power(&mut io, 1, 10, 1);
    assert!(!io.n(1).has(ON));
    set_fuel(&mut io, 1, 4);
    update_has_power(&mut io, 1, 10, 1);
    assert!(io.n(1).has(ON) && io.is_invoking(1, START_FOGGING));
    start_fogging(&mut io, 1);
    assert!(io.n(1).has(RESERVED6) && io.is_invoking(1, DISABLE_NOZZLE) && io.is_invoking(1, FINISH_FOGGING));
    assert_eq!((io.host_invokes.last().map(|h| h.1), take_used(&mut io, 1)), (Some(USE_FUEL), 3));
    update_has_power(&mut io, 1, 10, 2);
    assert!(!io.n(1).has(ON) && !io.is_invoking(1, START_FOGGING));
    set_fuel(&mut io, 1, 0);
    start_fogging(&mut io, 1);
    assert!(!io.n(1).has(ON) && take_used(&mut io, 1) == 0);
}

/// An engine whose fog motion trigger holds a player it may fog for.
struct Seen;

impl rsf_io::env::Host for Seen {}

impl rsf_io::env::Env for Seen {
    fn sun(&mut self) -> Option<rsf_io::env::Sun> {
        None
    }
    fn is_visible(&mut self, _: u64, _: [f32; 3], _: f32) -> bool {
        false
    }
    fn ocean_noise_speed(&mut self, _: u64) -> f32 {
        0.0
    }
    fn count_detected_players(&mut self, _: u64) -> i32 {
        0
    }
    fn fog_motion_sees(&mut self, _: u64) -> bool {
        true
    }
}

/// FogMachine motion mode: SetMotionDetection(true) sets R9, turns On off and starts CheckTrigger;
/// a check fogs (fuelled, not emitting), not while the nozzle blasts; off cancels the check.
#[test]
fn fog_motion_mode_checks_trigger() {
    use rsf_io::fog::{CHECK_TRIGGER, check_trigger, set_fuel, set_motion_detection};
    use rsf_io::graph::{Io, ON, RESERVED6, RESERVED9};
    let Some(node) = truth_node("FogMachine") else { return };
    let mut io = Io::default();
    io.nodes.insert(1, node);
    io.m(1).set(ON, true);
    set_fuel(&mut io, 1, 3);
    set_motion_detection(&mut io, &mut Seen, 1, true);
    assert!(io.n(1).has(RESERVED9) && !io.n(1).has(ON) && io.is_invoking(1, CHECK_TRIGGER));
    check_trigger(&mut io, &mut Seen, 1);
    assert!(io.n(1).has(RESERVED6));
    set_fuel(&mut io, 1, 0);
    check_trigger(&mut io, &mut Seen, 1);
    assert!(io.n(1).has(RESERVED6));
    set_motion_detection(&mut io, &mut Seen, 1, false);
    assert!(!io.n(1).has(RESERVED9) && !io.is_invoking(1, CHECK_TRIGGER));
}

/// NeonSign (the animated 3-frame one, 5 power): input 0 powers and starts the loop; aux input 2
/// at ≥ 5 sets R9 and frame 1 (SetFrame); the loop skips the RPC on untextured frames.
#[test]
fn neon_sign_inputs_pick_frames() {
    use rsf_io::graph::{Io, RESERVED8, RESERVED9};
    use rsf_io::neon::{SWITCH_TO_NEXT_FRAME, switch_to_next_frame, sync_sign};
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    let Some(all) = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok()) else { return };
    let Some(e) = all.iter().find(|e| e["path"].as_str().is_some_and(|p| p.ends_with("sign.neon.125x215.animated.prefab"))) else { panic!("animated neon") };
    let Some(node) = rsf_io::prefab::node_of_prefab(1, "NeonSign", &e["fields"].as_object().cloned().unwrap_or_default()) else { panic!("neon node") };
    let mut io = Io::default();
    io.nodes.insert(1, node);
    sync_sign(&mut io, 1, 0, 1.0, vec![true, false, true]);
    rsf_io::virt::update_from_input(&mut io, 1, 10, 0);
    assert!(io.n(1).has(RESERVED8) && io.is_invoking(1, SWITCH_TO_NEXT_FRAME));
    rsf_io::virt::update_from_input(&mut io, 1, 10, 2);
    assert!(io.n(1).has(RESERVED9));
    assert_eq!(std::mem::take(&mut io.neon_frames), vec![(1, 1, true)]);
    switch_to_next_frame(&mut io, 1);
    switch_to_next_frame(&mut io, 1);
    assert_eq!(io.neon_frames, vec![(1, 2, true), (1, 0, true)]);
    sync_sign(&mut io, 1, 0, 1.0, vec![false, false, false]);
    io.neon_frames.clear();
    switch_to_next_frame(&mut io, 1);
    assert_eq!(io.neon_frames, vec![(1, 1, false)]);
}

/// A catcher takes `itemToCreate` ("item:x") and its inlined `collectionRates` asset from truth
/// (CrudeOilProducer's fields as entities.json writes them).
#[test]
fn catcher_reads_rates_and_item_from_truth() -> Result<(), String> {
    let fields = serde_json::json!({
        "itemToCreate": "item:crude.oil",
        "requireOilSwitchActive": true,
        "collectionRates": {"$name": "StaticCrudeProducerRate", "$type": "WaterCatcherCollectRate", "baseRate": 6.0, "fogRate": 2.0, "rainRate": 1.0, "snowRate": 0.5}
    });
    let fields = fields.as_object().ok_or("fields")?;
    let node = rsf_io::prefab::node_of_prefab(1, "WaterCatcher", fields).ok_or("no node")?;
    let rsf_io::kind::Kind::Liquid(x) = &node.kind else { return Err("not liquid".into()) };
    let c = x.catcher.as_ref().ok_or("no catcher")?;
    assert_eq!(c.rates, [6.0, 2.0, 1.0, 0.5]);
    assert_eq!(c.item_to_create.as_deref(), Some("crude.oil"));
    assert!(c.require_oil_switch_active);
    Ok(())
}
